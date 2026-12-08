use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// 全局设计元数据 (API 知识库)
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct FileMetadata {
    pub title: Option<String>,
    pub version: Option<String>,
    pub base_path: Option<String>,
    pub rules: Option<String>,
    pub security: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

/// 解析出来的 Mock 分支响应
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedMockVariant {
    pub condition_expr: Option<String>,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// 模拟网络延迟（毫秒）。来自变体头部区 `@mock-delay` 指令；None = 未配置（KI-19）
    pub delay_ms: Option<u64>,
}

/// 单个解析后的 HTTP 请求
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedRequest {
    /// HTTP 方法，如果缺失则默认为 GET
    pub method: Option<String>,

    /// 请求 URL（必需）
    pub url: String,

    /// Headers 列表，保持原始顺序
    pub headers: Vec<(String, String)>,

    /// 请求体（可选）
    pub body: Option<String>,

    /// 请求元数据
    pub metadata: RequestMetadata,

    /// 请求在文件中的起始行号（用于错误报告）
    pub line_number: usize,

    /// 接口的基础总体路径前缀（来自文件级别的 @base_path 或 YAML Frontmatter）
    pub base_path: Option<String>,
    /// M0 C1-4（W22）：敏感头的**解析前模板**（如 `Bearer {{auth_token}}`）——
    /// 快照掩码为 [REDACTED] 后，replay 凭此模板 + --var 回填真实值或发送前拦截。
    /// 仅 sensitive 命中键记录；resolve_parsed_request 在替换前捕获。
    pub redacted_var_hints: Vec<(String, String)>,
}

impl ParsedRequest {
    /// 创建一个新的空请求
    pub fn new(line_number: usize) -> Self {
        Self {
            method: None,
            url: String::new(),
            headers: Vec::new(),
            body: None,
            metadata: RequestMetadata::default(),
            line_number,
            base_path: None,
            redacted_var_hints: Vec::new(),
        }
    }

    /// 获取 HTTP 方法，如果未指定则返回 "GET"
    pub fn method_or_default(&self) -> &str {
        self.method.as_deref().unwrap_or("GET")
    }

    /// 检查请求是否应该被跳过
    pub fn should_skip(&self) -> bool {
        self.metadata.skip
    }

    /// 获取请求名称（如果有）
    pub fn name(&self) -> Option<&str> {
        self.metadata.name.as_deref()
    }

    /// 大小写不敏感查找指定名称的请求头值
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// 判定是否包含指定名称的请求头（大小写不敏感）
    pub fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(name))
    }

    /// 获取 Content-Type 请求头值
    pub fn content_type(&self) -> Option<&str> {
        self.header("content-type")
    }

    /// 判定当前请求是否应视为 SSE 流式请求
    ///（依据元数据 @sse 或显式 Accept: text/event-stream 标头）
    pub fn is_sse_stream(&self) -> bool {
        self.metadata.sse
            || self
                .header("accept")
                .map(|v| v.contains("text/event-stream"))
                .unwrap_or(false)
    }

    /// 判定当前请求的 Content-Type 是否为 JSON
    pub fn is_json_content(&self) -> bool {
        self.content_type()
            .map(|ct| ct.contains("application/json"))
            .unwrap_or(false)
    }
}

/// 纯语法层插件生命周期阶段（不依赖 plugin 模块）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ParsedPluginStage {
    Prepare = 10,
    #[default]
    Transform = 20,
    Sign = 30,
    PostResponse = 40,
    OnFailure = 50,
}

/// 纯语法层插件指令（`@auth`, `@transform`, `@sign`, `@plugin`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPluginDirective {
    pub directive: String,
    pub name: String,
    pub stage: ParsedPluginStage,
    pub optional: bool,
    pub params: std::collections::HashMap<String, String>,
}

/// 纯语法层变量捕获声明（`@capture <name> from <source>`）
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParsedVariableCapture {
    pub name: String,
    pub source: String,
}

