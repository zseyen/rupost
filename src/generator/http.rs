use super::repro_secrets::{
    ReproSecretAllocator, SecretTemplateMode, sanitize_key_slug,
    sanitize_residual_cookie_for_comment,
};
use crate::Result;
use crate::history::model::HistoryEntry;
use crate::security::redact::{RedactionPolicy, is_pii_key, is_sensitive_key, mask_body_secrets};
use colored::Colorize;
use std::collections::{BTreeSet, HashMap};

fn is_key_sensitive(key: &str, policy: Option<&RedactionPolicy>) -> bool {
    if let Some(p) = policy {
        p.is_sensitive(key)
    } else {
        is_sensitive_key(key)
    }
}

fn mask_body_with_policy(body: &str, policy: Option<&RedactionPolicy>) -> String {
    match policy {
        Some(p) => p.mask_body_secrets(body),
        None => mask_body_secrets(body),
    }
}

fn mask_free_text_with_policy(text: &str, policy: Option<&RedactionPolicy>) -> String {
    match policy {
        Some(p) => p.mask_free_text_and_secrets(text),
        None => RedactionPolicy::builtin().mask_free_text_and_secrets(text),
    }
}

/// 单条请求格式化上下文（KISS §16.2：收敛 7–10 参数为单一语义结构体）
struct EntryFormatCtx<'a> {
    entry_idx: usize,
    templatize_host: bool,
    variables: &'a mut BTreeSet<String>,
    used_names: &'a mut HashMap<String, usize>,
    traced: Option<&'a super::trace::TracePlan>,
    policy: Option<&'a RedactionPolicy>,
    keep_credentials: bool,
    repro_alloc: Option<&'a mut ReproSecretAllocator>,
    original_assertions: Option<&'a [String]>,
}

use super::header_hints::{
    align_capture_names_with_hints, first_placeholder_name, safe_header_hint,
};

pub struct HttpGenerator;

impl HttpGenerator {
    /// Convert a list of history entries to .http file content
    pub fn generate(entries: &[HistoryEntry]) -> Result<String> {
        Ok(Self::generate_with_variables(entries, false)?.0)
    }

    /// Convert history entries to .http content, plus the sorted names of all
    /// variables referenced by templated credentials.
    ///
    /// 自动从配置中加载脱敏策略 [export.redaction]，未配置时回退到内置默认策略。
    pub fn generate_with_variables(
        entries: &[HistoryEntry],
        templatize_host: bool,
    ) -> Result<(String, Vec<String>)> {
        Self::generate_with_variables_ex(entries, templatize_host, false)
    }

    /// E-3（免重填）：`keep_credentials = true` 保留明文凭据（T2 溯源不命中时免手工回填）
    pub fn generate_with_variables_ex(
        entries: &[HistoryEntry],
        templatize_host: bool,
        keep_credentials: bool,
    ) -> Result<(String, Vec<String>)> {
        let policy = crate::variable::ConfigLoader::find_and_load_redaction_policy();
        Self::generate_with_policy(entries, templatize_host, Some(&policy), keep_credentials)
    }

    /// 接受显式脱敏策略的生成入口。
    /// E-3（免重填）：`keep_credentials = true` 时保留明文凭据（T2 溯源不命中场景
    /// 免手工回填 token）——生成文件自带 0600 建议警告，调用方须妥善保管。
    pub fn generate_with_policy(
        entries: &[HistoryEntry],
        templatize_host: bool,
        policy: Option<&RedactionPolicy>,
        keep_credentials: bool,
    ) -> Result<(String, Vec<String>)> {
        Self::generate_internal(
            entries,
            templatize_host,
            policy,
            keep_credentials,
            SecretTemplateMode::Standard,
            None,
        )
    }

    /// N2b（方案 Y）：复现包 `repro.http` 专用生成入口。
    /// Header / URL Query / Fragment / JSON Body / Form Body 中未命中 T2 `@capture` 的凭据敏感字段
    /// 统一模板化为 `{{repro_<slug>}}`（跨请求同值复用、同键异值递增），并屏蔽明文凭据 stderr 误告警。
    pub fn generate_for_repro(
        entries: &[HistoryEntry],
        policy: Option<&RedactionPolicy>,
    ) -> Result<(String, Vec<String>)> {
        Self::generate_for_repro_with_assertions(entries, None, policy)
    }

    /// 复现包生成：优先写入原始断言（已脱敏），使未修复用例重跑仍失败。
    pub fn generate_for_repro_with_assertions(
        entries: &[HistoryEntry],
        assertions: Option<&[Vec<String>]>,
        policy: Option<&RedactionPolicy>,
    ) -> Result<(String, Vec<String>)> {
        Self::generate_internal(
            entries,
            true,
            policy,
            false,
            SecretTemplateMode::ReproScoped,
            assertions,
        )
    }

    fn generate_internal(
        entries: &[HistoryEntry],
        templatize_host: bool,
        policy: Option<&RedactionPolicy>,
        keep_credentials: bool,
        mode: SecretTemplateMode,
        original_assertions: Option<&[Vec<String>]>,
    ) -> Result<(String, Vec<String>)> {
        let mut output = String::new();
        let mut variables = BTreeSet::new();
        let mut used_names: HashMap<String, usize> = HashMap::new();

        // T2：链式值溯源（时间序即拓扑序；上游产出 → 下游 {{capture}} 重建数据流）
        let mut trace_plan = super::trace::build_trace_plan_with_policy(entries, policy);
        align_capture_names_with_hints(&mut trace_plan, entries);
        let has_trace =
            !trace_plan.links.is_empty() || !trace_plan.upstream_cookie_names.is_empty();
        let mut repro_alloc = (mode == SecretTemplateMode::ReproScoped).then(|| {
            ReproSecretAllocator::new(trace_plan.links.iter().map(|l| l.capture_name.as_str()))
        });

        for (i, entry) in entries.iter().enumerate() {
            if i > 0 {
                output.push_str("\n\n");
            }
            let captures: Vec<&super::trace::TracedLink> = trace_plan
                .links
                .iter()
                .filter(|l| l.upstream_idx == i)
                .collect();
            let mut ctx = EntryFormatCtx {
                entry_idx: i,
                templatize_host,
                variables: &mut variables,
                used_names: &mut used_names,
                traced: if has_trace { Some(&trace_plan) } else { None },
                policy,
                keep_credentials,
                repro_alloc: repro_alloc.as_mut(),
                original_assertions: original_assertions
                    .and_then(|all| all.get(i).map(Vec::as_slice)),
            };
            output.push_str(&Self::format_entry(
                entry,
                (!captures.is_empty()).then_some(captures.as_slice()),
                &mut ctx,
            ));
        }

        if !entries.is_empty() {
            output.push('\n');
        }

        let names: Vec<String> = variables.into_iter().collect();
        if !names.is_empty() {
            output = format!(
                "# Credentials are templated as variables - provide values via --var, .env or rupost.toml\n# Variables: {}\n\n",
                names.join(", ")
            ) + &output;
        }

        Ok((output, names))
    }

