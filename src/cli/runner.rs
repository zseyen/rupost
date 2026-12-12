//! 内联请求运行器（curl/httpie 风格参数对象与执行器，解耦提案 v2 Phase 4 自 cli.rs 归位）。

use crate::cli::Cli;
use crate::cli::parser;
use rupost::Result;
use rupost::http::Response;
use rupost::runner::TestExecutor;
use rupost::utils::{ResponseFormat, ResponseFormatter};
use rupost::variable::VariableContext;
use tracing::{debug, error};

/// Parameters for inline CLI single-request execution mode
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunParams {
    pub args: Vec<String>,
    pub no_cookies: bool,
    pub cookie_file: Option<String>,
    pub env: Option<String>,
    pub default_scheme: String,
    pub debug: bool,
    pub debug_on_failure: bool,
    pub no_history: bool,
}

#[cfg(test)]
impl Default for RunParams {
    fn default() -> Self {
        Self {
            args: Vec::new(),
            no_cookies: false,
            cookie_file: None,
            env: None,
            default_scheme: "http".to_string(),
            debug: false,
            debug_on_failure: false,
            no_history: false,
        }
    }
}

#[cfg(test)]
impl RunParams {
    /// Create a new `RunParams` with the specified arguments and default configuration
    pub fn new(args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            args: args.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Configure target environment
    pub fn with_env(mut self, env: impl Into<String>) -> Self {
        self.env = Some(env.into());
        self
    }

    /// Configure default URL scheme
    pub fn with_default_scheme(mut self, scheme: impl Into<String>) -> Self {
        self.default_scheme = scheme.into();
        self
    }

    /// Configure cookie storage file path
    pub fn with_cookie_file(mut self, path: impl Into<String>) -> Self {
        self.cookie_file = Some(path.into());
        self
    }

    /// Configure whether automatic cookies handling is disabled
    pub fn with_no_cookies(mut self, no_cookies: bool) -> Self {
        self.no_cookies = no_cookies;
        self
    }

    /// Configure debug network diagnostics
    pub fn with_debug(mut self, debug: bool) -> Self {
        self.debug = debug;
        self
    }

    /// Configure debug network diagnostics on failure
    pub fn with_debug_on_failure(mut self, debug_on_failure: bool) -> Self {
        self.debug_on_failure = debug_on_failure;
        self
    }
}

impl RunParams {
    /// Construct RunParams directly from parsed CLI arguments
    pub fn from_cli(cli: &Cli) -> Self {
        Self {
            args: cli.args.clone(),
            no_cookies: cli.no_cookies,
            cookie_file: cli.cookie_file.clone(),
            env: cli.env.clone(),
            default_scheme: cli.default_scheme.clone(),
            debug: cli.debug,
            debug_on_failure: cli.debug_on_failure,
            no_history: cli.no_history,
        }
    }
}

struct CliRunner {
    formatter: ResponseFormatter,
    executor: TestExecutor,
    default_scheme: String,
    debug: bool,
    debug_on_failure: bool,
}

impl CliRunner {
    fn new(params: &RunParams) -> Result<Self> {
        let executor = if params.no_cookies {
            TestExecutor::try_new()?
        } else if let Some(path) = &params.cookie_file {
            // 与测试套件路径一致：cookie 文件按环境隔离（cookies_dev.json 等）
            let resolved = rupost::middleware::resolve_cookie_path(
                std::path::PathBuf::from(path),
                params.env.as_deref(),
            )?;
            TestExecutor::with_cookies(resolved)?
        } else {
            TestExecutor::try_with_ephemeral_cookies()?
        }
        .with_debug(params.debug)
        .with_debug_on_failure(params.debug_on_failure);

        Ok(Self {
            formatter: ResponseFormatter::new(ResponseFormat::Verbose),
            executor,
            default_scheme: params.default_scheme.clone(),
            debug: params.debug,
            debug_on_failure: params.debug_on_failure,
        })
    }

    async fn run(self, args: Vec<String>) -> Result<()> {
        debug!("Parsing command line arguments");
        let parsed_request = parser::parse_args(&args)?;

        // Setup empty context for CLI run
        let mut context = VariableContext::new();
        context.set_default_scheme(&self.default_scheme);

        debug!(url = %parsed_request.url, method = ?parsed_request.method_or_default(), "Executing HTTP request");

        // Execute with source="cli"
        let result = self
            .executor
            .execute_one(parsed_request, 1, &mut context, Some("cli".to_string()))
            .await;

        for warning in &result.warnings {
            eprintln!("[!] {warning}");
        }
        self.executor.persist_cookies();

        // KI-5：非 2xx/执行失败同样打印状态行与响应体（curl/httpie 排障习惯），
        // 「非 2xx 视为失败」只体现在退出码，不丢弃响应。
        if let Some(response) = &result.response {
            self.format_response(response);
        }

        // KI-3：--debug 输出网络诊断/分阶段耗时瀑布（与 test 文件模式同一渲染；
        // 深度诊断报告优先，裁决序与 TestReporter::print_result 一致）
        if let Some(ref report) = result.diagnose_report {
            rupost::http::print_diagnose_report(report);
        } else if (self.debug || (self.debug_on_failure && !result.success))
            && let Some(ref timing) = result.timing
        {
            rupost::reporter::print_timing_waterfall(timing);
        }

        if result.success {
            Ok(())
        } else {
            let err_msg = result
                .error
                .unwrap_or_else(|| "Request execution failed".to_string());
            error!("Request failed: {}", err_msg);
            Err(rupost::RupostError::Other(err_msg))
        }
    }

    fn format_response(&self, response: &Response) {
        match self.formatter.format(response) {
            Ok(output) => println!("{}", output),
            Err(e) => error!("Failed to format response: {}", e),
        }
    }
}

pub async fn run(params: RunParams) -> Result<()> {
    if params.no_history {
        rupost::history::recorder::disable_history_recording();
        // 提示走 stderr，保持内联请求 stdout 管道纯净
        eprintln!("[i] 历史记录已停用 (--no-history)：本次运行不写入 history.jsonl");
    }
    let args = params.args.clone();
    let runner = CliRunner::new(&params)?;
    runner.run(args).await
}
