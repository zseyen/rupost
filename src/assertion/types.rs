use std::fmt;

/// 断言错误类型
#[derive(Debug, thiserror::Error)]
pub enum AssertError {
    #[error("Invalid assertion syntax: {0}")]
    InvalidSyntax(String),

    #[error("Invalid operator: {0}")]
    InvalidOperator(String),

    #[error("Invalid value: {0}")]
    InvalidValue(String),

    #[error("Path not found: {0}")]
    PathNotFound(String),

    #[error("Type mismatch: expected {expected}, got {actual}")]
    TypeMismatch { expected: String, actual: String },

    #[error("JSON parse error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("Value extraction failed: {0}")]
    ExtractionError(String),
}

/// 断言表达式
#[derive(Debug, Clone, PartialEq)]
pub enum AssertExpr {
    /// 比较断言: left op right
    Compare {
        left: ValuePath,
        op: CompareOp,
        right: AssertValue,
    },
    /// 存在性断言: path exists
    Exists { path: ValuePath },
    /// C-F1-2（F2）：反向存在性断言 `path not exists` / `path !exists`——
    /// 字段在→红、缺失→绿。与 `!=` 的语义分界（写死，勿混）：`not exists`
    /// 是**结构性**判定——显式 `null` 值算「在场」（红）；`!= None` 是
    /// **泛化空值**判定——null 与缺失同视（`body.x != None` 对两者都绿）。
    NotExists { path: ValuePath },
}

impl AssertExpr {
    /// 是否为否定断言（`not exists` / `!exists` / `not contains` / `!contains`）
    pub fn is_negative(&self) -> bool {
        matches!(
            self,
            Self::NotExists { .. }
                | Self::Compare {
                    op: CompareOp::NotContains,
                    ..
                }
        )
    }
}

/// 值路径 - 用于从响应中提取值
#[derive(Debug, Clone, PartialEq)]
pub enum ValuePath {
    /// HTTP 状态码
    Status,
    /// 响应 Header
    Header(String),
    /// JSON Body 路径（点号分隔的路径段）
    Body(Vec<String>),
    /// 响应时间（毫秒）
    ResponseTime,
    /// SSE 事件类型
    StreamEvent,
    /// SSE 事件 ID
    StreamId,
    /// SSE 事件 Body 路径
    StreamBody(Vec<String>),
    /// 统一大模型流规整内容
    StreamLlmContent,
    /// 诊断 DNS 延迟 (ms)
    TimingDns,
    /// 诊断 TCP 建连延迟 (ms)
    TimingTcp,
    /// 诊断 TLS 握手延迟 (ms)
    TimingTls,
    /// 诊断 HTTP TTFB 延迟 (ms)
    TimingTtfb,
    /// 证书剩余有效天数
    CertDays,
    /// 证书颁发者
    CertIssuer,
    /// 证书主题 SAN
    CertSubject,
}

impl fmt::Display for ValuePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValuePath::Status => write!(f, "status"),
            ValuePath::Header(name) => write!(f, "headers.{}", name),
            ValuePath::Body(segments) => write!(f, "body.{}", segments.join(".")),
            ValuePath::ResponseTime => write!(f, "response.time"),
            ValuePath::StreamEvent => write!(f, "stream.event"),
            ValuePath::StreamId => write!(f, "stream.id"),
            ValuePath::StreamBody(segments) => write!(f, "stream.body.{}", segments.join(".")),
            ValuePath::StreamLlmContent => write!(f, "stream.llm.content"),
            ValuePath::TimingDns => write!(f, "timing.dns"),
            ValuePath::TimingTcp => write!(f, "timing.tcp"),
            ValuePath::TimingTls => write!(f, "timing.tls"),
            ValuePath::TimingTtfb => write!(f, "timing.ttfb"),
            ValuePath::CertDays => write!(f, "cert.days_remaining"),
            ValuePath::CertIssuer => write!(f, "cert.issuer"),
            ValuePath::CertSubject => write!(f, "cert.subject"),
        }
    }
}

/// 比较运算符
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOp {
    Equal,          // ==
    NotEqual,       // !=
    Greater,        // >
    Less,           // <
    GreaterOrEqual, // >=
    LessOrEqual,    // <=
    Contains,       // contains
    /// NEG-1：否定包含断言 `!contains` / `not contains`（缺失空满足 `absent -> pass`）
    NotContains,
    Matches, // matches（正则，右值为模式）
}