/// 请求元数据
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RequestMetadata {
    /// 请求名称（@name）
    pub name: Option<String>,

    /// 是否跳过该请求（@skip）
    pub skip: bool,

    /// 请求超时时间（@timeout，可选）
    pub timeout: Option<Duration>,

    /// 断言列表（@assert）
    pub assertions: Vec<String>,

    /// 变量捕获列表（@capture）
    pub captures: Vec<ParsedVariableCapture>,

    /// 是否为 SSE 请求（@sse）
    pub sse: bool,

    /// SSE 请求超时时间（@sse_timeout，可选）
    pub sse_timeout: Option<Duration>,

    /// SSE 最大事件数限制（@sse_max_events，可选）
    pub sse_max_events: Option<usize>,
    /// 新增：是否是测试用例
    pub is_test: bool,

    /// 新增：关联的 Mock 响应变体分支
    pub mock_variants: Vec<ParsedMockVariant>,

    /// 流同步输出文件路径（@stream_to，可选）
    pub stream_to: Option<String>,

    /// 是否追加流内容到同步文件（@stream_to 路径 append）
    pub stream_to_append: bool,

    /// 插件生命周期指令列表（@auth, @transform, @sign, @plugin）
    pub plugins: Vec<ParsedPluginDirective>,

    /// 请求重定向转发 URL（@forward_to，可选）
    pub forward_to: Option<String>,

    /// 是否是 WebSocket 请求（@websocket）
    pub websocket: bool,

    /// WebSocket 二进制帧解码器（@decoder，可选）
    pub decoder: Option<String>,

    /// WP-P2a：请求方法行的 1-based 行号（稳定定位 `<path>#L<行号>`；
    /// .http 与 .md 双解析路径均回填；缺席为 None）
    pub source_line: Option<usize>,

    /// 是否开启网络诊断（@diagnose）
    pub diagnose: bool,

    /// 是否为清理请求（@teardown，M3：常规阶段跳过，Finally 阶段逆拓扑执行）
    pub is_teardown: bool,

    /// 显式声明的敏感键（@sensitive，追加到脱敏策略）
    pub sensitive_keys: Vec<String>,

    /// 显式声明的豁免键（@no-redact，从脱敏策略中豁免）
    pub no_redact_keys: Vec<String>,

    /// M1 C2-3：@seed 阶段标记（F-08；与 is_teardown 互斥——校验在
    /// `validate_seed_consistency`，http_file 装配点按真实行号报 ParseError）
    pub seed: Option<SeedKind>,
}

/// M1 C2-3（F-06）：`# @seed` 的种子类型（裸 `# @seed` 缺省 [`SeedKind::Env`]）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedKind {
    /// 幂等写入：先探测（PUT/PATCH 缺省同 URL GET；POST 集合接口必须显式给
    /// probe-url，装配点 ParseError）——2xx 跳过写入、404 执行写入、其余判失败
    Ensure { probe_url: Option<String> },
    /// 普通环境准备（缺省）：请求即写入，@capture 产物进上下文
    Env,
    /// 现场准备：执行前预渲染严检未解析变量，命中 `SeedInputError`（exit 2、0 外发）
    Site,
    /// 密钥准备：@capture 产出的新值追加进脱敏集（secret_values + RedactionPolicy）
    Secret,
}

/// 解析出的元数据指令（中间状态）
#[derive(Debug, Clone, PartialEq)]
pub enum Metadata {
    Name(String),
    Skip(bool),
    Timeout(Duration),
    Assert(String),
    Capture {
        var_name: String,
        source: String,
    },
    Test,
    Sse(bool),
    SseTimeout(Duration),
    SseMaxEvents(usize),
    StreamTo {
        path: String,
        append: bool,
    },
    ForwardTo(String),
    BasePath(String),
    Websocket(bool),
    Decoder(String),
    Diagnose(bool),
    /// M3：清理请求标记（无参数）
    Teardown,
    /// M1 C2-3（F-06/F-08）：@seed 阶段标记
    Seed(SeedKind),
    /// 显式声明的敏感键列表（@sensitive）
    Sensitive(Vec<String>),
    /// 显式声明的豁免键列表（@no-redact）
    NoRedact(Vec<String>),
    /// 插件生命周期指令（@auth, @transform, @sign, @plugin）
    Plugin(ParsedPluginDirective),
}

/// 整个文件的解析结果
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedFile {
    /// 解析出的所有请求
    pub requests: Vec<ParsedRequest>,

    /// 源文件路径（用于错误报告）
    pub source_path: Option<PathBuf>,

    /// 文件级别的依赖声明 (### @depends-on <filename>)
    pub dependencies: Vec<String>,

    /// 新增：全局设计元数据规则
    pub metadata: FileMetadata,
}

impl ParsedFile {
    /// 创建一个新的空文件解析结果
    pub fn new() -> Self {
        Self {
            requests: Vec::new(),
            source_path: None,
            dependencies: Vec::new(),
            metadata: FileMetadata::default(),
        }
    }

    /// 设置源文件路径
    pub fn with_source_path(mut self, path: PathBuf) -> Self {
        self.source_path = Some(path);
        self
    }

    /// 添加一个请求
    pub fn add_request(&mut self, request: ParsedRequest) {
        self.requests.push(request);
    }

    /// 获取所有未标记为跳过的请求
    pub fn active_requests(&self) -> impl Iterator<Item = &ParsedRequest> {
        self.requests.iter().filter(|r| !r.should_skip())
    }
}

impl Default for ParsedFile {
    fn default() -> Self {
        Self::new()
    }
}

/// 解析错误类型
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// 文件格式错误
    #[error("Invalid format at line {line}: {message}")]
    InvalidFormat { line: usize, message: String },

    /// 缺少必需的 URL
    #[error("Missing URL at line {line}")]
    MissingUrl { line: usize },

    /// 无效的元数据
    #[error("Invalid metadata at line {line}: {message}")]
    InvalidMetadata { line: usize, message: String },

    /// 无效的 HTTP 方法
    #[error("Invalid HTTP method '{method}' at line {line}")]
    InvalidMethod { method: String, line: usize },

    /// 无效的 Header 格式
    #[error("Invalid header format at line {line}: expected 'Key: Value'")]
    InvalidHeader { line: usize },

    /// IO 错误
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    /// 空文件或没有找到请求
    #[error("No requests found in file")]
    NoRequests,
}

