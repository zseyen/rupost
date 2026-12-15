/// T2：链式值溯源（生成语义执行计划 §4，PRD `2026-11-04-p1-batch-*.md` §三 T2）。
/// 历史存的是已解析快照，链式数据流（登录产出 token → 下游注入）被打平；
/// 导出时逆向重建：上游 `# @capture <name> from <source>` + 下游 `{{name}}`。
/// 算法（PRD 定案）：按时间序遍历，下游高熵候选（≥8 字符）反序搜上游响应
/// （反序就近先得 = 就近消歧，tie 由遍历方向锁定）；scheme 前缀剥离后精确匹配；
/// Cookie 链删头（对现行 Cookie 模板化的显式例外）；派生型（Basic/HMAC）不识别。
use crate::history::model::HistoryEntry;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// 下游候选的最小熵（字符数）——防 `1`/`true` 等平凡值误报
const MIN_ENTROPY: usize = 8;

/// F4 SSOT：静态/低熵传输响应头（小写，按 ASCII 升序），不参与 `header.<name>` 溯源池，
/// 防止 `Content-Type: application/json` 等常见协议头被误捕获为 `@capture`。
const STATIC_LOW_ENTROPY_RESPONSE_HEADERS: &[&str] = &[
    "accept-ranges",
    "age",
    "cache-control",
    "connection",
    "content-encoding",
    "content-length",
    "content-type",
    "date",
    "expires",
    "keep-alive",
    "pragma",
    "server",
    "strict-transport-security",
    "transfer-encoding",
    "vary",
    "via",
    "x-content-type-options",
    "x-frame-options",
];

fn is_static_low_entropy_header(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    STATIC_LOW_ENTROPY_RESPONSE_HEADERS
        .binary_search(&lower.as_str())
        .is_ok()
        || lower.starts_with("access-control-allow-")
}

/// 将已剥离 `?query` 与 `#fragment` 的 URL 拆分为 `(origin, path)`。
/// 兼容标准 `https://host:port/a/b` 与模板化 `{{base_url}}/a/b` 两种形态，避免把 host 误当路径段。
pub(crate) fn split_url_origin_and_path(before_query_or_hash: &str) -> (&str, &str) {
    if let Some(scheme_pos) = before_query_or_hash.find("://") {
        let after_scheme = scheme_pos + 3;
        match before_query_or_hash[after_scheme..].find('/') {
            Some(rel_slash) => before_query_or_hash.split_at(after_scheme + rel_slash),
            None => (before_query_or_hash, ""),
        }
    } else if before_query_or_hash.starts_with('/') {
        ("", before_query_or_hash)
    } else if let Some(slash_pos) = before_query_or_hash.find('/') {
        before_query_or_hash.split_at(slash_pos)
    } else {
        (before_query_or_hash, "")
    }
}

/// 一条溯源链：上游产出 → 下游注入
#[derive(Debug, Clone, PartialEq)]
pub struct TracedLink {
    /// 下游原始值（已剥离 scheme 前缀后的核心值）
    pub value: String,
    /// 上游条目下标
    pub upstream_idx: usize,
    /// capture 变量名（由产出路径叶子派生）
    pub capture_name: String,
    /// 上游 capture 源（`body.<path>` / `header.<name>` / `cookie.<name>`）
    pub capture_source: String,
    /// 若为 true，仅允许替换下游 CSRF 请求头（防止短 CSRF 值误替换普通头/query/body）
    pub csrf_header_only: bool,
}

/// Cookie 链：上游 Set-Cookie 下发的 cookie 名集合（下游 Cookie 头删头依据）
#[derive(Debug, Default)]
pub struct TracePlan {
    pub links: Vec<TracedLink>,
    pub upstream_cookie_names: Vec<String>,
    /// 小写 Cookie 名 → 首次在响应 `Set-Cookie` 中出现的条目下标（保证仅剥离下游旧 Cookie）
    pub upstream_cookie_first_seen: HashMap<String, usize>,
}