/// C-F1-1（KI-15/F1）：`matches` 正则模式长度上限（字节）。ReDoS 复杂度护栏
/// 由 regex crate 线性时间引擎天然保证，此处只限模式本身的体量。
pub const MAX_MATCHES_PATTERN_LEN: usize = 512;

impl CompareOp {
    /// 从字符串解析运算符
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "==" => Some(Self::Equal),
            "!=" => Some(Self::NotEqual),
            ">" => Some(Self::Greater),
            "<" => Some(Self::Less),
            ">=" => Some(Self::GreaterOrEqual),
            "<=" => Some(Self::LessOrEqual),
            "contains" => Some(Self::Contains),
            "matches" => Some(Self::Matches),
            _ => Self::parse_not_contains(s),
        }
    }

    fn parse_not_contains(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("!contains") {
            return Some(Self::NotContains);
        }
        if let Some((head, tail)) = s.split_once(char::is_whitespace)
            && head.eq_ignore_ascii_case("not")
            && tail.trim().eq_ignore_ascii_case("contains")
        {
            return Some(Self::NotContains);
        }
        None
    }

    /// 转换为字符串表示
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Greater => ">",
            Self::Less => "<",
            Self::GreaterOrEqual => ">=",
            Self::LessOrEqual => "<=",
            Self::Contains => "contains",
            Self::NotContains => "!contains",
            Self::Matches => "matches",
        }
    }
}

impl fmt::Display for CompareOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// 断言值
#[derive(Debug, Clone, PartialEq)]
pub enum AssertValue {
    Number(f64),
    String(String),
    Bool(bool),
    Null,
    None, // 空值语义（用于表示 None、null、undefined 等缺失或空值）
    Array(Vec<AssertValue>),
    Object,
}

impl fmt::Display for AssertValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssertValue::Number(n) => write!(f, "{}", n),
            AssertValue::String(s) => write!(f, "\"{}\"", s),
            AssertValue::Bool(b) => write!(f, "{}", b),
            AssertValue::Null => write!(f, "null"),
            AssertValue::None => write!(f, "None"),
            AssertValue::Array(_) => write!(f, "array"),
            AssertValue::Object => write!(f, "object"),
        }
    }
}

impl AssertValue {
    /// JSON 数组元素的精确标量等值判定（严格类型匹配，不做子串模糊匹配）
    fn array_element_equals(&self, target: &AssertValue) -> bool {
        match (self, target) {
            (AssertValue::Number(a), AssertValue::Number(b)) => a == b,
            (AssertValue::String(a), AssertValue::String(b)) => a == b,
            (AssertValue::Bool(a), AssertValue::Bool(b)) => a == b,
            (AssertValue::Null | AssertValue::None, AssertValue::Null | AssertValue::None) => true,
            _ => false,
        }
    }

