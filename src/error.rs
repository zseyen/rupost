use thiserror::Error;

#[derive(Error, Debug)]
pub enum RupostError {
    #[error("解析错误: {0}")]
    ParseError(String),

    /// 运行环境或配置期错误（如非法 `SSL_CERT_FILE`——与语法/参数错同流 exit 2）
    #[error("配置错误: {0}")]
    InvalidConfig(String),

    #[error("无效的 URL: {0}")]
    InvalidUrl(String),

    #[error("HTTP 请求失败: {0}")]
    HttpError(#[from] reqwest::Error),

    #[error("网络错误: {0}")]
    NetworkError(String),

    #[error("IO 错误: {0}")]
    IoError(#[from] std::io::Error),

    #[error("JSON 解析错误: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("URL 解析错误: {0}")]
    UrlParseError(#[from] url::ParseError),

    #[error("使用了 base_url/baseUrl 变量，但是没有在当前环境中配置它。")]
    BaseUrlNotConfigured,

    #[error("构建请求失败: {0}")]
    RequestBuildFailed(String),

    #[error("请求执行失败: {0}")]
    RequestExecutionFailed(String),

    #[error("循环依赖错误: {0}")]
    CyclicDependency(String),

    #[error("找不到依赖文件: {missing_dep} (声明在文件: {file})")]
    DependencyNotFound { file: String, missing_dep: String },

    #[error("Cookie 处理错误: {0}")]
    CookieError(String),

    #[error("安全拦截: {0}")]
    SecurityViolation(String),

    /// 插件 Stdio IPC 通道错误（启动失败/管道 IO；协议级失败走失败分类学而非此变体）
    #[error("插件错误: {0}")]
    PluginError(String),

    /// 故障复现包工件读写/校验错误（WP-4 退出码契约：exit 2——工件 I/O 或完整性故障不得
    /// 掩盖测试执行结果，也区别于测试失败本身的 exit 1）
    #[error("故障复现包错误: {0}")]
    IncidentBundleError(String),

    /// 契约基线工件读写失败（WP-P2b 退出码契约：与 IncidentBundleError 同源——
    /// 工件 I/O 故障 exit 2，不与测试失败的 exit 1 混淆；损坏 JSON/不可写均入此）
    #[error("契约基线工件错误: {0}")]
    ContractBaselineError(String),

    /// 部署预检失败（M1 C2-2 / R6：任一预检项不满足或预检配置错误 → exit 2，
    /// 先于 @seed/主测试短路，不产出业务报告或复现包——04 §Stage 3 串联语义）
    #[error("部署预检失败: {0}")]
    PreflightFailed(String),

    /// @seed 输入不满足（M1 C2-3 / F-07：Site 种子执行前预渲染严检未解析变量）。
    /// 先于首个请求发出拦截（0 脏请求、0 外发），exit 2 与用法/配置错误同流
    /// （04 §Stage 3 串联语义；不经 TestResult::error 吞成 exit 1）
    #[error("@seed 输入不满足: {0}")]
    SeedInputError(String),

    /// 日志源配置期错误（M0 C1-1：命名源未找到 / 项目仓库源未放行 / slack 越界 /
    /// 明文凭据拒收 / URI 形态非法——均为「用法与配置」类，main.rs 注册为 exit 2；
    /// 抓取运行期来源故障不走此变体（三态 SourceError 上浮，不打断批次）
    #[error("日志源错误: {0}")]
    LogSourceError(String),

    /// 目标不存在（KI-8/KI-9：历史条目越界/短 ID 无匹配、导出 @name 过滤未命中）——
    /// 未命中必须可识别地非 0 退出；结构化变体同时满足 Other(String) 棘轮（登记簿 N1）
    #[error("{0}")]
    NotFound(String),

    /// 目标文件已存在且未获覆盖许可（KI-10：export -o / init / generate /
    /// history export 的「拒绝覆盖」契约一致化；`--force` 放行）
    #[error("{0}")]
    FileExists(String),

    /// 当前二进制未启用所需 Cargo feature（P0-1 slim 默认面）——构建/用法配置类，exit 2
    #[error("{0}")]
    FeatureRequired(String),

    #[error("{0}")]
    Other(String),
}

impl RupostError {
    /// 针对特定错误，提供解决该问题的操作指引
    pub fn suggestion(&self) -> Option<&'static str> {
        match self {
            RupostError::BaseUrlNotConfigured => Some(
                "请在 rupost.toml 对应的环境配置 base_url，或者在执行命令时使用 --env 选项指定环境 (如 `--env dev`)，或使用 `--var base_url=...` 传入变量。",
            ),
            RupostError::DependencyNotFound { .. } => Some(
                "请检查 @depends-on 指令中声明的依赖文件路径是否正确，并确认执行测试时指定了该依赖文件所在的目录或路径。",
            ),
            RupostError::SecurityViolation(msg) => {
                // KI-12：「目标已存在」与目录穿越/隐藏文件/扩展名白名单无关，
                // 附沙箱策略提示会误导排障——按消息上下文给对应处方
                if msg.contains("目标路径已存在") {
                    Some("请更换目标路径，或先删除既有文件/目录后重试（符号链接同样拒绝）。")
                } else {
                    Some(
                        "请求路径违反了沙箱安全策略（目录穿越/隐藏文件/扩展名白名单）。请确认目标路径位于工作区内且为允许的文档类型。",
                    )
                }
            }
            _ => None,
        }
    }

    /// 生成面向终端用户的友好提示字符串（包含可选的解决建议）
    pub fn to_user_friendly_string(&self) -> String {
        if let Some(sug) = self.suggestion() {
            format!("{}\n提示: {}", self, sug)
        } else {
            self.to_string()
        }
    }
}

// Add conversion from parser::ParseError
impl From<crate::parser::ParseError> for RupostError {
    fn from(err: crate::parser::ParseError) -> Self {
        RupostError::ParseError(err.to_string())
    }
}

/// Result type for rupost crate
pub type Result<T> = std::result::Result<T, RupostError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_to_user_friendly_string() {
        // 测试带有 suggestion 的错误
        let err = RupostError::BaseUrlNotConfigured;
        let err_str = err.to_user_friendly_string();
        assert!(err_str.contains("使用了 base_url/baseUrl 变量，但是没有在当前环境中配置它"));
        assert!(err_str.contains("提示: 请在 rupost.toml 对应的环境配置 base_url"));

        // 测试没有 suggestion 的错误
        let err_parse = RupostError::ParseError("invalid syntax".to_string());
        let err_parse_str = err_parse.to_user_friendly_string();
        assert_eq!(err_parse_str, "解析错误: invalid syntax");
    }

    /// KI-12：「目标已存在」类 SecurityViolation 给换路径/删除处方，
    /// 不再附带不相关的沙箱策略提示；真正路径违规仍保留原提示。
    #[test]
    fn test_security_violation_suggestion_by_context() {
        let exists = RupostError::SecurityViolation(
            "目标路径已存在，拒绝覆盖（符号链接同样拒绝）: inc (\"inc\")".to_string(),
        );
        let s = exists.to_user_friendly_string();
        assert!(s.contains("请更换目标路径"), "应有针对性处方: {s}");
        assert!(
            !s.contains("沙箱安全策略"),
            "不得附带不相关的沙箱策略提示: {s}"
        );

        let traversal = RupostError::SecurityViolation("路径越界: ../x".to_string());
        assert!(traversal.to_user_friendly_string().contains("沙箱安全策略"));
    }
}
