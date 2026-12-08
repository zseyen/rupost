use crate::parser::types::{
    Metadata, ParseError, ParseResult, ParsedPluginDirective, ParsedPluginStage,
    ParsedVariableCapture, RequestMetadata, SeedKind,
};
use std::time::Duration;

/// 主解析函数（统一入口）
pub fn parse_metadata(line: &str) -> ParseResult<Option<Metadata>> {
    parse_metadata_at(line, 0)
}

/// 带真实行号的解析入口（KI-22：空名等元数据错误必须报真实行号而非 0）
pub fn parse_metadata_at(line: &str, line_no: usize) -> ParseResult<Option<Metadata>> {
    let line = line.trim();
    if !line.starts_with('@') {
        return Ok(None);
    }

    // 分割指令和内容：@directive content
    // KI-1/KI-1c 容错归一：无空格时再按 '=' / ':' 切（`# @name=Third` / `# @name:Fourth`），
    // 指令尾部 ':' 剥掉（`# @name: Other`）——三者此前整段落入未知指令被静默丢弃（name: null）。
    let (directive, content) = match line.split_once(|c: char| c.is_whitespace()) {
        Some((d, c)) => (d, c.trim()),
        None => match line.split_once('=') {
            Some((d, c)) => (d, c.trim()),
            None => match line.split_once(':') {
                Some((d, c)) => (d, c.trim()),
                None => (line, ""),
            },
        },
    };
    let directive = directive.trim_end_matches(':');

    match directive {
        "@name" => parse_name(content, line_no).map(Some),
        "@skip" => parse_skip(content).map(Some),
        "@timeout" => parse_timeout(content).map(Some),
        "@assert" => parse_assert(content, line_no).map(Some),
        "@capture" => parse_capture(content).map(Some),
        "@test" => Ok(Some(Metadata::Test)),
        "@sse" => parse_sse(content).map(Some),
        "@sse_timeout" => parse_sse_timeout(content).map(Some),
        "@sse_max_events" => parse_sse_max_events(content).map(Some),
        "@stream_to" => parse_stream_to(content).map(Some),
        "@forward_to" => parse_forward_to(content).map(Some),
        "@base_path" => parse_base_path(content).map(Some),
        "@websocket" => parse_websocket(content).map(Some),
        "@decoder" => parse_decoder(content).map(Some),
        "@diagnose" => parse_diagnose(content).map(Some),
        "@teardown" => Ok(Some(Metadata::Teardown)),
        "@seed" => parse_seed(content, line_no).map(Some),
        "@sensitive" => parse_key_list(content).map(|keys| Some(Metadata::Sensitive(keys))),
        "@no-redact" => parse_key_list(content).map(|keys| Some(Metadata::NoRedact(keys))),
        "@auth" | "@transform" | "@sign" | "@plugin" => {
            parse_plugin_directive(directive, content).map(Some)
        }
        _ => Ok(None), // 未识别的元数据
    }
}

/// 应用元数据到 RequestMetadata
#[inline]
pub fn apply_metadata(metadata: &Metadata, target: &mut RequestMetadata) {
    match metadata {
        Metadata::Name(name) => {
            target.name = Some(name.clone());
        }
        Metadata::Skip(skip) => {
            target.skip = *skip;
        }
        Metadata::Timeout(duration) => {
            target.timeout = Some(*duration);
        }
        Metadata::Assert(expr) => {
            target.assertions.push(expr.clone());
        }
        Metadata::Capture { var_name, source } => {
            target.captures.push(ParsedVariableCapture {
                name: var_name.clone(),
                source: source.clone(),
            });
        }
        Metadata::Test => {
            target.is_test = true;
        }
        Metadata::Sse(sse) => {
            target.sse = *sse;
        }
        Metadata::SseTimeout(duration) => {
            target.sse_timeout = Some(*duration);
        }
        Metadata::SseMaxEvents(count) => {
            target.sse_max_events = Some(*count);
        }
        Metadata::StreamTo { path, append } => {
            target.stream_to = Some(path.clone());
            target.stream_to_append = *append;
        }
        Metadata::ForwardTo(url) => {
            target.forward_to = Some(url.clone());
        }
        Metadata::BasePath(_) => {}
        Metadata::Websocket(ws) => {
            target.websocket = *ws;
        }
        Metadata::Decoder(decoder) => {
            target.decoder = Some(decoder.clone());
        }
        Metadata::Diagnose(diagnose) => {
            target.diagnose = *diagnose;
        }
        Metadata::Teardown => {
            target.is_teardown = true;
        }
        Metadata::Seed(kind) => {
            target.seed = Some(kind.clone());
        }
        Metadata::Sensitive(keys) => {
            target.sensitive_keys.extend(keys.clone());
        }
        Metadata::NoRedact(keys) => {
            target.no_redact_keys.extend(keys.clone());
        }
        Metadata::Plugin(directive) => {
            target.plugins.push(directive.clone());
        }
    }
}

// === 各个解析器实现 ===