    /// 比较两个值
    pub fn compare(&self, op: CompareOp, other: &AssertValue) -> Result<bool, AssertError> {
        match (self, other) {
            // JSON 数组精确元素成员判断（置于 Null/None 通配臂之前以支持数组含 null 场景）
            (AssertValue::Array(items), target)
                if matches!(op, CompareOp::Contains | CompareOp::NotContains) =>
            {
                let found = items.iter().any(|item| item.array_element_equals(target));
                Ok(match op {
                    CompareOp::Contains => found,
                    CompareOp::NotContains => !found,
                    _ => unreachable!(),
                })
            }

            // 数字比较：两侧均由十进制文本解析而来，精确相等即是正确语义。
            // f64::EPSILON 是 1.0 附近的 ULP，不是通用容差——会让 1e-20 == 0 假相等。
            (AssertValue::Number(a), AssertValue::Number(b)) => Ok(match op {
                CompareOp::Equal => a == b,
                CompareOp::NotEqual => a != b,
                CompareOp::Greater => a > b,
                CompareOp::Less => a < b,
                CompareOp::GreaterOrEqual => a >= b,
                CompareOp::LessOrEqual => a <= b,
                CompareOp::Contains | CompareOp::NotContains => {
                    return Err(AssertError::TypeMismatch {
                        expected: "string or array".to_string(),
                        actual: "number".to_string(),
                    });
                }
                CompareOp::Matches => {
                    return Err(AssertError::TypeMismatch {
                        expected: "string".to_string(),
                        actual: "number".to_string(),
                    });
                }
            }),

            // 字符串比较
            (AssertValue::String(a), AssertValue::String(b)) => Ok(match op {
                CompareOp::Equal => a == b,
                CompareOp::NotEqual => a != b,
                CompareOp::Contains => a.contains(b),
                CompareOp::NotContains => !a.contains(b),
                // C-F1-1（KI-15/F1）：正则匹配——右值为模式。空模式拒绝（防
                // 「永远绿」假守护）；超长拒绝（体量护栏）；非法正则显式报错。
                // 复杂度爆炸不可能：regex crate 为线性时间引擎。
                CompareOp::Matches => {
                    if b.is_empty() {
                        return Err(AssertError::InvalidValue(
                            "Empty regex pattern is rejected (would match everything)".to_string(),
                        ));
                    }
                    if b.len() > MAX_MATCHES_PATTERN_LEN {
                        return Err(AssertError::InvalidValue(format!(
                            "Regex pattern too long: {} bytes > {} limit",
                            b.len(),
                            MAX_MATCHES_PATTERN_LEN
                        )));
                    }
                    match regex::Regex::new(b) {
                        Ok(re) => re.is_match(a),
                        Err(e) => {
                            return Err(AssertError::InvalidValue(format!(
                                "Invalid regex pattern {b:?}: {e}"
                            )));
                        }
                    }
                }
                _ => {
                    return Err(AssertError::TypeMismatch {
                        expected: "number".to_string(),
                        actual: "string".to_string(),
                    });
                }
            }),

            // 布尔比较
            (AssertValue::Bool(a), AssertValue::Bool(b)) => Ok(match op {
                CompareOp::Equal => a == b,
                CompareOp::NotEqual => a != b,
                _ => {
                    return Err(AssertError::InvalidOperator(format!(
                        "Operator {} not supported for boolean values",
                        op
                    )));
                }
            }),

            // Null 与 None 的空值比较对齐
            (AssertValue::Null, AssertValue::Null)
            | (AssertValue::None, AssertValue::None)
            | (AssertValue::Null, AssertValue::None)
            | (AssertValue::None, AssertValue::Null) => Ok(match op {
                CompareOp::Equal => true,
                CompareOp::NotEqual => false,
                _ => {
                    return Err(AssertError::InvalidOperator(format!(
                        "Operator {} not supported for null/None",
                        op
                    )));
                }
            }),

            // Null 或 None 与其他类型比较
            (AssertValue::Null, _)
            | (_, AssertValue::Null)
            | (AssertValue::None, _)
            | (_, AssertValue::None) => Ok(match op {
                CompareOp::Equal => false,
                CompareOp::NotEqual => true,
                _ => {
                    return Err(AssertError::InvalidOperator(format!(
                        "Operator {} not supported for null/None comparison",
                        op
                    )));
                }
            }),

            // contains / !contains 非字符串且非数组左值统一给出清晰提示
            _ if matches!(op, CompareOp::Contains | CompareOp::NotContains) => {
                Err(AssertError::TypeMismatch {
                    expected: "string or array".to_string(),
                    actual: format!("{:?}", self),
                })
            }

            // 类型不匹配
            _ => Err(AssertError::TypeMismatch {
                expected: format!("{:?}", other),
                actual: format!("{:?}", self),
            }),
        }
    }
}

/// 断言数据提取接口
pub trait AssertTarget {
    fn extract_status(&self) -> Result<f64, AssertError>;
    fn extract_header(&self, name: &str) -> Result<String, AssertError>;
    fn extract_body(&self, segments: &[String]) -> Result<AssertValue, AssertError>;
    fn extract_response_time(&self) -> Result<f64, AssertError>;
    fn extract_stream_event(&self) -> Result<String, AssertError>;
    fn extract_stream_id(&self) -> Result<String, AssertError>;
    fn extract_stream_body(&self, segments: &[String]) -> Result<AssertValue, AssertError>;
    fn extract_stream_llm_content(&self) -> Result<String, AssertError>;
    fn extract_timing_dns(&self) -> Result<f64, AssertError>;
    fn extract_timing_tcp(&self) -> Result<f64, AssertError>;
    fn extract_timing_tls(&self) -> Result<f64, AssertError>;
    fn extract_timing_ttfb(&self) -> Result<f64, AssertError>;
    fn extract_cert_days(&self) -> Result<f64, AssertError>;
    fn extract_cert_issuer(&self) -> Result<String, AssertError>;
    fn extract_cert_subject(&self) -> Result<String, AssertError>;
}