/// 解析结果类型别名
pub type ParseResult<T> = Result<T, ParseError>;

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-P2a：source_line 契约——方法行的 1-based 行号，.md 与 .http 双路径锁定
    #[test]
    fn test_source_line_contract_md_and_http() {
        // .md 围栏：行4 与行10 的 GET
        let md = "前言\n\n```http\nGET http://x/ok\n\n# @assert status == 200\n```\n\n```http\nGET http://x/boom\n\n# @assert status == 200\n```\n";
        let parsed = crate::parser::parse_document_by_path("doc.md", md).unwrap();
        assert_eq!(parsed.requests.len(), 2);
        assert_eq!(parsed.requests[0].metadata.source_line, Some(4));
        assert_eq!(parsed.requests[1].metadata.source_line, Some(10));

        // .http ### 分隔：### 在行1/5（不进块内容），方法行 3 与 6
        let http =
            "### first\n# @assert status == 200\nGET http://x/a\n\n### second\nGET http://x/b\n";
        let parsed = crate::parser::parse_document_by_path("a.http", http).unwrap();
        assert_eq!(parsed.requests.len(), 2);
        assert_eq!(parsed.requests[0].metadata.source_line, Some(3));
        assert_eq!(parsed.requests[1].metadata.source_line, Some(6));

        // 无分隔符直起：方法行在行1
        let bare = "GET http://x/c\n";
        let parsed = crate::parser::parse_document_by_path("b.http", bare).unwrap();
        assert_eq!(parsed.requests[0].metadata.source_line, Some(1));

        // 审查修正 B1 回归：混合语言文档——python 围栏在前，http 围栏行号不受错位
        let mixed = "前言\n\n```python\nprint(1)\n```\n\n```http\nGET http://x/a\n```\n";
        let parsed = crate::parser::parse_document_by_path("m.md", mixed).unwrap();
        assert_eq!(parsed.requests.len(), 1);
        assert_eq!(
            parsed.requests[0].metadata.source_line,
            Some(8),
            "python 围栏在前时 http 方法行仍在行 8"
        );
    }

    #[test]
    fn test_parsed_request_new() {
        let req = ParsedRequest::new(1);
        assert_eq!(req.line_number, 1);
        assert_eq!(req.method, None);
        assert_eq!(req.url, "");
        assert_eq!(req.headers.len(), 0);
        assert_eq!(req.body, None);
        assert!(!req.should_skip());
    }

    #[test]
    fn test_parsed_request_header_and_sse_helpers() {
        let mut req = ParsedRequest::new(1);
        req.headers.push((
            "Content-Type".into(),
            "application/json; charset=utf-8".into(),
        ));
        req.headers
            .push(("Accept".into(), "text/event-stream".into()));

        assert_eq!(
            req.header("content-type"),
            Some("application/json; charset=utf-8")
        );
        assert_eq!(
            req.header("CONTENT-TYPE"),
            Some("application/json; charset=utf-8")
        );
        assert!(req.has_header("accept"));
        assert!(!req.has_header("authorization"));
        assert_eq!(req.content_type(), Some("application/json; charset=utf-8"));
        assert!(req.is_json_content());
        assert!(req.is_sse_stream());

        let mut normal_req = ParsedRequest::new(2);
        assert!(!normal_req.is_sse_stream());
        assert!(!normal_req.is_json_content());
        normal_req.metadata.sse = true;
        assert!(normal_req.is_sse_stream());
    }

    #[test]
    fn test_method_or_default() {
        let mut req = ParsedRequest::new(1);
        assert_eq!(req.method_or_default(), "GET");

        req.method = Some("POST".to_string());
        assert_eq!(req.method_or_default(), "POST");
    }

    #[test]
    fn test_parsed_file_new() {
        let file = ParsedFile::new();
        assert_eq!(file.requests.len(), 0);
        assert_eq!(file.source_path, None);
    }

    #[test]
    fn test_parsed_file_with_source_path() {
        let file = ParsedFile::new().with_source_path(PathBuf::from("/test/file.http"));
        assert_eq!(file.source_path, Some(PathBuf::from("/test/file.http")));
    }

    #[test]
    fn test_active_requests() {
        let mut file = ParsedFile::new();

        let mut req1 = ParsedRequest::new(1);
        req1.url = "http://example.com".to_string();

        let mut req2 = ParsedRequest::new(5);
        req2.url = "http://example.org".to_string();
        req2.metadata.skip = true;

        file.add_request(req1);
        file.add_request(req2);

        let active: Vec<_> = file.active_requests().collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].url, "http://example.com");
    }
}