    fn format_entry(
        entry: &HistoryEntry,
        captures: Option<&[&super::trace::TracedLink]>,
        ctx: &mut EntryFormatCtx<'_>,
    ) -> String {
        let mut block = String::new();

        // 1. Semantic title / name（method + path，同文件冲突时追加序号）
        let (title, name) = Self::semantic_title_and_name(entry, ctx.used_names);
        block.push_str(&format!("### {title}\n"));
        block.push_str(&format!("# @name {name}\n"));

        // 1.2 T2：本条上游产出的 capture 指令（body.<path>/header.<name>/cookie.<name>，同源去重）
        if let Some(links) = captures {
            let mut emitted_captures = BTreeSet::new();
            for l in links {
                if emitted_captures.insert((&l.capture_name, &l.capture_source)) {
                    block.push_str(&format!(
                        "# @capture {} from {}\n",
                        l.capture_name, l.capture_source
                    ));
                }
            }
        }

        // 1.5 Timeout（快照记录了 @timeout 时还原该指令）
        if let Some(t) = entry.request.timeout {
            block.push_str(&format!("# @timeout {}ms\n", t.as_millis()));
        }

        // 2. Request Line（可选 origin → {{base_url}}；query 敏感键凭据/T2 溯源/T1 形状）
        let rendered_url = if ctx.templatize_host {
            let host_templated = Self::templatize_host_in_url(&entry.request.url, ctx.variables);
            Self::variabilize_url_at(&host_templated, ctx)
        } else {
            Self::variabilize_url_at(&entry.request.url, ctx)
        };
        block.push_str(&format!("{} {}\n", entry.request.method, rendered_url));

        // 3. Headers
        for (key, value) in &entry.request.headers {
            let key_str = key.as_str();
            // Skip common auto-headers that shouldn't be hardcoded in tests
            if Self::should_skip_header(key_str) {
                continue;
            }
            // lossy 读回：非 ASCII（obs-text）值无损渲染——旧 to_str() 使其被静默跳过不渲染
            let mut val_str = String::from_utf8_lossy(value.as_bytes()).into_owned();
            // T2/G15/F2 方案 B：剥离上游 Set-Cookie 已接管的旧 Cookie（改走 Cookie Jar）；
            // 若整条 Cookie 头清空则省略；若剥离后仍有非上游 Cookie 残留，对敏感键值掩码后注释化，
            // 防止显式 Cookie 头覆盖 Cookie Jar 导致会话丢失（403）。
            if key_str.eq_ignore_ascii_case("cookie")
                && let Some(plan) = ctx.traced
            {
                match plan.strip_upstream_cookies(ctx.entry_idx, &val_str) {
                    None => {
                        tracing::debug!(
                            entry_idx = ctx.entry_idx,
                            "omitted Cookie header managed by upstream Set-Cookie"
                        );
                        continue;
                    }
                    Some(stripped) => {
                        if stripped != val_str {
                            tracing::debug!(
                                entry_idx = ctx.entry_idx,
                                "commented out residual non-upstream cookies to preserve Cookie Jar"
                            );
                            let safe_residual =
                                sanitize_residual_cookie_for_comment(&stripped, ctx.policy);
                            block.push_str(&format!(
                                "# Cookie: {safe_residual}  # Note: commented out so upstream Cookie Jar session is not overridden\n"
                            ));
                            continue;
                        }
                        val_str = stripped;
                    }
                }
            }
            if let Some(template) =
                safe_header_hint(entry, key_str, &val_str, ctx.traced, ctx.entry_idx)
            {
                if let Some(name) = first_placeholder_name(template) {
                    ctx.variables.insert(name);
                }
                block.push_str(&format!("{key_str}: {template}\n"));
                continue;
            }
            // T2 最高优先（PRD 管线序）：溯源命中值豁免凭据模板化——
            // `Bearer <token>` 还原为 `Bearer {{token}}`（保留 scheme 前缀）
            let traced_hit = ctx.traced.and_then(|plan| {
                let (prefix, core) = match val_str.as_str().split_once(' ') {
                    Some((p, r)) => (Some(p), r.trim()),
                    None => (None, val_str.as_str()),
                };
                plan.links
                    .iter()
                    .find(|l| {
                        l.value == core
                            && ctx.entry_idx > l.upstream_idx
                            && (!l.csrf_header_only || super::trace::is_csrf_header(key_str))
                    })
                    .map(|l| match prefix {
                        Some(p) => format!("{p} {{{{{}}}}}", l.capture_name),
                        None => format!("{{{{{}}}}}", l.capture_name),
                    })
            });
            if let Some(rendered) = traced_hit {
                block.push_str(&format!("{key_str}: {rendered}\n"));
                continue;
            }
            // 凭据模板化：生成的测试文件严禁落盘明文凭证。
            // 豁免粒度锐边（批四）：@no-redact/toml ignore_keys 为子串包含语义——
            // ignore=["token"] 豁免全部含 token 的键，粒度自负（security/redact.rs 字段 doc）
            // （E-3：--keep-credentials 显式豁免——保留字面值免手工回填）
            if is_key_sensitive(key_str, ctx.policy) && !ctx.keep_credentials {
                let auth_scheme = Self::split_auth_scheme(&val_str);
                let core = auth_scheme
                    .and_then(|_| val_str.split_once(' ').map(|(_, rest)| rest.trim()))
                    .unwrap_or(val_str.as_str());
                let var_opt = if let Some(alloc) = ctx.repro_alloc.as_deref_mut() {
                    alloc.allocate(key_str, core, ctx.variables)
                } else {
                    let var = Self::var_name_from_key(key_str);
                    ctx.variables.insert(var.clone());
                    Some(var)
                };
                if let Some(var) = var_opt {
                    match auth_scheme {
                        Some(scheme) => {
                            block.push_str(&format!("{key_str}: {scheme} {{{{{var}}}}}\n"));
                        }
                        None => block.push_str(&format!("{key_str}: {{{{{var}}}}}\n")),
                    }
                } else {
                    block.push_str(&format!("{key_str}: {val_str}\n"));
                }
            } else {
                // T1：非敏感 Header 值命中动态形状 → 反向模板化（凭据模板化优先已由分支保证）
                let rendered =
                    super::dynamic::template_value(&val_str).unwrap_or_else(|| val_str.clone());
                block.push_str(&format!("{}: {}\n", key_str, rendered));
            }
        }

        // 4. Body
        if let Some(body) = entry.request.body.as_ref().filter(|b| !b.trim().is_empty()) {
            // Standard 模式下 Body 不做键级模板化：含敏感键时落盘前明确警告；
            // ReproScoped 模式已结构化模板化（并由非结构化兜底脱敏），不再误报明文警告。
            if ctx.repro_alloc.is_none() {
                let body_sensitive = ["password", "passwd", "secret", "api_key", "apikey", "token"]
                    .iter()
                    .any(|k| body.to_ascii_lowercase().contains(k));
                if body_sensitive {
                    eprintln!(
                        "{} 请求体疑似包含明文凭据（Header/URL query 已模板化，Body 未模板化）——落盘前请手工替换为 {{{{变量}}}}",
                        "⚠".yellow()
                    );
                }
            }
            block.push('\n');
            let is_form_urlencoded = entry.request.headers.get("content-type").is_some_and(|v| {
                String::from_utf8_lossy(v.as_bytes())
                    .to_ascii_lowercase()
                    .contains("x-www-form-urlencoded")
            });
            // Try to pretty print JSON
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
                // T2 溯源命中 > ReproScoped 敏感模板化/PII 掩码 > T1 动态形状 > ReproScoped 自由文本兜底
                let templatized = Self::templatize_dynamic_leaves(&json, None, false, ctx);
                if let Ok(pretty) = serde_json::to_string_pretty(&templatized) {
                    block.push_str(&pretty);
                } else if ctx.repro_alloc.is_some() {
                    block.push_str(&mask_body_with_policy(body, ctx.policy));
                } else {
                    block.push_str(body);
                }
            } else if is_form_urlencoded && ctx.repro_alloc.is_some() {
                // N2b 方案 Y：Form 表单体直接复用 query 模板化管线（支持 OAuth2/表单登录）
                let (rebuilt_form, _) = Self::variabilize_query_pairs(body, ctx);
                block.push_str(&rebuilt_form);
            } else if ctx.repro_alloc.is_some() {
                // P0 纵深兜底：非 JSON/非 Form 请求体（纯文本/XML/损坏体）仍走全量策略脱敏，确保 0 明文
                block.push_str(&mask_body_with_policy(body, ctx.policy));
            } else {
                block.push_str(body);
            }
            block.push('\n');
        }