/// 断言结果
#[derive(Debug, Clone)]
pub struct AssertionResult {
    /// 原始断言字符串
    pub raw: String,

    /// 是否通过
    pub passed: bool,

    /// 实际值（字符串表示）
    pub actual: Option<String>,

    /// 期望描述
    pub expected: String,

    /// 失败消息
    pub message: Option<String>,

    /// SSE 事件流索引（若是流断言，1-based 索引）
    pub stream_event_index: Option<usize>,
}

impl AssertionResult {
    /// 设置流事件索引
    pub fn with_stream_index(mut self, index: usize) -> Self {
        self.stream_event_index = Some(index);
        self
    }

    /// 创建成功的断言结果
    pub fn success(raw: String, actual: String, expected: String) -> Self {
        Self {
            raw,
            passed: true,
            actual: Some(actual),
            expected,
            message: None,
            stream_event_index: None,
        }
    }

    /// 创建失败的断言结果
    pub fn failure(raw: String, actual: String, expected: String, message: String) -> Self {
        Self {
            raw,
            passed: false,
            actual: Some(actual),
            expected,
            message: Some(message),
            stream_event_index: None,
        }
    }

    /// 创建错误的断言结果（解析或执行错误）
    pub fn error(raw: String, error: AssertError) -> Self {
        Self {
            raw,
            passed: false,
            actual: None,
            expected: String::new(),
            message: Some(error.to_string()),
            stream_event_index: None,
        }
    }

    /// 是否为否定断言（`not exists` / `!exists` / `not contains` / `!contains`）
    pub fn is_negative(&self) -> bool {
        match super::parser::parse_assertion(&self.raw) {
            Ok(expr) => expr.is_negative(),
            Err(_) => self.expected == "not exists" || self.expected.starts_with("!contains "),
        }
    }