impl TracePlan {
    /// 针对第 `entry_idx` 条请求的 `Cookie:` 头，剥离已被上游（`up_idx < entry_idx`）
    /// `Set-Cookie` 接管的旧 Cookie 对。
    /// - 全部被剥离（无剩余 Cookie）→ 返回 `None`（省略整条 `Cookie:` 头，改走 Cookie Jar）
    /// - 仍有非上游 Cookie 残留 → 返回 `Some(remaining)`
    pub fn strip_upstream_cookies(&self, entry_idx: usize, cookie_header: &str) -> Option<String> {
        let mut remaining = Vec::new();
        for seg in cookie_header.split(';') {
            let trimmed = seg.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((cname, _)) = trimmed.split_once('=') {
                let key = cname.trim().to_ascii_lowercase();
                if self
                    .upstream_cookie_first_seen
                    .get(&key)
                    .is_some_and(|&up_idx| up_idx < entry_idx)
                {
                    continue;
                }
            }
            remaining.push(trimmed);
        }
        if remaining.is_empty() {
            None
        } else {
            Some(remaining.join("; "))
        }
    }
}

fn uuid_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")
            .expect("valid uuid regex")
    })
}

/// 收集单条上游响应的产出值：body JSON 字符串叶子（`body.<path>`）、响应头（`header.<name>`）
/// 以及 `Set-Cookie` 中的 Cookie 键值（`cookie.<name>`，用于 XSRF-TOKEN → X-CSRF-Token 联动）。
fn upstream_values(entry: &HistoryEntry, entry_idx: usize, out: &mut Vec<(String, String, usize)>) {
    if let Some(body) = &entry.response.body
        && let Ok(json) = serde_json::from_str::<Value>(body)
    {
        collect_body_leaves(&json, "", entry_idx, out);
    }
    for (name, value) in entry.response.headers.iter() {
        let raw = String::from_utf8_lossy(value.as_bytes()).into_owned();
        // lossy 收集：非 ASCII 证据值保真进溯源（旧 to_str() 过滤使该值不被
        // 模板化、原样硬编码进生成用例）
        if name.as_str().eq_ignore_ascii_case("set-cookie") {
            let pair = raw.split(';').next().unwrap_or("");
            if let Some((cname, cval)) = pair.split_once('=') {
                let cname = cname.trim();
                let cval = cval.trim();
                if !cname.is_empty() && !cval.is_empty() {
                    out.push((format!("cookie.{cname}"), cval.to_string(), entry_idx));
                }
            }
        }
        if !is_static_low_entropy_header(name.as_str()) {
            out.push((format!("header.{}", name.as_str()), raw, entry_idx));
        }
    }
}

pub(crate) fn is_csrf_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "x-csrf-token" | "x-xsrf-token" | "x-csrftoken"
    )
}

fn is_csrf_cookie(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "xsrf-token" | "csrf-token" | "csrftoken"
    )
}

fn collect_body_leaves(
    value: &Value,
    path: &str,
    entry_idx: usize,
    out: &mut Vec<(String, String, usize)>,
) {
    match value {
        Value::String(s) => {
            let leaf = if path.is_empty() { "root" } else { path };
            out.push((format!("body.{leaf}"), s.clone(), entry_idx));
        }
        Value::Object(map) => {
            for (k, v) in map {
                let child = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                collect_body_leaves(v, &child, entry_idx, out);
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                collect_body_leaves(v, &format!("{path}[{i}]"), entry_idx, out);
            }
        }
        _ => {}
    }
}

/// 下游候选值剥离 scheme 前缀（`Bearer X`/`bearer X` → `X`；无空格原样）
fn strip_scheme(value: &str) -> &str {
    match value.split_once(' ') {
        Some((scheme, rest))
            if scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("token") =>
        {
            rest.trim()
        }
        _ => value,
    }
}

/// 下游候选收集：仅取 JSON 字符串叶子值
fn collect_candidate_values(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Object(map) => {
            for (_, v) in map {
                collect_candidate_values(v, out);
            }
        }
        Value::Array(items) => {
            for v in items {
                collect_candidate_values(v, out);
            }
        }
        _ => {}
    }
}