// === @seed 解析与装配点校验（M1 C2-3 / F-06） ===

/// `# @seed [env | site | secret | ensure [<probe-url>]]`——裸 `@seed` 缺省 [`SeedKind::Env`]
fn parse_seed(content: &str, line_no: usize) -> ParseResult<Metadata> {
    let tokens: Vec<&str> = content.split_whitespace().collect();
    let unexpected = |extra: &str| ParseError::InvalidMetadata {
        line: line_no, // KI-22：报真实行号
        message: format!(
            "Invalid @seed syntax: unexpected argument `{extra}` (example: `# @seed ensure {{{{base}}}}/items/42`)"
        ),
    };
    let kind = match tokens.first().copied() {
        // 四型严格分词：多余参数一律显式拒绝（与 ensure 同严格度，防拼写
        // 漂移静默吞参——如 `@seed envs` 走未知 kind 报错而非误配 env）
        None | Some("env") | Some("site") | Some("secret") => {
            if let Some(extra) = tokens.get(1) {
                return Err(unexpected(extra));
            }
            match tokens.first().copied() {
                Some("site") => SeedKind::Site,
                Some("secret") => SeedKind::Secret,
                _ => SeedKind::Env,
            }
        }
        Some("ensure") => {
            if let Some(extra) = tokens.get(2) {
                return Err(unexpected(extra));
            }
            SeedKind::Ensure {
                probe_url: tokens.get(1).map(|s| (*s).to_string()),
            }
        }
        Some(other) => {
            return Err(ParseError::InvalidMetadata {
                line: line_no,
                message: format!(
                    "Invalid @seed kind `{other}`. Valid kinds: env | site | secret | ensure [<probe-url>] (bare `@seed` defaults to env)"
                ),
            });
        }
    };
    Ok(Metadata::Seed(kind))
}

/// M1 C2-3 装配点校验（F-02 互斥 + F-06 ensure 方法规则）——需要请求方法与
/// 真实行号上下文，在 http_file 装配 `ParsedRequest` 处调用；解析期报
/// `ParseError` → 套件载入即 exit 2（AF-5 校验先行同流）
pub fn validate_seed_consistency(
    method: Option<&str>,
    metadata: &RequestMetadata,
    line_no: usize,
) -> ParseResult<()> {
    let Some(kind) = &metadata.seed else {
        return Ok(());
    };
    if metadata.is_teardown {
        return Err(ParseError::InvalidMetadata {
            line: line_no,
            message:
                "@seed 与 @teardown 互斥：同一请求不得同时标记（seed 是写入前置，teardown 是清理收尾）"
                    .to_string(),
        });
    }
    if let SeedKind::Ensure { probe_url: None } = kind
        && method.is_some_and(|m| m.eq_ignore_ascii_case("POST"))
    {
        return Err(ParseError::InvalidMetadata {
            line: line_no,
            message: "@seed ensure 缺少 <probe-url>：POST 集合接口无幂等探测位，必须显式给出探测 URL（example: `# @seed ensure {{base}}/items/42`）"
                .to_string(),
        });
    }
    Ok(())
}

/// 解析以逗号或空白字符分隔的键名列表，统一小写化并过滤空项
fn parse_key_list(content: &str) -> ParseResult<Vec<String>> {
    let keys: Vec<String> = content
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(keys)
}

/// 解析插件语义注解：@auth, @transform, @sign, @plugin
///
/// 语法契约（03-plugin-spi-and-degradation.md §4.1 唯一权威）：
/// - 阶段由注解本身决定（`@auth`=Prepare / `@transform`=Transform / `@sign`=Sign），
///   `stage=` / `priority=` 等底层调度魔数已彻底废除，出现即语法错误（05 ADR-D6）；
/// - 可选声明唯一拼写为 `?optional` 后缀（P1-1 裁决，`optional=true` 废除）；
/// - 参数分词采用引号感知状态机（支持 `"..."` / `'...'`），含空格参数不被撕裂。
fn parse_plugin_directive(directive: &str, content: &str) -> ParseResult<Metadata> {
    let content = content.trim();
    if content.is_empty() {
        return Err(ParseError::InvalidMetadata {
            line: 0,
            message: format!("{} directive requires at least a plugin name", directive),
        });
    }

    let default_stage = match directive {
        "@auth" => ParsedPluginStage::Prepare,
        "@transform" => ParsedPluginStage::Transform,
        "@sign" => ParsedPluginStage::Sign,
        _ => ParsedPluginStage::Transform,
    };

    let mut tokens = tokenize_plugin_args(content).into_iter();
    let name = strip_surrounding_quotes(&tokens.next().unwrap()).to_string();

    let stage = default_stage;
    let mut optional = false;
    let mut params = std::collections::HashMap::new();

    for raw_token in tokens {
        let token = strip_surrounding_quotes(&raw_token).to_string();
        if token == "?optional" {
            optional = true;
        } else if let Some((k, v)) = token.split_once('=') {
            match k {
                // 已废除的底层调度魔数：显式报错引导迁移，绝不静默吞掉
                "stage" | "priority" => {
                    return Err(ParseError::InvalidMetadata {
                        line: 0,
                        message: format!(
                            "'{k}=' 已废除：阶段由注解决定（@auth/@transform/@sign），执行顺序为阶段内书写行序，无需 {k}"
                        ),
                    });
                }
                "optional" => {
                    return Err(ParseError::InvalidMetadata {
                        line: 0,
                        message: "'optional=' 已废除：请使用 ?optional 后缀声明可选降级"
                            .to_string(),
                    });
                }
                _ => {
                    params.insert(k.to_string(), strip_surrounding_quotes(v).to_string());
                }
            }
        } else {
            // 走查缺口 #6 家族收尾（审查漏项 2）：裸 token（漏写 '='）此前静默
            // 忽略——与 stage=/optional= 的显式报错先例对齐，fail-fast
            return Err(ParseError::InvalidMetadata {
                line: 0,
                message: format!("插件参数 '{token}' 缺少 '='（写法应为 key=value）"),
            });
        }
    }

    let dir_name = directive.strip_prefix('@').unwrap_or(directive).to_string();
    Ok(Metadata::Plugin(ParsedPluginDirective {
        directive: dir_name,
        name,
        stage,
        optional,
        params,
    }))
}