    /// 是否通过缺失空满足（`absent -> pass`）通过：否定断言、最终通过且实际值为缺失标记 `"not found"`
    /// （注：真实响应字符串 `"not found"` 经 `AssertValue::Display` 渲染为带引号的 `"\"not found\""`，不会误判）
    pub fn is_absent_satisfied(&self) -> bool {
        self.passed && self.is_negative() && self.actual.as_deref() == Some("not found")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_number_equality_is_exact_not_epsilon() {
        // 回归：此前 (a-b).abs() < f64::EPSILON 让极小值与 0 假相等
        let tiny = AssertValue::Number(1e-20);
        let zero = AssertValue::Number(0.0);
        assert!(!tiny.compare(CompareOp::Equal, &zero).unwrap());
        assert!(tiny.compare(CompareOp::NotEqual, &zero).unwrap());

        // 正常相等/不等语义不受影响
        let a = AssertValue::Number(42.0);
        assert!(
            a.compare(CompareOp::Equal, &AssertValue::Number(42.0))
                .unwrap()
        );
        assert!(
            !a.compare(CompareOp::Equal, &AssertValue::Number(42.5))
                .unwrap()
        );
    }

    #[test]
    fn test_compare_op_from_str() {
        assert_eq!(CompareOp::parse("=="), Some(CompareOp::Equal));
        assert_eq!(CompareOp::parse("!="), Some(CompareOp::NotEqual));
        assert_eq!(CompareOp::parse(">"), Some(CompareOp::Greater));
        assert_eq!(CompareOp::parse("<"), Some(CompareOp::Less));
        assert_eq!(CompareOp::parse(">="), Some(CompareOp::GreaterOrEqual));
        assert_eq!(CompareOp::parse("<="), Some(CompareOp::LessOrEqual));
        assert_eq!(CompareOp::parse("contains"), Some(CompareOp::Contains));
        // C-F1-1（KI-15/F1）
        assert_eq!(CompareOp::parse("matches"), Some(CompareOp::Matches));
        assert_eq!(CompareOp::Matches.as_str(), "matches");
        // NEG-1（C2-CS-1）
        assert_eq!(CompareOp::parse("!contains"), Some(CompareOp::NotContains));
        assert_eq!(
            CompareOp::parse("not contains"),
            Some(CompareOp::NotContains)
        );
        assert_eq!(
            CompareOp::parse("NOT   CONTAINS"),
            Some(CompareOp::NotContains)
        );
        assert_eq!(CompareOp::parse("!CONTAINS"), Some(CompareOp::NotContains));
        assert_eq!(CompareOp::NotContains.as_str(), "!contains");
        assert_eq!(CompareOp::parse("invalid"), None);
    }

    /// NEG-1（C2-CS-1）`NotContains` 值比较决策表：子串命中→false / 不命中→true /
    /// 数字与 null 左值→显式报错（不静默放行类型错误）。
    #[test]
    fn test_not_contains_compare_decision_table() {
        let s = AssertValue::String("hello world".to_string());
        assert!(
            !s.compare(
                CompareOp::NotContains,
                &AssertValue::String("world".to_string())
            )
            .unwrap()
        );
        assert!(
            s.compare(
                CompareOp::NotContains,
                &AssertValue::String("error".to_string())
            )
            .unwrap()
        );
        assert!(matches!(
            AssertValue::Number(42.0).compare(
                CompareOp::NotContains,
                &AssertValue::String("42".to_string())
            ),
            Err(AssertError::TypeMismatch { .. })
        ));
        assert!(matches!(
            AssertValue::Null.compare(
                CompareOp::NotContains,
                &AssertValue::String("err".to_string())
            ),
            Err(AssertError::InvalidOperator(_))
        ));
    }

    /// C-F1-1（KI-15/F1）`matches` 决策表：命中/不命中/锚点量词/空模式/超长/
    /// 非法正则/数字左值类型不匹配。反假守护：删字符串臂的 Matches 分支 →
    /// 落入 `_` 捕获报 TypeMismatch，前两臂确定性变红。
    #[test]
    fn test_matches_regex_decision_table() {
        let actual = AssertValue::String("user-7".to_string());
        // 命中
        assert!(
            actual
                .compare(
                    CompareOp::Matches,
                    &AssertValue::String("^user-[0-9]+$".to_string())
                )
                .unwrap()
        );
        // 不命中
        assert!(
            !actual
                .compare(
                    CompareOp::Matches,
                    &AssertValue::String("^admin$".to_string())
                )
                .unwrap()
        );
        // 部分匹配语义（无锚点 = 搜索）
        assert!(
            actual
                .compare(
                    CompareOp::Matches,
                    &AssertValue::String("er-[0-9]".to_string())
                )
                .unwrap()
        );

        // 空模式拒绝（防永远绿假守护）
        let err = actual
            .compare(CompareOp::Matches, &AssertValue::String(String::new()))
            .unwrap_err();
        assert!(err.to_string().contains("Empty regex pattern"), "{err}");

        // 超长拒绝（体量护栏）
        let long = AssertValue::String("a".repeat(MAX_MATCHES_PATTERN_LEN + 1));
        let err = actual.compare(CompareOp::Matches, &long).unwrap_err();
        assert!(err.to_string().contains("too long"), "{err}");
        // 上限内合法（求值成功与否无关命中，只关不报错）
        let at_limit = AssertValue::String("a".repeat(MAX_MATCHES_PATTERN_LEN));
        assert!(actual.compare(CompareOp::Matches, &at_limit).is_ok());

        // 非法正则显式报错
        let err = actual
            .compare(
                CompareOp::Matches,
                &AssertValue::String("^user-[unclosed".to_string()),
            )
            .unwrap_err();
        assert!(err.to_string().contains("Invalid regex"), "{err}");

        // 数字左值 → 类型不匹配（同 contains 语义）
        let num = AssertValue::Number(7.0);
        let err = num
            .compare(
                CompareOp::Matches,
                &AssertValue::String("[0-9]+".to_string()),
            )
            .unwrap_err();
        assert!(matches!(err, AssertError::TypeMismatch { .. }), "{err}");
    }

    #[test]
    fn test_assert_value_compare_numbers() {
        let a = AssertValue::Number(10.0);
        let b = AssertValue::Number(5.0);

        assert!(
            a.compare(CompareOp::Equal, &AssertValue::Number(10.0))
                .unwrap()
        );
        assert!(a.compare(CompareOp::Greater, &b).unwrap());
        assert!(b.compare(CompareOp::Less, &a).unwrap());
        assert!(a.compare(CompareOp::GreaterOrEqual, &b).unwrap());
        assert!(b.compare(CompareOp::LessOrEqual, &a).unwrap());
        assert!(!a.compare(CompareOp::Equal, &b).unwrap());
    }

    #[test]
    fn test_assert_value_compare_strings() {
        let a = AssertValue::String("hello world".to_string());
        let b = AssertValue::String("world".to_string());

        assert!(a.compare(CompareOp::Contains, &b).unwrap());
        assert!(
            a.compare(
                CompareOp::Equal,
                &AssertValue::String("hello world".to_string())
            )
            .unwrap()
        );
        assert!(!a.compare(CompareOp::Equal, &b).unwrap());
    }

    #[test]
    fn test_value_path_display() {
        assert_eq!(ValuePath::Status.to_string(), "status");
        assert_eq!(
            ValuePath::Header("content-type".to_string()).to_string(),
            "headers.content-type"
        );
        assert_eq!(
            ValuePath::Body(vec!["user".to_string(), "id".to_string()]).to_string(),
            "body.user.id"
        );
        assert_eq!(ValuePath::ResponseTime.to_string(), "response.time");
        assert_eq!(ValuePath::StreamEvent.to_string(), "stream.event");
        assert_eq!(ValuePath::StreamId.to_string(), "stream.id");
        assert_eq!(
            ValuePath::StreamBody(vec!["choices".to_string(), "text".to_string()]).to_string(),
            "stream.body.choices.text"
        );
    }

    #[test]
    fn test_assertion_result_absent_satisfied_decision_table() {
        // 1. not exists / !exists 缺失通过 → is_negative + is_absent_satisfied
        let ne_absent = AssertionResult::success(
            "body.err not exists".to_string(),
            "not found".to_string(),
            "not exists".to_string(),
        );
        assert!(ne_absent.is_negative());
        assert!(ne_absent.is_absent_satisfied());

        let bang_exists_absent = AssertionResult::success(
            "body.err !exists".to_string(),
            "not found".to_string(),
            "not exists".to_string(),
        );
        assert!(bang_exists_absent.is_negative());
        assert!(bang_exists_absent.is_absent_satisfied());

        // 2. !contains 缺失通过 → is_negative + is_absent_satisfied
        let nc_absent = AssertionResult::success(
            r#"body.msg !contains "fatal""#.to_string(),
            "not found".to_string(),
            r#"!contains "fatal""#.to_string(),
        );
        assert!(nc_absent.is_negative());
        assert!(nc_absent.is_absent_satisfied());

        // 3. !contains 在场通过（含字面字符串 "not found"）→ is_negative 但 NOT absent_satisfied
        let nc_present = AssertionResult::success(
            r#"body.msg !contains "fatal""#.to_string(),
            r#""not found""#.to_string(),
            r#"!contains "fatal""#.to_string(),
        );
        assert!(nc_present.is_negative());
        assert!(!nc_present.is_absent_satisfied());

        // 4. 否定断言失败 → is_negative 但 NOT absent_satisfied
        let nc_failed = AssertionResult::failure(
            r#"body.msg !contains "fatal""#.to_string(),
            r#""fatal error""#.to_string(),
            r#"!contains "fatal""#.to_string(),
            "matched".to_string(),
        );
        assert!(nc_failed.is_negative());
        assert!(!nc_failed.is_absent_satisfied());

        // 5. 正向断言（即使右值含 "not exists" 字面量或 == None 缺失）→ 均非否定断言
        let eq_literal = AssertionResult::success(
            r#"body.msg == "not exists""#.to_string(),
            r#""not exists""#.to_string(),
            r#"== "not exists""#.to_string(),
        );
        assert!(!eq_literal.is_negative());
        assert!(!eq_literal.is_absent_satisfied());

        let exists_missing = AssertionResult::failure(
            "body.token exists".to_string(),
            "not found".to_string(),
            "exists".to_string(),
            "missing".to_string(),
        );
        assert!(!exists_missing.is_negative());
        assert!(!exists_missing.is_absent_satisfied());
    }
}