/// capture 变量名：产出路径叶子派生（slug 化；`body.data.access_token` → `access_token`，
/// 与 header 键名同规则；冲突由调用方 generate 管线的 used_names 语义外处理——v1 直接用叶子）
fn capture_name_from_source(source: &str) -> String {
    let leaf = source.rsplit('.').next().unwrap_or("value");
    let slug: String = leaf
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = slug.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "value".to_string()
    } else {
        trimmed
    }
}

fn is_key_sensitive(key: &str, policy: Option<&crate::security::redact::RedactionPolicy>) -> bool {
    if let Some(p) = policy {
        p.is_sensitive(key)
    } else {
        crate::security::redact::is_sensitive_key(key)
    }
}

/// 构建溯源计划（纯函数，时间序即拓扑序）：
/// 对每个下游条目的候选值（Header/Body JSON 叶子/query），反序搜索上游产出精确命中。
pub fn build_trace_plan(entries: &[HistoryEntry]) -> TracePlan {
    build_trace_plan_with_policy(entries, None)
}

/// 接受显式脱敏策略的溯源计划构建入口
pub fn build_trace_plan_with_policy(
    entries: &[HistoryEntry],
    policy: Option<&crate::security::redact::RedactionPolicy>,
) -> TracePlan {
    let mut plan = TracePlan::default();

    // Cookie 链：上游 Set-Cookie 下发的 cookie 名及首次出现下标
    let mut csrf_cookies_seen: Vec<(String, usize)> = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        for (name, value) in entry.response.headers.iter() {
            if name.as_str().eq_ignore_ascii_case("set-cookie")
                && let Some((cookie_name, _)) =
                    String::from_utf8_lossy(value.as_bytes()).split_once('=')
            {
                let trimmed = cookie_name.trim().to_string();
                if !trimmed.is_empty() {
                    if !plan.upstream_cookie_names.contains(&trimmed) {
                        plan.upstream_cookie_names.push(trimmed.clone());
                    }
                    plan.upstream_cookie_first_seen
                        .entry(trimmed.to_ascii_lowercase())
                        .or_insert(idx);
                    if is_csrf_cookie(&trimmed) {
                        csrf_cookies_seen.push((trimmed, idx));
                    }
                }
            }
        }
    }

    let mut upstream: Vec<(String, String, usize)> = Vec::new(); // (source, value, 上游条目 idx)
    for (idx, entry) in entries.iter().enumerate() {
        // 1) 本条作为下游：候选值反序搜上游（就近先得）；
        // 二元组 `(value, allow_uuid)`：URL Path 段的 UUID 资源 ID 允许走 T2，Header/Query/Body 维持让位 T1。
        let mut candidates: Vec<(String, bool)> = Vec::new();
        for (name, value) in entry.request.headers.iter() {
            // Cookie 链删头靠罐：Cookie 头不参与溯源（由上游 Cookie 罐自动接续）
            if name.as_str().eq_ignore_ascii_case("cookie") {
                continue;
            }
            let val_str = String::from_utf8_lossy(value.as_bytes()).into_owned();
            // G15/Q16-A：显式 XSRF-TOKEN → X-CSRF-Token 联动（即便令牌较短或已过期，仍就近绑定上游 CSRF Cookie）
            if is_csrf_header(name.as_str()) {
                let core = strip_scheme(&val_str).to_string();
                if !core.is_empty()
                    && !plan.links.iter().any(|l| l.value == core)
                    && let Some((cookie_name, up_idx)) =
                        csrf_cookies_seen.iter().rev().find(|(_, u)| *u < idx)
                {
                    let source = format!("cookie.{cookie_name}");
                    tracing::debug!(
                        entry_idx = idx,
                        upstream_idx = *up_idx,
                        header = name.as_str(),
                        capture_source = %source,
                        "linked CSRF header to upstream cookie"
                    );
                    plan.links.push(TracedLink {
                        value: core,
                        upstream_idx: *up_idx,
                        capture_name: capture_name_from_source(&source),
                        capture_source: source,
                        csrf_header_only: true,
                    });
                    continue;
                }
            }
            candidates.push((val_str, false));
        }
        // F1：URL Path 段进候选（整段按 `/` 切分，严格剥离 origin/?query/#fragment，允许 UUID 资源 ID 命中 T2）
        let before_hash = entry
            .request
            .url
            .split_once('#')
            .map(|(bh, _)| bh)
            .unwrap_or(entry.request.url.as_str());
        let before_query = before_hash
            .split_once('?')
            .map(|(bp, _)| bp)
            .unwrap_or(before_hash);
        let (_, url_path) = split_url_origin_and_path(before_query);
        for seg in url_path.split('/').filter(|s| !s.is_empty()) {
            candidates.push((seg.to_string(), true));
        }
        // URL query 值也进候选（评审 F1：token 在 query 的 API 形态）；
        // 敏感键值跳过——凭据模板化管线负责（管线序：敏感键凭据 > T2）
        // 剥离尾随 #fragment，防止最后一个参数值带入锚点导致比对失效
        if let Some((_, raw_query)) = entry.request.url.split_once('?') {
            let query = raw_query
                .split_once('#')
                .map(|(q, _)| q)
                .unwrap_or(raw_query);
            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=')
                    && !is_key_sensitive(k, policy)
                {
                    candidates.push((v.to_string(), false));
                }
            }
        }
        if let Some(body) = &entry.request.body
            && let Ok(json) = serde_json::from_str::<Value>(body)
        {
            let mut body_vals = Vec::new();
            collect_candidate_values(&json, &mut body_vals);
            candidates.extend(body_vals.into_iter().map(|v| (v, false)));
        }
        for (candidate, allow_uuid) in candidates {
            let core = strip_scheme(&candidate).to_string();
            if core.len() < MIN_ENTROPY || (!allow_uuid && uuid_re().is_match(&core)) {
                continue; // 熵不足跳过；非 Path 段的 UUID 让位给 T1 形状模板化
            }
            if plan.links.iter().any(|l| l.value == core) {
                continue; // 同值一处识别一次
            }
            if let Some((source, _, up_idx)) = upstream.iter().rev().find(|(_, v, _)| *v == core) {
                plan.links.push(TracedLink {
                    value: core,
                    upstream_idx: *up_idx,
                    capture_name: capture_name_from_source(source),
                    capture_source: source.clone(),
                    csrf_header_only: false,
                });
            }
        }
        // 2) 本条转为上游：产出值入池
        upstream_values(entry, idx, &mut upstream);
    }
    if !plan.links.is_empty() || !plan.upstream_cookie_names.is_empty() {
        tracing::debug!(
            entries = entries.len(),
            links = plan.links.len(),
            upstream_cookies = ?plan.upstream_cookie_names,
            "built trace plan"
        );
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::model::{RequestSnapshot, ResponseMeta};
    use reqwest::header::HeaderMap;

    /// 非 ASCII 响应头值进溯源证据（wedge P0 T2）：旧 to_str() 过滤使该值不被
    /// 模板化、原样硬编码进生成用例
    #[test]
    fn test_upstream_values_preserves_non_ascii_header() {
        let mut entry = entry("GET", "http://up/api", &[], None, 200, &[], Some("{}"));
        entry.response.headers.append(
            "x-note",
            reqwest::header::HeaderValue::from_bytes("机密值".as_bytes()).unwrap(),
        );
        let mut out = Vec::new();
        upstream_values(&entry, 0, &mut out);
        assert!(
            out.iter()
                .any(|(k, v, _)| k == "header.x-note" && v == "机密值"),
            "non-ASCII header evidence must be collected: {out:?}"
        );
    }

    fn entry(
        method: &str,
        url: &str,
        req_headers: &[(&str, &str)],
        body: Option<&str>,
        resp_status: u16,
        resp_headers: &[(&str, &str)],
        resp_body: Option<&str>,
    ) -> HistoryEntry {
        let mut rh = HeaderMap::new();
        for (k, v) in req_headers {
            rh.insert(
                k.parse::<reqwest::header::HeaderName>().expect("hn"),
                v.parse().expect("hv"),
            );
        }
        let mut sh = HeaderMap::new();
        for (k, v) in resp_headers {
            sh.insert(
                k.parse::<reqwest::header::HeaderName>().expect("hn"),
                v.parse().expect("hv"),
            );
        }
        HistoryEntry {
            id: "x".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 10,
            request: RequestSnapshot {
                method: method.to_string(),
                url: url.to_string(),
                headers: rh,
                body: body.map(|s| s.to_string()),
                timeout: None,
                redacted_var_hints: Vec::new(),
            },
            source: Some("t".to_string()),
            response: ResponseMeta {
                status: resp_status,
                headers: sh,
                body: resp_body.map(|s| s.to_string()),
            },
        }
    }

    fn plan_of(entries: &[HistoryEntry]) -> TracePlan {
        build_trace_plan(entries)
    }

    /// 决策表 1：单命中——body 产出 → Bearer 注入（scheme 剥离 + capture 语法 body.<path>）
    #[test]
    fn test_single_hit_body_to_bearer() {
        let entries = vec![
            entry(
                "POST",
                "http://a/login",
                &[],
                None,
                200,
                &[],
                Some(r#"{"token":"tok-12345678"}"#),
            ),
            entry(
                "GET",
                "http://a/profile",
                &[("Authorization", "Bearer tok-12345678")],
                None,
                200,
                &[],
                None,
            ),
        ];
        let plan = plan_of(&entries);
        assert_eq!(plan.links.len(), 1);
        let l = &plan.links[0];
        assert_eq!(l.value, "tok-12345678");
        assert_eq!(
            l.capture_source, "body.token",
            "现行 parser 语法 body.<path>"
        );
        assert_eq!(l.capture_name, "token");
    }

    /// 决策表 2：多命中就近消歧（反序先得）+ tie 行锁定
    #[test]
    fn test_multiple_hits_nearest_wins() {
        let entries = vec![
            entry(
                "POST",
                "http://a/old",
                &[],
                None,
                200,
                &[],
                Some(r#"{"token":"dup-12345678"}"#),
            ),
            entry(
                "POST",
                "http://a/new",
                &[],
                None,
                200,
                &[],
                Some(r#"{"token":"dup-12345678"}"#),
            ),
            entry(
                "GET",
                "http://a/p",
                &[("Authorization", "Bearer dup-12345678")],
                None,
                200,
                &[],
                None,
            ),
        ];
        let plan = plan_of(&entries);
        assert_eq!(plan.links.len(), 1);
        // 反序就近：命中 index 1（new）——tie 行锁定遍历方向（变异⑤守护）
        assert_eq!(plan.links[0].upstream_idx, 1, "nearest upstream must win");
        assert_eq!(plan.links[0].capture_source, "body.token");
    }

    /// 决策表 3：熵不足跳过（<8 字符平凡值不溯源）
    #[test]
    fn test_low_entropy_skipped() {
        let entries = vec![
            entry(
                "POST",
                "http://a/login",
                &[],
                None,
                200,
                &[],
                Some(r#"{"token":"ok"}"#),
            ),
            entry(
                "GET",
                "http://a/p",
                &[("Authorization", "Bearer ok")],
                None,
                200,
                &[],
                None,
            ),
        ];
        assert!(plan_of(&entries).links.is_empty());
    }

    /// 决策表 4：派生型不识别（Basic 前缀）+ UUID 让位 T1
    #[test]
    fn test_derived_and_uuid_not_traced() {
        let entries = vec![
            entry(
                "POST",
                "http://a/x",
                &[],
                None,
                200,
                &[],
                Some(r#"{"id":"8f9c2d55-1a2b-4c3d-9e4f-5a6b7c8d9e0f"}"#),
            ),
            entry(
                "GET",
                "http://a/y",
                &[
                    ("Authorization", "Basic dXNlcjpwYXNz"),
                    ("X-Id", "8f9c2d55-1a2b-4c3d-9e4f-5a6b7c8d9e0f"),
                ],
                None,
                200,
                &[],
                None,
            ),
        ];
        let plan = plan_of(&entries);
        // Basic 派生值无上游命中 → 无链；UUID 让位 T1 → 无链
        assert!(
            plan.links.is_empty(),
            "derived and uuid excluded: {:?}",
            plan.links
        );
    }

    /// 决策表 5：Cookie 链删头——上游 Set-Cookie 名进 plan，下游 Cookie 头不溯源
    #[test]
    fn test_cookie_chain_header_omission() {
        let entries = vec![
            entry(
                "POST",
                "http://a/login",
                &[],
                None,
                200,
                &[("Set-Cookie", "sid=abc123def456; Path=/")],
                None,
            ),
            entry(
                "GET",
                "http://a/p",
                &[("Cookie", "sid=abc123def456")],
                None,
                200,
                &[],
                None,
            ),
        ];
        let plan = plan_of(&entries);
        assert_eq!(plan.upstream_cookie_names, vec!["sid".to_string()]);
        // Cookie 头不产生溯源链（删头靠罐，非 {{}} 注入）
        assert!(plan.links.is_empty());
    }

    /// header 产出 → 下游 header 注入（header.<name> 语法）
    #[test]
    fn test_header_produced_value() {
        let entries = vec![
            entry(
                "POST",
                "http://a/x",
                &[],
                None,
                200,
                &[("X-Request-Id", "req-99112233")],
                None,
            ),
            entry(
                "GET",
                "http://a/y",
                &[("X-Req", "req-99112233")],
                None,
                200,
                &[],
                None,
            ),
        ];
        let plan = plan_of(&entries);
        assert_eq!(plan.links.len(), 1);
        assert_eq!(plan.links[0].capture_source, "header.x-request-id");
    }

    /// URL query 中的溯源值末尾带 #fragment 时不应被锚点污染；自定义脱敏键不进溯源候选
    #[test]
    fn test_trace_query_with_fragment_and_custom_policy() {
        use crate::security::redact::RedactionPolicy;

        let entries = vec![
            entry(
                "POST",
                "http://a/login",
                &[],
                None,
                200,
                &[],
                Some(r#"{"session_code":"sess-12345678"}"#),
            ),
            entry(
                "GET",
                "http://a/dashboard?x_custom_sec=sec888&sid=sess-12345678#view-tab",
                &[],
                None,
                200,
                &[],
                None,
            ),
        ];

        // 未配置策略时：sid 正常命中上游 session_code（不会因为 #view-tab 污染而失效）
        let plan = build_trace_plan(&entries);
        assert_eq!(plan.links.len(), 1);
        assert_eq!(plan.links[0].value, "sess-12345678");
        assert_eq!(plan.links[0].capture_name, "session_code");

        // 配置自定义策略忽略 x_custom_sec：不会被误提取
        let policy = RedactionPolicy::new(["x_custom_sec"], Vec::<&str>::new());
        let plan_with_policy = build_trace_plan_with_policy(&entries, Some(&policy));
        assert_eq!(plan_with_policy.links.len(), 1);
        assert_eq!(plan_with_policy.links[0].value, "sess-12345678");
    }

    /// G15/Q16-A：上游 Set-Cookie 剥离下游旧 Cookie + XSRF-TOKEN → X-CSRF-Token 联动
    #[test]
    fn test_xsrf_cookie_links_to_x_csrf_token_and_strips_upstream_cookies() {
        let mut login = entry("POST", "http://a/login", &[], None, 200, &[], None);
        login.response.headers.append(
            "set-cookie",
            "sid=sess-1111; HttpOnly; Path=/".parse().unwrap(),
        );
        login.response.headers.append(
            "set-cookie",
            "XSRF-TOKEN=csrf-day1-8888; Path=/".parse().unwrap(),
        );

        let order = entry(
            "POST",
            "http://a/orders",
            &[
                ("Cookie", "sid=sess-1111; XSRF-TOKEN=csrf-day1-8888"),
                ("X-CSRF-Token", "csrf-day1-8888"),
            ],
            None,
            201,
            &[],
            None,
        );

        let plan = build_trace_plan(&[login, order]);
        assert_eq!(plan.links.len(), 1);
        assert_eq!(plan.links[0].upstream_idx, 0);
        assert_eq!(plan.links[0].capture_name, "xsrf_token");
        assert_eq!(plan.links[0].capture_source, "cookie.XSRF-TOKEN");

        assert_eq!(
            plan.strip_upstream_cookies(1, "sid=sess-1111; XSRF-TOKEN=csrf-day1-8888"),
            None,
            "全部被上游 Set-Cookie 接管时整条 Cookie 头应省略"
        );
        assert_eq!(
            plan.strip_upstream_cookies(1, "sid=stale-old; theme=dark"),
            Some("theme=dark".to_string()),
            "仅剥离上游接管的旧 Cookie，保留非上游 Cookie"
        );
        assert_eq!(
            plan.strip_upstream_cookies(0, "sid=preexisting"),
            Some("sid=preexisting".to_string()),
            "上游 Set-Cookie 之前的请求不应被下游反向剥离"
        );
    }

    /// F1：URL Path 段整段溯源（常规订单号与 UUID 资源 ID 均命中 T2）+ 短段 `/v1/items` 防误伤
    #[test]
    fn test_url_path_segment_tracing_and_short_segment_guard() {
        let uuid_id = "8f9c2d55-1a2b-4c3d-9e4f-5a6b7c8d9e0f";
        let entries = vec![
            entry(
                "POST",
                "http://api.local/orders2",
                &[],
                None,
                201,
                &[],
                Some(
                    r#"{"id":"ORD-1001","version":"v1","uuid":"8f9c2d55-1a2b-4c3d-9e4f-5a6b7c8d9e0f"}"#,
                ),
            ),
            entry(
                "POST",
                "http://api.local/v1/orders2/ORD-1001/ship",
                &[],
                None,
                500,
                &[],
                None,
            ),
            entry(
                "GET",
                &format!("http://api.local/v1/orders2/{uuid_id}/detail"),
                &[],
                None,
                200,
                &[],
                None,
            ),
        ];

        let plan = build_trace_plan(&entries);
        assert!(
            plan.links
                .iter()
                .any(|l| l.value == "ORD-1001" && l.capture_source == "body.id"),
            "ORD-1001 path segment must be traced: {:?}",
            plan.links
        );
        assert!(
            plan.links
                .iter()
                .any(|l| l.value == uuid_id && l.capture_source == "body.uuid"),
            "UUID path segment must be traced: {:?}",
            plan.links
        );
        assert!(
            !plan.links.iter().any(|l| l.value == "v1"),
            "short path segment v1 must not be traced: {:?}",
            plan.links
        );
    }

    /// F4：静态低熵响应头（如 Content-Type）不参与 T2 溯源；Set-Cookie 的 cookie.<name> 仍保留
    #[test]
    fn test_static_response_headers_skipped_in_trace() {
        let entries = vec![
            entry(
                "POST",
                "http://api.local/login",
                &[("Content-Type", "application/json")],
                None,
                200,
                &[
                    ("Content-Type", "application/json"),
                    ("Cache-Control", "no-store, max-age=0"),
                    ("Set-Cookie", "XSRF-TOKEN=csrf-99998888; Path=/"),
                ],
                Some(r#"{"ok":true}"#),
            ),
            entry(
                "POST",
                "http://api.local/orders",
                &[
                    ("Content-Type", "application/json"),
                    ("Cache-Control", "no-store, max-age=0"),
                    ("X-CSRF-Token", "csrf-99998888"),
                ],
                None,
                201,
                &[],
                None,
            ),
        ];

        let plan = build_trace_plan(&entries);
        assert!(
            !plan
                .links
                .iter()
                .any(|l| l.capture_source.contains("content-type")
                    || l.capture_source.contains("cache-control")),
            "static low-entropy headers must not produce @capture: {:?}",
            plan.links
        );
        assert!(
            plan.links
                .iter()
                .any(|l| l.capture_source == "cookie.XSRF-TOKEN"),
            "Set-Cookie CSRF link must still work: {:?}",
            plan.links
        );
    }
}