/// 引号感知的插件参数分词器：顶层空白分词，`"..."` / `'...'` 内的空白不撕裂
/// （引号剥除由 `strip_surrounding_quotes` 统一处理）。
fn tokenize_plugin_args(content: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    for ch in content.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            // 转义语义（与 resolver 宏分词一致）：反斜杠只作转义标记，
            // 下一字符原样保留（`\"` → `"`），反斜杠本身不进参数值
            '\\' if in_quote.is_some() => {
                escaped = true;
            }
            q @ ('\'' | '"') if in_quote == Some(q) => {
                in_quote = None;
                cur.push(ch);
            }
            q @ ('\'' | '"') if in_quote.is_none() => {
                in_quote = Some(q);
                cur.push(ch);
            }
            c if c.is_whitespace() && in_quote.is_none() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

/// 剥除首尾配对引号（成对才剥除，不成对视为字面量）
fn strip_surrounding_quotes(s: &str) -> &str {
    let b = s.as_bytes();
    if b.len() >= 2
        && (b[0] == b'"' && b[b.len() - 1] == b'"' || b[0] == b'\'' && b[b.len() - 1] == b'\'')
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn parse_diagnose(content: &str) -> ParseResult<Metadata> {
    let value = if content.is_empty() {
        true
    } else {
        content.parse::<bool>().unwrap_or(true)
    };
    Ok(Metadata::Diagnose(value))
}

fn parse_name(content: &str, line_no: usize) -> ParseResult<Metadata> {
    // KI-1：`# @name = GetUser` / `# @name: Other` 的 `=` / `:` 是分隔符而非名字的
    // 一部分（README/quickstart 示例写法），剥掉后取名字；非法写法不再静默成
    // 空名字导致 `--only @X` / `export -n X` 全部落空。
    let name = content.trim_start_matches(['=', ':']).trim();
    if name.is_empty() {
        return Err(ParseError::InvalidMetadata {
            line: line_no, // KI-22：报真实行号
            message: "Invalid @name syntax. Name cannot be empty (example: `# @name Login`)"
                .to_string(),
        });
    }
    Ok(Metadata::Name(name.to_string()))
}

fn parse_skip(content: &str) -> ParseResult<Metadata> {
    let value = if content.is_empty() {
        true
    } else {
        content.parse::<bool>().unwrap_or(true)
    };
    Ok(Metadata::Skip(value))
}

fn parse_timeout(content: &str) -> ParseResult<Metadata> {
    let duration = parse_duration(content)?;
    Ok(Metadata::Timeout(duration))
}

fn parse_assert(content: &str, line_no: usize) -> ParseResult<Metadata> {
    // C-F1-1（KI-15/F1）：`matches` 静态正则模式解析期严检——非法正则/空/超长
    // 模式属配置错误（suite 加载即报错 → exit 2），不等运行期才红。`{{var}}`
    // 模板运行期才展开，此处跳过（展开后非法由求值期捕获为断言失败）。
    if let Err(e) = crate::assertion::validate_matches_pattern(content) {
        return Err(ParseError::InvalidMetadata {
            line: line_no, // P3-1：指名真实行号（与 parse_name 的 KI-22 同规）
            message: e.to_string(),
        });
    }
    // N2（AF-5）：全部断言语法解析期严检——运行期求值器走同一 `parse_assertion`
    // （`{{var}}` 占位在 parse 层同为不透明文本），故「载入期拒绝」与「运行期会
    // 失败」完全同集：语法错的断言在 suite 加载即 exit 2、0 请求，不等请求
    // 发出后才红（外部审计 N2：`status ?? 200` 实证请求先外发后报错）。
    if let Err(e) = crate::assertion::parse_assertion(content) {
        return Err(ParseError::InvalidMetadata {
            line: line_no, // P3-1：同上（原误报 line 0）
            message: e.to_string(),
        });
    }
    Ok(Metadata::Assert(content.to_string()))
}

fn parse_capture(content: &str) -> ParseResult<Metadata> {
    let mut parts = content.split_whitespace();
    let var_name = parts.next().ok_or_else(|| ParseError::InvalidMetadata {
        line: 0,
        message: "Invalid @capture syntax. Expected: @capture <var> from <source>".to_string(),
    })?;

    let from_keyword = parts.next().ok_or_else(|| ParseError::InvalidMetadata {
        line: 0,
        message: "Invalid @capture syntax. Expected: @capture <var> from <source>".to_string(),
    })?;

    if from_keyword != "from" {
        return Err(ParseError::InvalidMetadata {
            line: 0,
            message: "Invalid @capture syntax. Expected: @capture <var> from <source>".to_string(),
        });
    }

    // 提取 from 后面的所有内容（保留空格，如正则表达式）。
    // 必须跳过变量名再定位 `from`：变量名本身含 "from"（如 from_id）时，
    // content.find("from") 会命中变量名内的子串导致源表达式错位。
    let after_var = &content[var_name.len()..];
    let from_idx = var_name.len() + after_var.find("from").unwrap();
    let source = content[from_idx + "from".len()..].trim();

    if source.is_empty() {
        return Err(ParseError::InvalidMetadata {
            line: 0,
            message: "Invalid @capture syntax. Source cannot be empty".to_string(),
        });
    }

    Ok(Metadata::Capture {
        var_name: var_name.to_string(),
        source: source.to_string(),
    })
}

fn parse_sse(content: &str) -> ParseResult<Metadata> {
    let value = if content.is_empty() {
        true
    } else {
        content.parse::<bool>().unwrap_or(true)
    };
    Ok(Metadata::Sse(value))
}

fn parse_sse_timeout(content: &str) -> ParseResult<Metadata> {
    let duration = parse_duration(content)?;
    Ok(Metadata::SseTimeout(duration))
}

fn parse_sse_max_events(content: &str) -> ParseResult<Metadata> {
    let count: usize = content.parse().map_err(|_| ParseError::InvalidMetadata {
        line: 0,
        message: format!("Invalid max events count: {}", content),
    })?;
    Ok(Metadata::SseMaxEvents(count))
}

fn parse_stream_to(content: &str) -> ParseResult<Metadata> {
    let mut parts = content.split_whitespace();
    let path = parts.next().ok_or_else(|| ParseError::InvalidMetadata {
        line: 0,
        message: "Invalid @stream_to syntax. Expected: @stream_to <path> [append|overwrite]"
            .to_string(),
    })?;

    let mode = parts.next().unwrap_or("overwrite");
    let append = mode == "append";

    Ok(Metadata::StreamTo {
        path: path.to_string(),
        append,
    })
}

fn parse_forward_to(content: &str) -> ParseResult<Metadata> {
    if content.is_empty() {
        return Err(ParseError::InvalidMetadata {
            line: 0,
            message: "@forward_to URL cannot be empty".to_string(),
        });
    }
    Ok(Metadata::ForwardTo(content.to_string()))
}

fn parse_base_path(content: &str) -> ParseResult<Metadata> {
    if content.is_empty() {
        return Err(ParseError::InvalidMetadata {
            line: 0,
            message: "@base_path cannot be empty".to_string(),
        });
    }
    Ok(Metadata::BasePath(content.to_string()))
}

/// 解析时间字符串（支持 "5s", "1000ms", "2m" 以及带等号的 "= 3s", "= 100ms"）
pub fn parse_duration(s: &str) -> ParseResult<Duration> {
    let s = s.trim();
    let s = s.strip_prefix('=').unwrap_or(s).trim();

    if let Some(ms) = s.strip_suffix("ms") {
        let millis: u64 = ms.parse().map_err(|_| ParseError::InvalidMetadata {
            line: 0,
            message: format!("Invalid duration: {}", s),
        })?;
        Ok(Duration::from_millis(millis))
    } else if let Some(sec) = s.strip_suffix('s') {
        let secs: u64 = sec.parse().map_err(|_| ParseError::InvalidMetadata {
            line: 0,
            message: format!("Invalid duration: {}", s),
        })?;
        Ok(Duration::from_secs(secs))
    } else if let Some(min) = s.strip_suffix('m') {
        let mins: u64 = min.parse().map_err(|_| ParseError::InvalidMetadata {
            line: 0,
            message: format!("Invalid duration: {}", s),
        })?;
        Ok(Duration::from_secs(mins * 60))
    } else {
        Err(ParseError::InvalidMetadata {
            line: 0,
            message: format!("Duration must end with 'ms', 's', or 'm': {}", s),
        })
    }
}

fn parse_websocket(content: &str) -> ParseResult<Metadata> {
    let value = if content.is_empty() {
        true
    } else {
        content.parse::<bool>().unwrap_or(true)
    };
    Ok(Metadata::Websocket(value))
}

fn parse_decoder(content: &str) -> ParseResult<Metadata> {
    if content.is_empty() {
        return Err(ParseError::InvalidMetadata {
            line: 0,
            message: "@decoder value cannot be empty".to_string(),
        });
    }
    Ok(Metadata::Decoder(content.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_name() {
        let result = parse_metadata("@name Test Request").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "Test Request"));
    }

    /// KI-1/KI-1c：文档示例的 `= X` / `: X` / `=X` 写法必须解析出干净的名字，
    /// 不再得到 "= X" 或静默 null。
    #[test]
    fn test_parse_name_strips_separator_prefixes() {
        // README/quickstart 写法：`# @name = GetUser`
        let result = parse_metadata("@name = GetUser").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "GetUser"));

        // KI-1c：`# @name: Other`
        let result = parse_metadata("@name: Other").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "Other"));

        // KI-1c：`# @name=Third`（无空格）
        let result = parse_metadata("@name=Third").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "Third"));

        // 紧凑写法 `@name=Login`
        let result = parse_metadata("@name =Login").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "Login"));

        // 无分隔符的常规写法不受影响
        let result = parse_metadata("@name Login").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "Login"));
    }

    /// KI-1：非法写法显式报错，不静默吞掉。
    #[test]
    fn test_parse_name_empty_is_error() {
        assert!(parse_metadata("@name").is_err());
        assert!(parse_metadata("@name =").is_err());
        assert!(parse_metadata("@name :").is_err());
    }

    /// KI-21：`# @name:Fourth`（冒号无空格）此前整行落入未知指令被静默丢弃。
    #[test]
    fn test_parse_name_colon_no_space_form() {
        let result = parse_metadata("@name:Fourth").unwrap().unwrap();
        assert!(matches!(result, Metadata::Name(ref s) if s == "Fourth"));
    }

    /// KI-22：空名报错必须携带真实行号，而非硬编码 0。
    #[test]
    fn test_parse_empty_name_reports_real_line() {
        let err = parse_metadata_at("@name =", 7).unwrap_err();
        assert!(err.to_string().contains("line 7"), "{err}");
    }

    #[test]
    fn test_parse_skip() {
        let result = parse_metadata("@skip").unwrap().unwrap();
        assert!(matches!(result, Metadata::Skip(true)));

        let result = parse_metadata("@skip false").unwrap().unwrap();
        assert!(matches!(result, Metadata::Skip(false)));
    }

    #[test]
    fn test_parse_timeout() {
        let result = parse_metadata("@timeout 5s").unwrap().unwrap();
        assert!(matches!(result, Metadata::Timeout(d) if d == Duration::from_secs(5)));
    }

    #[test]
    fn test_parse_duration_with_equals() {
        let d = parse_duration("= 3s").unwrap();
        assert_eq!(d, Duration::from_secs(3));
        let d = parse_duration("=100ms").unwrap();
        assert_eq!(d, Duration::from_millis(100));
    }

    #[test]
    fn test_parse_assert() {
        let result = parse_metadata("@assert status == 200").unwrap().unwrap();
        assert!(matches!(result, Metadata::Assert(ref s) if s == "status == 200"));
    }

    /// C-F1-1（KI-15/F1）：`matches` 静态非法正则在 @assert 解析期即拒绝
    /// （ParseError::InvalidMetadata → RupostError::ParseError → exit 2），
    /// 合法正则照常通过。（反假守护：删 parse_assert 内的校验调用 → 两臂
    /// 确定性变红——非法臂变 Ok，契约测试锁定黑盒 rc=2 行为。）
    #[test]
    fn test_parse_assert_matches_regex_validated_at_parse_time() {
        // 非法正则 → 解析错误
        let err = parse_metadata(r#"@assert body.name matches "^user-[unclosed""#).unwrap_err();
        assert!(
            err.to_string().contains("Invalid regex"),
            "expected invalid-regex parse error, got: {err}"
        );
        // 合法正则 → 照常存储
        let result = parse_metadata(r#"@assert body.name matches "^user-[0-9]+$""#)
            .unwrap()
            .unwrap();
        assert!(matches!(result, Metadata::Assert(_)));
        // {{var}} 模板占位 → 运行期才展开，解析期放行
        let result = parse_metadata(r#"@assert body.name matches "{{pattern}}""#)
            .unwrap()
            .unwrap();
        assert!(matches!(result, Metadata::Assert(_)));
    }

    #[test]
    fn test_parse_capture() {
        let result = parse_metadata("@capture token from body.token")
            .unwrap()
            .unwrap();
        assert!(matches!(
            result,
            Metadata::Capture { ref var_name, ref source }
            if var_name == "token" && source == "body.token"
        ));
    }

    #[test]
    fn test_parse_capture_var_name_containing_from() {
        // 回归：变量名含 "from" 子串时，此前 content.find("from") 命中变量名，
        // 源表达式被错切成 "_id from body.id"，捕获静默失效。
        let result = parse_metadata("@capture from_id from body.id")
            .unwrap()
            .unwrap();
        assert!(matches!(
            result,
            Metadata::Capture { ref var_name, ref source }
            if var_name == "from_id" && source == "body.id"
        ));

        // 变量名恰好叫 from
        let result = parse_metadata("@capture from from body.x")
            .unwrap()
            .unwrap();
        assert!(matches!(
            result,
            Metadata::Capture { ref var_name, ref source }
            if var_name == "from" && source == "body.x"
        ));

        // regex 源内部的 "from" 不受影响
        let result = parse_metadata(r#"@capture from_date from regex "from (\d+)""#)
            .unwrap()
            .unwrap();
        assert!(matches!(
            result,
            Metadata::Capture { ref var_name, ref source }
            if var_name == "from_date" && source == r#"regex "from (\d+)""#
        ));
    }

    #[test]
    fn test_parse_capture_invalid() {
        let result = parse_metadata("@capture invalid syntax");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_capture_with_spaces() {
        let result =
            parse_metadata(r#"@capture token from regex <input name="csrf" value="([^"]+)">"#)
                .unwrap()
                .unwrap();
        assert!(matches!(
            result,
            Metadata::Capture { ref var_name, ref source }
            if var_name == "token" && source == r#"regex <input name="csrf" value="([^"]+)">"#
        ));
    }

    #[test]
    fn test_parse_sse() {
        let result = parse_metadata("@sse").unwrap().unwrap();
        assert!(matches!(result, Metadata::Sse(true)));

        let result = parse_metadata("@sse false").unwrap().unwrap();
        assert!(matches!(result, Metadata::Sse(false)));
    }

    #[test]
    fn test_parse_sse_timeout() {
        let result = parse_metadata("@sse_timeout 10s").unwrap().unwrap();
        assert!(matches!(result, Metadata::SseTimeout(d) if d == Duration::from_secs(10)));
    }

    #[test]
    fn test_parse_sse_max_events() {
        let result = parse_metadata("@sse_max_events 50").unwrap().unwrap();
        assert!(matches!(result, Metadata::SseMaxEvents(50)));
    }

    #[test]
    fn test_parse_stream_to() {
        let result = parse_metadata("@stream_to ./output.md").unwrap().unwrap();
        assert!(
            matches!(result, Metadata::StreamTo { ref path, append } if path == "./output.md" && !append)
        );

        let result = parse_metadata("@stream_to ./log.txt append")
            .unwrap()
            .unwrap();
        assert!(
            matches!(result, Metadata::StreamTo { ref path, append } if path == "./log.txt" && append)
        );
    }

    #[test]
    fn test_parse_forward_to() {
        let result = parse_metadata("@forward_to http://my-proxy.com")
            .unwrap()
            .unwrap();
        assert!(matches!(result, Metadata::ForwardTo(ref url) if url == "http://my-proxy.com"));
    }

    #[test]
    fn test_parse_diagnose() {
        let result = parse_metadata("@diagnose").unwrap().unwrap();
        assert!(matches!(result, Metadata::Diagnose(true)));

        let result = parse_metadata("@diagnose false").unwrap().unwrap();
        assert!(matches!(result, Metadata::Diagnose(false)));

        let mut target = RequestMetadata::default();
        apply_metadata(&Metadata::Diagnose(true), &mut target);
        assert!(target.diagnose);
    }

    #[test]
    fn test_parse_unrecognized() {
        let result = parse_metadata("@unknown directive").unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_websocket_and_decoder() {
        let result = parse_metadata("@websocket").unwrap().unwrap();
        assert!(matches!(result, Metadata::Websocket(true)));

        let result = parse_metadata("@websocket false").unwrap().unwrap();
        assert!(matches!(result, Metadata::Websocket(false)));

        let result = parse_metadata("@decoder messagepack").unwrap().unwrap();
        assert!(matches!(result, Metadata::Decoder(ref s) if s == "messagepack"));
    }
    /// M3：@teardown 解析与应用（无参数指令）
    #[test]
    fn test_teardown_metadata_parse_and_apply() {
        let result = parse_metadata("@teardown").unwrap();
        assert!(matches!(result, Some(Metadata::Teardown)));

        let mut target = RequestMetadata::default();
        apply_metadata(&Metadata::Teardown, &mut target);
        assert!(target.is_teardown);

        // 带尾部空白的形态
        let result = parse_metadata("  @teardown  ").unwrap();
        assert!(matches!(result, Some(Metadata::Teardown)));

        // 非 teardown 请求不受影响
        let mut plain = RequestMetadata::default();
        apply_metadata(&Metadata::Test, &mut plain);
        assert!(!plain.is_teardown);
    }

    /// 走查缺口 #6 家族收尾（审查漏项 2）：@plugin 系指令的裸 token（漏写 '='）
    /// 此前静默忽略——现 fail-fast ParseError（与 stage=/optional= 先例对齐）
    #[test]
    fn test_plugin_directive_bare_token_is_parse_error() {
        let err = parse_metadata("@sign hmac-sha256 key=abc bareword")
            .expect_err("裸 token 必须 ParseError");
        let msg = match &err {
            ParseError::InvalidMetadata { message, .. } => message.clone(),
            other => panic!("应为 InvalidMetadata: {other:?}"),
        };
        assert!(
            msg.contains("bareword") && msg.contains("缺少 '='"),
            "{msg}"
        );
        // 全 key=value 形态不受影响
        assert!(parse_metadata("@sign hmac-sha256 key=abc").is_ok());
    }

    /// Step 4 Red 测试：@sensitive 与 @no-redact 元数据解析与应用
    #[test]
    fn test_sensitive_and_no_redact_metadata() {
        // 1. @sensitive 支持多值逗号与空白分隔，且小写规范化
        let res = parse_metadata("@sensitive X-Sentry-Key, fastly_key  custom-token")
            .unwrap()
            .expect("should parse @sensitive");
        assert_eq!(
            res,
            Metadata::Sensitive(vec![
                "x-sentry-key".to_string(),
                "fastly_key".to_string(),
                "custom-token".to_string()
            ])
        );

        // 2. @no-redact 解析与小写规范化
        let res = parse_metadata("@no-redact next_token, cursor, Page_Token")
            .unwrap()
            .expect("should parse @no-redact");
        assert_eq!(
            res,
            Metadata::NoRedact(vec![
                "next_token".to_string(),
                "cursor".to_string(),
                "page_token".to_string()
            ])
        );

        // 3. 应用到 RequestMetadata
        let mut meta = RequestMetadata::default();
        apply_metadata(&res, &mut meta);
        assert_eq!(
            meta.no_redact_keys,
            vec!["next_token", "cursor", "page_token"]
        );

        let sensitive_meta = Metadata::Sensitive(vec!["x-secret".to_string()]);
        apply_metadata(&sensitive_meta, &mut meta);
        assert_eq!(meta.sensitive_keys, vec!["x-secret"]);
    }

    #[test]
    fn test_parse_plugin_directives_contract() {
        // 1. @auth 默认进入 Prepare 阶段，支持 ?optional
        let res = parse_metadata("@auth aws-sigv4 region=us-east-1 service=s3 ?optional")
            .unwrap()
            .expect("should parse @auth");
        if let Metadata::Plugin(p) = res {
            assert_eq!(p.directive, "auth");
            assert_eq!(p.name, "aws-sigv4");
            assert_eq!(p.stage, ParsedPluginStage::Prepare);
            assert!(p.optional);
            assert_eq!(p.params.get("region").unwrap(), "us-east-1");
            assert_eq!(p.params.get("service").unwrap(), "s3");
        } else {
            panic!("Expected Metadata::Plugin");
        }

        // 2. 引号感知分词：含空格的参数值不被撕裂（04 套件 5 契约）
        let res = parse_metadata(r#"@auth oauth2 scope="read:orders write:orders""#)
            .unwrap()
            .expect("should parse quoted scope");
        if let Metadata::Plugin(p) = res {
            assert_eq!(p.params.get("scope").unwrap(), "read:orders write:orders");
        } else {
            panic!("Expected Metadata::Plugin");
        }

        // 3. @transform 默认进入 Transform 阶段，支持显式引号
        let res = parse_metadata(r#"@transform aes-gcm key="my-secret-key""#)
            .unwrap()
            .expect("should parse @transform");
        if let Metadata::Plugin(p) = res {
            assert_eq!(p.directive, "transform");
            assert_eq!(p.name, "aes-gcm");
            assert_eq!(p.stage, ParsedPluginStage::Transform);
            assert!(!p.optional);
            assert_eq!(p.params.get("key").unwrap(), "my-secret-key");
        } else {
            panic!("Expected Metadata::Plugin");
        }

        // 4. @sign 默认进入 Sign 阶段
        let res = parse_metadata("@sign hmac-sha256")
            .unwrap()
            .expect("should parse @sign");
        if let Metadata::Plugin(p) = res {
            assert_eq!(p.directive, "sign");
            assert_eq!(p.name, "hmac-sha256");
            assert_eq!(p.stage, ParsedPluginStage::Sign);
        } else {
            panic!("Expected Metadata::Plugin");
        }

        // 5. @plugin 兼容写法（默认 Transform 阶段）+ ?optional
        let res = parse_metadata("@plugin custom-tool ?optional")
            .unwrap()
            .expect("should parse @plugin");
        if let Metadata::Plugin(ref p) = res {
            assert_eq!(p.directive, "plugin");
            assert_eq!(p.name, "custom-tool");
            assert_eq!(p.stage, ParsedPluginStage::Transform);
            assert!(p.optional);
        } else {
            panic!("Expected Metadata::Plugin");
        }

        // 6. 应用到 RequestMetadata
        let mut req_meta = RequestMetadata::default();
        apply_metadata(&res, &mut req_meta);
        assert_eq!(req_meta.plugins.len(), 1);
        assert_eq!(req_meta.plugins[0].name, "custom-tool");
    }

    /// 已废除的底层调度魔数（stage=/priority=/optional=true）必须显式报错，
    /// 绝不静默吞掉或降级（05 ADR-D6 防复活清单 + 反静默哲学）
    #[test]
    fn test_parse_plugin_abolished_magic_numbers_rejected() {
        for input in [
            "@plugin custom-tool stage=sign",
            "@auth aws-sigv4 priority=99",
            "@sign hmac-sha256 optional=true",
        ] {
            match parse_metadata(input) {
                Err(ParseError::InvalidMetadata { message, .. }) => {
                    assert!(
                        message.contains("已废除"),
                        "error should cite abolition, got: {message}"
                    );
                    let hint_matches = input.contains("stage=") && message.contains("阶段由注解")
                        || input.contains("priority=") && message.contains("无需 priority")
                        || input.contains("optional=") && message.contains("?optional");
                    assert!(hint_matches, "guidance mismatch for {input}: {message}");
                }
                other => panic!("expected InvalidMetadata for {input}, got: {other:?}"),
            }
        }
    }

    /// M1 C2-3（F-06）：@seed 四型解析表——裸缺省 Env、显式三型、ensure 含/缺
    /// probe-url；行号真实上报（KI-22 同流）
    #[test]
    fn seed_parse_table() {
        let cases = [
            ("@seed", SeedKind::Env),
            ("@seed env", SeedKind::Env),
            ("  @seed  site  ", SeedKind::Site),
            ("@seed secret", SeedKind::Secret),
            ("@seed ensure", SeedKind::Ensure { probe_url: None }),
            (
                "@seed ensure {{base}}/items/42",
                SeedKind::Ensure {
                    probe_url: Some("{{base}}/items/42".to_string()),
                },
            ),
        ];
        for (line, want) in cases {
            let parsed = parse_metadata_at(line, 7).unwrap();
            assert!(
                matches!(&parsed, Some(Metadata::Seed(k)) if *k == want),
                "{line:?} -> {parsed:?}"
            );
        }
    }

    /// M1 C2-3：@seed 语法错误表——未知 kind、ensure 多余参数，均指名真实行号
    #[test]
    fn seed_parse_errors_table() {
        for (line, fragment, line_no) in [
            ("@seed bootstrap", "Invalid @seed kind", 3usize),
            (
                "@seed ensure {{base}}/a {{base}}/b",
                "unexpected argument",
                11,
            ),
            // 严格性对齐（review 审计）：env/site/secret 同样拒绝多余参数
            ("@seed env prod", "unexpected argument", 5),
            ("@seed site {{base}}", "unexpected argument", 7),
        ] {
            match parse_metadata_at(line, line_no) {
                Err(ParseError::InvalidMetadata { line, message }) => {
                    assert_eq!(line, line_no, "必须报真实行号: {message}");
                    assert!(message.contains(fragment), "{line_no}: {message}");
                }
                other => panic!("expected InvalidMetadata for {line:?}, got: {other:?}"),
            }
        }
    }

    /// M1 C2-3 装配点校验表（F-02 互斥 + F-06 ensure 方法规则）：
    /// PUT/PATCH 缺省同 URL 探测合法；POST 集合接口必须显式 probe-url
    /// （大小写不敏感）；显式 probe 后 POST 合法；非 seed 请求免检
    #[test]
    fn seed_consistency_table() {
        let ensure_no_probe = RequestMetadata {
            seed: Some(SeedKind::Ensure { probe_url: None }),
            ..Default::default()
        };
        let ensure_with_probe = RequestMetadata {
            seed: Some(SeedKind::Ensure {
                probe_url: Some("{{base}}/items/42".to_string()),
            }),
            ..Default::default()
        };

        assert!(validate_seed_consistency(Some("PUT"), &ensure_no_probe, 1).is_ok());
        assert!(validate_seed_consistency(Some("PATCH"), &ensure_no_probe, 1).is_ok());
        assert!(validate_seed_consistency(Some("GET"), &ensure_no_probe, 1).is_ok());
        assert!(validate_seed_consistency(Some("POST"), &ensure_no_probe, 2).is_err());
        assert!(validate_seed_consistency(Some("post"), &ensure_no_probe, 2).is_err());
        assert!(validate_seed_consistency(Some("POST"), &ensure_with_probe, 3).is_ok());
        assert!(validate_seed_consistency(Some("DELETE"), &RequestMetadata::default(), 5).is_ok());

        // F-02：@seed 与 @teardown 互斥（装配点后检——指令书写顺序无关）
        let mut both = RequestMetadata {
            seed: Some(SeedKind::Env),
            ..Default::default()
        };
        both.is_teardown = true;
        match validate_seed_consistency(Some("PUT"), &both, 4) {
            Err(ParseError::InvalidMetadata { line, message }) => {
                assert_eq!(line, 4);
                assert!(message.contains("互斥"), "{message}");
            }
            other => panic!("expected mutual-exclusion error, got: {other:?}"),
        }
    }
}