        // 5. Assertions：复现包优先保留原始断言；否则回退到录制状态码。
        if let Some(asserts) = ctx.original_assertions.filter(|items| !items.is_empty()) {
            block.push('\n');
            for assertion in asserts {
                let masked = match ctx.policy {
                    Some(policy) => policy.mask_assertion_expression(assertion),
                    None => RedactionPolicy::builtin().mask_assertion_expression(assertion),
                };
                block.push_str(&format!("# @assert {masked}\n"));
            }
        } else {
            block.push_str(&format!(
                "\n# @assert status == {}\n",
                entry.response.status
            ));
        }

        block
    }

    fn should_skip_header(name: &str) -> bool {
        let name_lower = name.to_lowercase();
        matches!(
            name_lower.as_str(),
            "content-length" | "host" | "connection" | "accept-encoding" | "user-agent"
        )
    }

    /// 语义化命名：`GET /users` + `get_users`；同文件冲突时追加序号（`get_users_2`）。
    /// slug 仅取 URL path（排除 query，避免敏感参数混入名称），非字母数字转下划线。
    fn semantic_title_and_name(
        entry: &HistoryEntry,
        used: &mut HashMap<String, usize>,
    ) -> (String, String) {
        let method = entry.request.method.to_ascii_uppercase();
        let path = url::Url::parse(&entry.request.url)
            .map(|u| u.path().to_string())
            .unwrap_or_default();

        let title = if path.is_empty() || path == "/" {
            method.clone()
        } else {
            format!("{method} {path}")
        };

        let slug: String = path
            .trim_start_matches('/')
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let mut slug = slug.trim_matches('_').to_string();
        if slug.is_empty() {
            slug = method.to_lowercase();
        } else {
            slug = format!("{}_{}", method.to_lowercase(), slug);
        }
        slug.truncate(48);
        while slug.ends_with('_') {
            slug.pop();
        }

        let count = used.entry(slug.clone()).or_insert(0);
        *count += 1;
        let name = if *count == 1 {
            slug
        } else {
            format!("{slug}_{count}")
        };
        (title, name)
    }

    /// Header/Query 键名转变量名：小写、非字母数字转下划线、压缩连续下划线并去除首尾下划线（若为空则回退至 "secret"）
    fn var_name_from_key(key: &str) -> String {
        sanitize_key_slug(key)
    }

    /// 已识别认证 scheme（Bearer/Basic/Digest/Token）时返回它，变量仅承载凭证本体
    fn split_auth_scheme(value: &str) -> Option<&str> {
        let (scheme, rest) = value.split_once(' ')?;
        let known = matches!(
            scheme.to_ascii_uppercase().as_str(),
            "BEARER" | "BASIC" | "DIGEST" | "TOKEN"
        );
        (known && !rest.trim().is_empty()).then_some(scheme)
    }

    /// 将 origin（scheme://host[:port]）改写为 `{{base_url}}`；变量名沿用
    /// `rupost.toml` 模板约定。复用全库单一事实来源 `UrlTemplatizer::templatize_origin`。
    fn templatize_host_in_url(raw: &str, variables: &mut BTreeSet<String>) -> String {
        let templatized = crate::http::url::UrlTemplatizer::templatize_origin(raw, "{{base_url}}");
        if templatized != raw && templatized.contains("{{base_url}}") {
            variables.insert("base_url".to_string());
        }
        templatized
    }

    /// T1/T2/N2b：递归模板化 JSON 叶子。
    /// 优先级：T2 `@capture` 溯源命中 > `ReproScoped` 凭据敏感键（含嵌套 Object/Array 递归，
    /// 映射为 `{{repro_<slug>}}`）与 PII 掩码（`***`）> T1 动态形状 > `ReproScoped` 自由文本兜底。
    fn templatize_dynamic_leaves(
        value: &serde_json::Value,
        key: Option<&str>,
        inherit_sensitive: bool,
        ctx: &mut EntryFormatCtx<'_>,
    ) -> serde_json::Value {
        use serde_json::Value;
        if let Value::String(s) = value
            && let Some(plan) = ctx.traced
            && let Some(l) = plan
                .links
                .iter()
                .find(|l| !l.csrf_header_only && ctx.entry_idx > l.upstream_idx && l.value == *s)
        {
            return Value::String(format!("{{{{{}}}}}", l.capture_name));
        }

        let effective_sensitive =
            inherit_sensitive || key.is_some_and(|k| is_key_sensitive(k, ctx.policy));
        if effective_sensitive {
            if ctx.repro_alloc.is_none() {
                return value.clone();
            }
            return match value {
                Value::String(s) => {
                    let key_name = key.unwrap_or("secret");
                    if let Some(alloc) = ctx.repro_alloc.as_deref_mut()
                        && let Some(var) = alloc.allocate(key_name, s, ctx.variables)
                    {
                        Value::String(format!("{{{{{var}}}}}"))
                    } else {
                        value.clone()
                    }
                }
                Value::Object(map) => Value::Object(
                    map.iter()
                        .map(|(k, v)| {
                            (
                                k.clone(),
                                Self::templatize_dynamic_leaves(v, Some(k), true, ctx),
                            )
                        })
                        .collect(),
                ),
                Value::Array(items) => Value::Array(
                    items
                        .iter()
                        .map(|v| Self::templatize_dynamic_leaves(v, key, true, ctx))
                        .collect(),
                ),
                other => other.clone(),
            };
        }

        if ctx.repro_alloc.is_some()
            && let Some(k) = key
            && is_pii_key(k)
            && matches!(value, Value::String(_) | Value::Number(_))
        {
            return Value::String("***".to_string());
        }

        match value {
            Value::String(s) => {
                // T1：非敏感叶子命中动态形状 → 反向模板化；ReproScoped 未命中时再过自由文本/密钥兜底掩码
                if let Some(t) = super::dynamic::template_value(s) {
                    Value::String(t)
                } else if ctx.repro_alloc.is_some() {
                    Value::String(mask_free_text_with_policy(s, ctx.policy))
                } else {
                    value.clone()
                }
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            Self::templatize_dynamic_leaves(v, Some(k), false, ctx),
                        )
                    })
                    .collect(),
            ),
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|v| Self::templatize_dynamic_leaves(v, key, false, ctx))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// 结构化切分 URL 并模板化 Query 参数与 SPA Fragment 参数中的敏感键。
    ///
    /// 核心保障：
    /// 1. 标准 URL：`https://api.com/items?page=1&token=sec#my-anchor`
    ///    - `token` 正确模板化为 `{{token}}`；
    ///    - 锚点 `#my-anchor` 100% 原样保留，绝不丢失。
    /// 2. SPA 路由：`https://app.com/#/login?token=sec`
    ///    - 识别 fragment 中的 query 部分并实施模板化。
    /// 3. 复合形态：标准 Query 与 Fragment Query 并存时，两部分同时脱敏，杜绝安全绕过。
    /// 4. 支持前置 `{{base_url}}` 模板变量占位符，不发生解析降级。
    #[cfg(test)]
    fn variabilize_url(
        raw: &str,
        variables: &mut BTreeSet<String>,
        traced: Option<&super::trace::TracePlan>,
        policy: Option<&RedactionPolicy>,
        keep_credentials: bool,
    ) -> String {
        let mut used_names = HashMap::new();
        let mut ctx = EntryFormatCtx {
            entry_idx: 0,
            templatize_host: false,
            variables,
            used_names: &mut used_names,
            traced,
            policy,
            keep_credentials,
            repro_alloc: None,
            original_assertions: None,
        };
        Self::variabilize_url_at(raw, &mut ctx)
    }

    fn variabilize_url_at(raw: &str, ctx: &mut EntryFormatCtx<'_>) -> String {
        let (before_hash, after_hash) = match raw.split_once('#') {
            Some((bh, ah)) => (bh, Some(ah)),
            None => (raw, None),
        };

        let mut changed = false;

        // 1. 处理主体 URL（# 前部分）：Path 段 T2 溯源 + 标准 Query 参数
        let (base_path, query_opt) = match before_hash.split_once('?') {
            Some((bp, qs)) => (bp, Some(qs)),
            None => (before_hash, None),
        };
        let (rebuilt_base, path_changed) =
            Self::variabilize_path_segments(base_path, ctx.entry_idx, ctx.traced);
        if path_changed {
            changed = true;
        }
        let rebuilt_before = if let Some(query_str) = query_opt {
            let (rebuilt_query, query_changed) = Self::variabilize_query_pairs(query_str, ctx);
            if query_changed {
                changed = true;
                format!("{rebuilt_base}?{rebuilt_query}")
            } else {
                format!("{rebuilt_base}?{query_str}")
            }
        } else {
            rebuilt_base
        };

        // 2. 处理 Fragment（# 后部分），若包含问号则作为 SPA Query 进行脱敏
        let rebuilt_after = after_hash.map(|ah| {
            if let Some((spa_path, spa_query)) = ah.split_once('?') {
                let (rebuilt_spa_query, spa_changed) =
                    Self::variabilize_query_pairs(spa_query, ctx);
                if spa_changed {
                    changed = true;
                    format!("{spa_path}?{rebuilt_spa_query}")
                } else {
                    ah.to_string()
                }
            } else if ah.contains('=') {
                // OAuth implicit 形态：#access_token=SECRET（无 '?'）——与 redact 侧
                // 双形态对齐（审查 P1-4），否则同一凭据 export 掩码、generate 明文
                let (rebuilt, frag_changed) = Self::variabilize_query_pairs(ah, ctx);
                if frag_changed {
                    changed = true;
                    rebuilt
                } else {
                    ah.to_string()
                }
            } else {
                ah.to_string()
            }
        });

        if !changed {
            return raw.to_string();
        }

        match rebuilt_after {
            Some(ah) => format!("{rebuilt_before}#{ah}"),
            None => rebuilt_before,
        }
    }

    /// F1：对 URL Path 段执行整段精确 T2 溯源替换（兼容 `{{base_url}}/...` 与 `https://host:port/...`）。
    fn variabilize_path_segments(
        base_path: &str,
        entry_idx: usize,
        traced: Option<&super::trace::TracePlan>,
    ) -> (String, bool) {
        let Some(plan) = traced else {
            return (base_path.to_string(), false);
        };
        let (origin, path) = super::trace::split_url_origin_and_path(base_path);
        if path.is_empty() {
            return (base_path.to_string(), false);
        }
        let mut path_changed = false;
        let rebuilt_path: String = path
            .split('/')
            .map(|seg| {
                if !seg.is_empty()
                    && let Some(l) = plan.links.iter().find(|l| {
                        !l.csrf_header_only && entry_idx > l.upstream_idx && l.value == seg
                    })
                {
                    path_changed = true;
                    format!("{{{{{}}}}}", l.capture_name)
                } else {
                    seg.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        if path_changed {
            (format!("{origin}{rebuilt_path}"), true)
        } else {
            (base_path.to_string(), false)
        }
    }

    /// 对形如 `k1=v1&k2=v2` 的 query / form 字符串进行结构化反向模板化
    /// 返回 `(模板化后的串, 是否发生变化)`
    fn variabilize_query_pairs(query: &str, ctx: &mut EntryFormatCtx<'_>) -> (String, bool) {
        let mut templated = false;
        let rebuilt: Vec<String> = query
            .split('&')
            .map(|pair| match pair.split_once('=') {
                Some((k, v)) => {
                    // T2 最高优先：溯源命中值 → {{capture}}（即便位于敏感键之下）
                    if let Some(plan) = ctx.traced
                        && let Some(l) = plan.links.iter().find(|l| {
                            !l.csrf_header_only && ctx.entry_idx > l.upstream_idx && l.value == *v
                        })
                    {
                        templated = true;
                        return format!("{k}={{{{{}}}}}", l.capture_name);
                    }
                    // E-3/P1-3：keep_credentials 时敏感键豁免；ReproScoped 走分配器，Standard 走语义名
                    if is_key_sensitive(k, ctx.policy) && !ctx.keep_credentials {
                        if let Some(alloc) = ctx.repro_alloc.as_deref_mut() {
                            if let Some(var) = alloc.allocate(k, v, ctx.variables) {
                                templated = true;
                                return format!("{k}={{{{{var}}}}}");
                            }
                            return pair.to_string();
                        }
                        templated = true;
                        let var = Self::var_name_from_key(k);
                        ctx.variables.insert(var.clone());
                        return format!("{k}={{{{{var}}}}}");
                    }
                    // T1：非敏感值命中动态形状 → 反向模板化
                    match super::dynamic::template_value(v) {
                        Some(t) => {
                            templated = true;
                            format!("{k}={t}")
                        }
                        None => pair.to_string(),
                    }
                }
                None => pair.to_string(),
            })
            .collect();

        (rebuilt.join("&"), templated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::model::{RequestSnapshot, ResponseMeta};
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

    #[test]
    fn test_var_name_from_key_sanitization() {
        assert_eq!(HttpGenerator::var_name_from_key("X-Api-Key"), "x_api_key");
        assert_eq!(
            HttpGenerator::var_name_from_key("Authorization"),
            "authorization"
        );
        assert_eq!(
            HttpGenerator::var_name_from_key("---X--Api--Key---"),
            "x_api_key"
        );
        assert_eq!(
            HttpGenerator::var_name_from_key("api.token.secret"),
            "api_token_secret"
        );
        assert_eq!(HttpGenerator::var_name_from_key("---$$$---"), "secret");
        assert_eq!(HttpGenerator::var_name_from_key(""), "secret");
    }

    #[test]
    fn test_generator_with_custom_redaction_policy() {
        use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
        use crate::security::redact::RedactionPolicy;
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("x-custom-signature"),
            HeaderValue::from_static("sig-123456"),
        );
        headers.insert(
            HeaderName::from_static("x-normal-header"),
            HeaderValue::from_static("normal-val"),
        );

        let entry = HistoryEntry {
            id: "entry-1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 10,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "GET".to_string(),
                url: "https://api.com/users?x-tenant-token=tok999&limit=10".to_string(),
                headers,
                body: None,
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 200,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        // 自定义策略：把 x-custom-signature 和 x-tenant-token 加入 extra_keys
        let policy =
            RedactionPolicy::new(["x-custom-signature", "x-tenant-token"], Vec::<&str>::new());
        let (output, vars) =
            HttpGenerator::generate_with_policy(&[entry], false, Some(&policy), false).unwrap();

        // 验证 Header 与 Query 中的自定义凭据均被模板化
        assert!(output.contains("x-custom-signature: {{x_custom_signature}}"));
        assert!(output.contains("x-normal-header: normal-val"));
        assert!(output.contains("x-tenant-token={{x_tenant_token}}"));
        assert!(output.contains("limit=10"));
        assert!(vars.contains(&"x_custom_signature".to_string()));
        assert!(vars.contains(&"x_tenant_token".to_string()));
    }

    #[test]
    fn test_variabilize_url_with_fragment_preservation() {
        let mut vars = BTreeSet::new();

        // 场景 A：敏感键位于末尾，后接普通锚点 —— 锚点必须 100% 完整保留
        let url_a = "https://api.com/items?limit=10&access_token=secret999#section-details";
        let out_a = HttpGenerator::variabilize_url(url_a, &mut vars, None, None, false);
        assert_eq!(
            out_a,
            "https://api.com/items?limit=10&access_token={{access_token}}#section-details"
        );
        assert!(vars.contains("access_token"));

        // 场景 B：前置已被 templatize_host 改写为 {{base_url}}，同样无缝保留锚点
        let url_b = "{{base_url}}/items?token=secret888#quick-start";
        let out_b = HttpGenerator::variabilize_url(url_b, &mut vars, None, None, false);
        assert_eq!(out_b, "{{base_url}}/items?token={{token}}#quick-start");

        // 场景 C：SPA 路由形态（# 在 ? 之前）—— 参数正常模板化，SPA 路由路径原样保留
        let url_c = "https://app.com/#/dashboard?auth_token=secret777&mode=dark";
        let out_c = HttpGenerator::variabilize_url(url_c, &mut vars, None, None, false);
        assert_eq!(
            out_c,
            "https://app.com/#/dashboard?auth_token={{auth_token}}&mode=dark"
        );

        // 场景 D：纯锚点无敏感键，保持零修改原样返回
        let url_d = "https://docs.com/guide#keyboard-shortcuts";
        let out_d = HttpGenerator::variabilize_url(url_d, &mut vars, None, None, false);
        assert_eq!(out_d, url_d);

        // 场景 E（安全漏洞防护）：主体 Query 含敏感凭据，Fragment 亦包含带参锚点 —— 绝不发生凭据泄漏
        let url_e = "https://api.com/v1/auth?secret_key=SUPER_SECRET_TOKEN#heading?section=2";
        let out_e = HttpGenerator::variabilize_url(url_e, &mut vars, None, None, false);
        assert_eq!(
            out_e,
            "https://api.com/v1/auth?secret_key={{secret_key}}#heading?section=2"
        );
        assert!(vars.contains("secret_key"));
        assert!(!out_e.contains("SUPER_SECRET_TOKEN"));

        // 场景 F：主体与 Fragment 内部同时含有敏感凭据 —— 双侧同时脱敏
        let url_f = "https://api.com/login?token=sec1#spa/path?access_token=sec2";
        let out_f = HttpGenerator::variabilize_url(url_f, &mut vars, None, None, false);
        assert_eq!(
            out_f,
            "https://api.com/login?token={{token}}#spa/path?access_token={{access_token}}"
        );
        assert!(vars.contains("token"));
        assert!(vars.contains("access_token"));

        // 场景 G（审查 P1-4）：OAuth implicit 形态 —— fragment 无 '?' 但含
        // `key=value` 参数（#access_token=SECRET）。redact 侧已覆盖该形态
        // （security/redact.rs `frag.contains('=')` 臂），生成器必须对齐，
        // 否则同一凭据 export 侧掩码、generate 侧明文落盘。
        let url_g = "https://api.com/callback#access_token=sec-implicit-999&state=xyz";
        let out_g = HttpGenerator::variabilize_url(url_g, &mut vars, None, None, false);
        assert_eq!(
            out_g,
            "https://api.com/callback#access_token={{access_token}}&state=xyz"
        );
        assert!(vars.contains("access_token"));
        assert!(!out_g.contains("sec-implicit-999"));
        assert!(!out_f.contains("sec1"));
        assert!(!out_f.contains("sec2"));
    }

    #[test]
    fn test_generate_cookie_strip_and_xsrf_csrf_linkage() {
        use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut login_resp_headers = HeaderMap::new();
        login_resp_headers.append(
            reqwest::header::SET_COOKIE,
            HeaderValue::from_static("sid=sess-1111; HttpOnly; Path=/"),
        );
        login_resp_headers.append(
            reqwest::header::SET_COOKIE,
            HeaderValue::from_static("XSRF-TOKEN=csrf-day1-8888; Path=/"),
        );

        let login = HistoryEntry {
            id: "1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 12,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "https://api.example.com/login".to_string(),
                headers: HeaderMap::new(),
                body: None,
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 200,
                headers: login_resp_headers,
                body: None,
            },
        };

        let mut order_req_headers = HeaderMap::new();
        order_req_headers.insert(
            HeaderName::from_static("cookie"),
            HeaderValue::from_static("sid=sess-1111; XSRF-TOKEN=csrf-day1-8888"),
        );
        order_req_headers.insert(
            HeaderName::from_static("x-csrf-token"),
            HeaderValue::from_static("csrf-day1-8888"),
        );

        let order = HistoryEntry {
            id: "2".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 15,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "https://api.example.com/orders".to_string(),
                headers: order_req_headers,
                body: None,
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 201,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let (generated, _vars) =
            HttpGenerator::generate_with_policy(&[login, order], false, None, false).unwrap();

        assert!(
            generated.contains("# @capture xsrf_token from cookie.XSRF-TOKEN"),
            "上游应自动生成 XSRF-TOKEN cookie capture:\n{generated}"
        );
        assert!(
            generated.contains("x-csrf-token: {{xsrf_token}}"),
            "下游 X-CSRF-Token 应联动为 {{{{xsrf_token}}}}:\n{generated}"
        );
        assert!(
            !generated.to_ascii_lowercase().contains("cookie:"),
            "上游 Set-Cookie 接管后下游旧 Cookie 头应剥离:\n{generated}"
        );
        assert!(!generated.contains("sess-1111"));
        assert!(!generated.contains("csrf-day1-8888"));
    }

    /// 审查 P1-1 + P2-1 回归：部分剥离 Cookie 后残留项仍走敏感键模板化；短 CSRF 值不误伤普通字段
    #[test]
    fn test_partial_cookie_strip_still_redacts_and_short_csrf_scoped() {
        use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut login_resp_headers = HeaderMap::new();
        login_resp_headers.append(
            reqwest::header::SET_COOKIE,
            HeaderValue::from_static("sid=v1111; Path=/"),
        );
        login_resp_headers.append(
            reqwest::header::SET_COOKIE,
            HeaderValue::from_static("XSRF-TOKEN=dev1; Path=/"),
        );

        let login = HistoryEntry {
            id: "1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 10,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://example.invalid/login?env=dev1".to_string(),
                headers: HeaderMap::new(),
                body: None,
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 200,
                headers: login_resp_headers,
                body: None,
            },
        };

        let mut order_req_headers = HeaderMap::new();
        order_req_headers.insert(
            HeaderName::from_static("cookie"),
            HeaderValue::from_static("sid=v1111; pref=local999"),
        );
        order_req_headers.insert(
            HeaderName::from_static("x-csrf-token"),
            HeaderValue::from_static("dev1"),
        );
        order_req_headers.insert(
            HeaderName::from_static("x-env-tag"),
            HeaderValue::from_static("dev1"),
        );

        let order = HistoryEntry {
            id: "2".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 12,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://example.invalid/orders?tag=dev1".to_string(),
                headers: order_req_headers,
                body: Some(r#"{"tag":"dev1"}"#.to_string()),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 201,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let (generated, vars) =
            HttpGenerator::generate_with_policy(&[login, order], false, None, false).unwrap();

        // F2 方案 B：剥离上游 sid 后，残留非敏感 pref=local999 变为注释（不生成误导性的 cookie: {{cookie}}）
        assert!(
            generated.contains("# Cookie: pref=local999"),
            "residual non-upstream cookie must be commented out: {generated}"
        );
        assert!(
            !vars.contains(&"cookie".to_string()),
            "must not emit misleading {{cookie}} variable when upstream jar manages session: {vars:?}"
        );
        assert!(
            !generated.contains("v1111"),
            "upstream session cookie must be stripped: {generated}"
        );
        assert!(
            generated.contains("x-csrf-token: {{xsrf_token}}"),
            "{generated}"
        );
        assert!(generated.contains("x-env-tag: dev1"), "{generated}");
        assert!(generated.contains("tag=dev1"), "{generated}");
        assert!(generated.contains("\"tag\": \"dev1\""), "{generated}");
    }

    /// F1 + F4：URL Path 段命中上游 body.id 自动模板化并生成 @capture；Content-Type 不再误生成 @capture
    #[test]
    fn test_generate_traces_url_path_segment_and_skips_content_type_header() {
        let mut create_resp_headers = HeaderMap::new();
        create_resp_headers.insert(
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("application/json"),
        );
        let create = HistoryEntry {
            id: "1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 15,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/orders2".to_string(),
                headers: create_resp_headers.clone(),
                body: Some(r#"{"item":"book"}"#.to_string()),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 201,
                headers: create_resp_headers.clone(),
                body: Some(r#"{"id":"ORD-1001"}"#.to_string()),
            },
        };
        let ship = HistoryEntry {
            id: "2".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 18,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/orders2/ORD-1001/ship".to_string(),
                headers: create_resp_headers,
                body: None,
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 500,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let (generated, _vars) =
            HttpGenerator::generate_with_policy(&[create, ship], true, None, false).unwrap();

        assert!(
            generated.contains("# @capture id from body.id"),
            "missing @capture id: {generated}"
        );
        assert!(
            generated.contains("POST {{base_url}}/orders2/{{id}}/ship"),
            "path segment must be templatized: {generated}"
        );
        assert!(
            !generated.contains("@capture content_type"),
            "Content-Type must not produce @capture: {generated}"
        );
        assert!(
            generated.contains("content-type: application/json"),
            "Content-Type must remain literal: {generated}"
        );
    }

    /// N2b 方案 Y：repro.http 统一生成 {{repro_<slug>}}，支持同值复用、同键异值递增、
    /// T2 优先于方案 Y、Form 表单体覆盖、PII 保持 *** 且 0 明文。
    #[test]
    fn test_generate_for_repro_scoped_dedup_increment_t2_form_and_pii() {
        let mut h1 = HeaderMap::new();
        h1.insert(
            HeaderName::from_static("x-api-key"),
            HeaderValue::from_static("shared_key_9988"),
        );
        let login1 = HistoryEntry {
            id: "1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 10,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/login".to_string(),
                headers: h1,
                body: Some(
                    r#"{"user":"alice","password":"pw_admin_123","phone":"13800138000"}"#
                        .to_string(),
                ),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 200,
                headers: HeaderMap::new(),
                body: Some(r#"{"refresh_token":"rt_upstream_999999"}"#.to_string()),
            },
        };

        let mut h2 = HeaderMap::new();
        h2.insert(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Bearer shared_key_9988"),
        );
        let exchange = HistoryEntry {
            id: "2".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 11,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/exchange".to_string(),
                headers: h2,
                body: Some(
                    r#"{"refresh_token":"rt_upstream_999999","password":"pw_subuser_456"}"#
                        .to_string(),
                ),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 200,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let mut h3 = HeaderMap::new();
        h3.insert(
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        );
        let form_req = HistoryEntry {
            id: "3".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 12,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/oauth/token".to_string(),
                headers: h3,
                body: Some("grant_type=client_credentials&client_secret=cs_raw_777".to_string()),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 500,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let (generated, vars) =
            HttpGenerator::generate_for_repro(&[login1, exchange, form_req], None).unwrap();

        // 1. 同值复用：login1 x-api-key 与 exchange Authorization Bearer 共用同一变量
        assert!(
            generated.contains("x-api-key: {{repro_x_api_key}}"),
            "{generated}"
        );
        assert!(
            generated.contains("authorization: Bearer {{repro_x_api_key}}"),
            "shared secret across headers must reuse variable:\n{generated}"
        );

        // 2. 同键异值递增：两步不同 password -> repro_password & repro_password_2
        assert!(
            generated.contains("\"password\": \"{{repro_password}}\""),
            "{generated}"
        );
        assert!(
            generated.contains("\"password\": \"{{repro_password_2}}\""),
            "{generated}"
        );

        // 3. T2 优先于方案 Y：refresh_token 走 @capture，不进 repro_*
        assert!(
            generated.contains("# @capture refresh_token from body.refresh_token"),
            "{generated}"
        );
        assert!(
            generated.contains("\"refresh_token\": \"{{refresh_token}}\""),
            "{generated}"
        );
        assert!(
            !vars.contains(&"repro_refresh_token".to_string()),
            "T2 captured value must not allocate repro var: {vars:?}"
        );

        // 4. Form Body 敏感键覆盖
        assert!(
            generated
                .contains("grant_type=client_credentials&client_secret={{repro_client_secret}}"),
            "{generated}"
        );

        // 5. PII 保持 *** 且 0 明文凭据
        assert!(generated.contains("\"phone\": \"***\""), "{generated}");
        for raw in [
            "shared_key_9988",
            "pw_admin_123",
            "pw_subuser_456",
            "rt_upstream_999999",
            "cs_raw_777",
            "13800138000",
        ] {
            assert!(
                !generated.contains(raw),
                "repro.http must not contain raw secret/PII '{raw}':\n{generated}"
            );
        }
    }

    /// Review P0/P1 安全回归：
    /// 1. 敏感键嵌套 Object / Array 时必须递归模板化，不得原样 clone 泄漏明文；
    /// 2. JSON 非敏感键内嵌厂商密钥（sk_live_*）与 URL 凭据必须兜底脱敏；
    /// 3. 非 JSON / 非 Form 请求体（纯文本/XML）必须经策略脱敏，保证 0 明文。
    #[test]
    fn test_generate_for_repro_redacts_nested_sensitive_and_non_json_bodies() {
        let nested_json = HistoryEntry {
            id: "1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 10,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/nested".to_string(),
                headers: HeaderMap::new(),
                body: Some(
                    r#"{
                        "credentials": {"username": "nested_u_secret", "pass": "nested_pw_123"},
                        "auth_tokens": ["arr_tok_1", "arr_tok_2"],
                        "note": "vendor key sk_live_abcdef1234567890abcd",
                        "callback": "https://admin:cb_pass_999@hook.example.com/cb"
                    }"#
                    .to_string(),
                ),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 500,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let mut plain_headers = HeaderMap::new();
        plain_headers.insert(
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("text/plain"),
        );
        let plain_text = HistoryEntry {
            id: "2".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 12,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "POST".to_string(),
                url: "http://127.0.0.1:8080/raw".to_string(),
                headers: plain_headers,
                body: Some("Authorization: Bearer raw_plain_bearer_999999".to_string()),
                redacted_var_hints: Vec::new(),
            },
            response: ResponseMeta {
                status: 500,
                headers: HeaderMap::new(),
                body: None,
            },
        };

        let (generated, _vars) =
            HttpGenerator::generate_for_repro(&[nested_json, plain_text], None).unwrap();

        for leaked in [
            "nested_u_secret",
            "nested_pw_123",
            "arr_tok_1",
            "arr_tok_2",
            "sk_live_abcdef1234567890abcd",
            "cb_pass_999",
            "raw_plain_bearer_999999",
        ] {
            assert!(
                !generated.contains(leaked),
                "repro.http leaked raw secret '{leaked}':\n{generated}"
            );
        }
        assert!(
            generated.contains("{{repro_pass}}") && generated.contains("{{repro_auth_tokens}}"),
            "nested sensitive leaves must be templatized as repro vars:\n{generated}"
        );
    }

    fn hint_entry(auth_value: &str, hint: &str) -> HistoryEntry {
        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("authorization"),
            HeaderValue::from_str(auth_value).unwrap(),
        );
        HistoryEntry {
            id: "hint-1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 10,
            source: None,
            request: RequestSnapshot {
                timeout: None,
                method: "GET".to_string(),
                url: "https://api.com/profile".to_string(),
                headers,
                body: None,
                redacted_var_hints: vec![("Authorization".to_string(), hint.to_string())],
            },
            response: ResponseMeta {
                status: 401,
                headers: HeaderMap::new(),
                body: None,
            },
        }
    }

    #[test]
    fn test_mixed_literal_header_hint_does_not_leak() {
        let entry = hint_entry(
            "Bearer LITERAL-SECRET-XYZ tok-live",
            "Bearer LITERAL-SECRET-XYZ {{tok}}",
        );
        let generated = HttpGenerator::generate(&[entry]).unwrap();
        assert!(
            !generated.contains("LITERAL-SECRET-XYZ"),
            "mixed literal hint must not be written through:\n{generated}"
        );
    }

    #[test]
    fn test_safe_header_hint_keeps_original_placeholder() {
        let entry = hint_entry("Bearer tok-live-abc", "Bearer {{tok}}");
        let generated = HttpGenerator::generate(&[entry]).unwrap();
        assert!(
            generated.contains("authorization: Bearer {{tok}}")
                || generated.contains("Authorization: Bearer {{tok}}"),
            "safe hint must keep original placeholder:\n{generated}"
        );
        assert!(!generated.contains("tok-live-abc"));
    }
}
