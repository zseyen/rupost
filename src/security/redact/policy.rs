//! 脱敏策略控制中心（批三-6 拆分：策略判定与派生；词表见 super、掩码原语见 primitives）。

use std::collections::HashSet;

use super::is_pii_key;
use super::primitives::{BUILTIN_POLICY, mask_inline_secrets, mask_pii};
use super::{DEFAULT_IGNORE_KEYS, is_hard_sensitive_key, matches_fuzzy_sensitive_key};
use crate::security::redact_audit::{RedactionAuditLog, RedactionSource};

/// 判断 Header 键名是否属于敏感信息（全局内置默认判定）
#[inline]
pub fn is_sensitive_key(key: &str) -> bool {
    BUILTIN_POLICY.is_sensitive(key)
}

/// 脱敏策略控制中心
#[derive(Debug, Clone)]
pub struct RedactionPolicy {
    /// 项目自定义新增的敏感键（强制判定为敏感）
    pub(crate) extra_keys: HashSet<String>,
    /// 用户与内置的豁免键（审查批二 C-d 裁决：子串包含豁免——键名精确等于
    /// 豁免键、或包含豁免键作为子串，均豁免模糊匹配层；后缀变体如
    /// `next_page_token_v2` 可被 `next_page_token` 豁免。硬键护栏前置不可豁免。
    /// 注：豁免键自身也是子串语义——`ignore=["token"]` 会豁免全部含 token 的键，
    /// 用户自行承担粒度）
    pub(crate) ignore_keys: HashSet<String>,
}

impl Default for RedactionPolicy {
    fn default() -> Self {
        Self::builtin()
    }
}

#[derive(Debug, serde::Deserialize, Default)]
struct TomlRootForRedaction {
    #[serde(default)]
    export: Option<TomlExportForRedaction>,
}

#[derive(Debug, serde::Deserialize, Default)]
struct TomlExportForRedaction {
    #[serde(default)]
    redaction: Option<TomlRedactionConfig>,
}

#[derive(Debug, serde::Deserialize, Default)]
struct TomlRedactionConfig {
    #[serde(default)]
    extra_keys: Vec<String>,
    #[serde(default)]
    ignore_keys: Vec<String>,
}

impl RedactionPolicy {
    /// 从 TOML 配置字符串解析装配 [export.redaction] 规则
    pub fn from_toml_str(toml_str: &str) -> Result<Self, String> {
        let root: TomlRootForRedaction = toml::from_str(toml_str)
            .map_err(|e| format!("Failed to parse [export.redaction] config: {e}"))?;

        if let Some(export) = root.export
            && let Some(redaction) = export.redaction
        {
            Ok(Self::new(redaction.extra_keys, redaction.ignore_keys))
        } else {
            Ok(Self::builtin())
        }
    }

    /// 获取内核内置默认策略
    pub fn builtin() -> Self {
        Self {
            extra_keys: HashSet::new(),
            ignore_keys: DEFAULT_IGNORE_KEYS.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// 构建包含外部配置与活文档标注的定制策略
    pub fn new(
        extra_keys: impl IntoIterator<Item = impl AsRef<str>>,
        ignore_keys: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        Self::new_with_sink(
            extra_keys,
            ignore_keys,
            &crate::diagnostics::StderrWarningSink,
        )
    }

    /// 构建包含外部配置与活文档标注的定制策略（通过 `WarningSink` 传递护栏阻断告警）
    pub fn new_with_sink(
        extra_keys: impl IntoIterator<Item = impl AsRef<str>>,
        ignore_keys: impl IntoIterator<Item = impl AsRef<str>>,
        sink: &dyn crate::diagnostics::WarningSink,
    ) -> Self {
        let mut policy = Self::builtin();

        for key in extra_keys {
            let normalized = key.as_ref().trim().to_ascii_lowercase();
            if !normalized.is_empty() {
                policy.extra_keys.insert(normalized);
            }
        }

        for key in ignore_keys {
            let normalized = key.as_ref().trim().to_ascii_lowercase();
            if normalized.is_empty() {
                continue;
            }
            // R3 安全护栏：严禁豁免硬键！
            if is_hard_sensitive_key(normalized.as_str()) {
                sink.emit(
                    crate::diagnostics::WarningSeverity::Security,
                    "security::redact",
                    &format!(
                        "安全护栏阻断：硬键 '{normalized}' 属于核心凭据，不可被 ignore 豁免！"
                    ),
                );
                continue;
            }
            policy.ignore_keys.insert(normalized);
        }

        policy
    }

    /// 结合请求级键列表派生新策略（供 `report` 等无 `parser` 依赖模块复用；护栏与 `@no-redact` 同源）
    pub fn with_key_overrides(&self, extra_keys: &[String], ignore_keys: &[String]) -> Self {
        self.with_key_overrides_with_sink(
            extra_keys,
            ignore_keys,
            &crate::diagnostics::StderrWarningSink,
        )
    }

    /// 结合请求级键列表派生新策略（通过 `WarningSink` 传递护栏阻断告警）
    pub fn with_key_overrides_with_sink(
        &self,
        extra_keys: &[String],
        ignore_keys: &[String],
        sink: &dyn crate::diagnostics::WarningSink,
    ) -> Self {
        if extra_keys.is_empty() && ignore_keys.is_empty() {
            return self.clone();
        }
        let mut derived = self.clone();
        for k in extra_keys {
            let normalized = k.trim().to_ascii_lowercase();
            if !normalized.is_empty() {
                derived.extra_keys.insert(normalized);
            }
        }
        for k in ignore_keys {
            let normalized = k.trim().to_ascii_lowercase();
            if normalized.is_empty() {
                continue;
            }
            if is_hard_sensitive_key(normalized.as_str()) {
                sink.emit(
                    crate::diagnostics::WarningSeverity::Security,
                    "security::redact",
                    &format!("安全护栏阻断：文件内标注 @no-redact 无法豁免硬键 '{normalized}'！"),
                );
                continue;
            }
            derived.ignore_keys.insert(normalized);
        }
        derived
    }

    /// 结合请求级元数据 (@sensitive / @no-redact) 派生新策略（活文档就地标注优先于全局配置）
    pub fn with_request_metadata(&self, meta: &crate::parser::types::RequestMetadata) -> Self {
        self.with_request_metadata_with_sink(meta, &crate::diagnostics::StderrWarningSink)
    }

    /// 结合请求级元数据派生新策略（通过 `WarningSink` 传递护栏阻断告警）
    pub fn with_request_metadata_with_sink(
        &self,
        meta: &crate::parser::types::RequestMetadata,
        sink: &dyn crate::diagnostics::WarningSink,
    ) -> Self {
        self.with_key_overrides_with_sink(&meta.sensitive_keys, &meta.no_redact_keys, sink)
    }

    /// 项目级自定义敏感键数量（`[export.redaction] extra_keys` + `@sensitive`；
    /// 供报告 `masking` 标识判定 `custom:<n>` 形态）
    pub fn extra_key_count(&self) -> usize {
        self.extra_keys.len()
    }

    /// 核心判定函数：判断键名是否属于敏感信息
    #[inline]
    pub fn is_sensitive(&self, key: &str) -> bool {
        let lower = key.trim().to_ascii_lowercase();
        let key_str = lower.as_str();

        // 1. 用户显式标注 / 配置的敏感键优先
        if self.extra_keys.contains(key_str) {
            return true;
        }

        // 2. 内置硬键（含 Authorization*）不可穿透
        if is_hard_sensitive_key(key_str) {
            return true;
        }

        // 3. 豁免检查（只作用于模糊匹配层；精确命中或包含豁免键为子串均豁免）
        if self.ignore_keys.contains(key_str)
            || self
                .ignore_keys
                .iter()
                .any(|ig| !ig.is_empty() && key_str.contains(ig.as_str()))
        {
            return false;
        }

        // 4. 内置模糊词族子串与词根匹配
        matches_fuzzy_sensitive_key(key_str)
    }

    /// 对 Header 凭据值进行掩码脱敏（支持可选审计记录）
    pub fn redact_header_value_audited(
        &self,
        key: &str,
        value: &str,
        mut audit_log: Option<&mut RedactionAuditLog>,
    ) -> String {
        if !self.is_sensitive(key) {
            return value.to_string();
        }
        let (masked, scheme) = if let Some((scheme, rest)) = value.split_once(' ')
            && !rest.trim().is_empty()
            && matches!(
                scheme.to_ascii_uppercase().as_str(),
                "BEARER" | "BASIC" | "DIGEST" | "TOKEN"
            ) {
            (format!("{scheme} [REDACTED]"), Some(scheme))
        } else {
            ("[REDACTED]".to_string(), None)
        };

        if let Some(ref mut log) = audit_log {
            log.record(key, scheme, value.len(), RedactionSource::Header);
        }

        masked
    }

    /// 对 Header 凭据值进行掩码脱敏
    pub fn redact_header_value(&self, key: &str, value: &str) -> String {
        self.redact_header_value_audited(key, value, None)
    }

    /// 对形如 `key=value&k2=v2` 的序列进行脱敏，复用 policy.is_sensitive
    /// 返回 `(脱敏后的序列字符串, 是否发生改变)`
    pub fn redact_key_value_pairs(
        &self,
        pairs: impl IntoIterator<Item = (impl AsRef<str>, impl AsRef<str>)>,
        source: RedactionSource,
        mut audit_log: Option<&mut RedactionAuditLog>,
    ) -> (String, bool) {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        let mut changed = false;

        for (k, v) in pairs {
            let k_ref = k.as_ref();
            let v_ref = v.as_ref();
            if self.is_sensitive(k_ref) {
                if let Some(ref mut log) = audit_log {
                    log.record(k_ref, None, v_ref.len(), source);
                }
                serializer.append_pair(k_ref, "[REDACTED]");
                changed = true;
            } else {
                serializer.append_pair(k_ref, v_ref);
            }
        }

        (serializer.finish(), changed)
    }

    /// 脱敏 URL Query 与 Fragment 参数中的敏感键值（支持可选审计记录）
    pub fn redact_url_audited(
        &self,
        raw_url: &str,
        mut audit_log: Option<&mut RedactionAuditLog>,
    ) -> String {
        let Ok(mut parsed) = url::Url::parse(raw_url) else {
            // S4（M0-Pre C1-0a）：非标准/模板 URL（如 `{{base_url}}/v1?api_key=...`）
            // 解析失败时绝不原样返回明文——先按策略扫 query/fragment 键值，再过内联凭据兜底
            return self.redact_unparsed_url(raw_url, audit_log);
        };
        let mut changed = false;

        // userinfo 密码段（https://user:pass@host）
        if let Some(pass) = parsed.password() {
            let pass_len = pass.len();
            let _ = parsed.set_password(Some("[REDACTED]"));
            changed = true;
            if let Some(ref mut log) = audit_log {
                log.record("password", None, pass_len, RedactionSource::UrlQuery);
            }
        }

        // fragment 凭据（OAuth implicit 流：#access_token=...，SPA 路由：#/login?token=...）
        if let Some(frag) = parsed.fragment() {
            if let Some((path, query_str)) = frag.split_once('?') {
                // SPA 路由形态：#/path?token=secret123&env=prod
                let pairs: Vec<(String, String)> =
                    url::form_urlencoded::parse(query_str.as_bytes())
                        .map(|(k, v)| (k.into_owned(), v.into_owned()))
                        .collect();
                if pairs.iter().any(|(k, _)| self.is_sensitive(k)) {
                    let (redacted_query, was_changed) = self.redact_key_value_pairs(
                        pairs,
                        RedactionSource::UrlFragment,
                        audit_log.as_deref_mut(),
                    );
                    if was_changed {
                        let new_frag = format!("{path}?{redacted_query}");
                        parsed.set_fragment(Some(&new_frag));
                        changed = true;
                    }
                }
            } else if frag.contains('=') {
                // OAuth implicit 流形态：#access_token=secret123&state=xyz
                let pairs: Vec<(String, String)> = url::form_urlencoded::parse(frag.as_bytes())
                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                    .collect();
                if pairs.iter().any(|(k, _)| self.is_sensitive(k)) {
                    let (redacted_frag, was_changed) = self.redact_key_value_pairs(
                        pairs,
                        RedactionSource::UrlFragment,
                        audit_log.as_deref_mut(),
                    );
                    if was_changed {
                        parsed.set_fragment(Some(&redacted_frag));
                        changed = true;
                    }
                }
            }
            // 纯锚点形态（无 '?' 且无 '='），如 #keyboard-shortcuts、#accessibility、#section-2
            // 纯锚点不包含键值参数，100% 保持原样，彻底避免误杀！
        }

        // query 敏感键值
        let pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        if pairs.iter().any(|(k, _)| self.is_sensitive(k)) {
            let (new_query, was_changed) =
                self.redact_key_value_pairs(pairs, RedactionSource::UrlQuery, audit_log);
            if was_changed {
                parsed.set_query(Some(&new_query));
                changed = true;
            }
        }

        if changed {
            parsed.into()
        } else {
            raw_url.to_string()
        }
    }

    /// S4 兜底：对无法被 `url::Url::parse` 解析的模板/相对 URL，对 `?query` / `#fragment`
    /// 按策略脱敏敏感键值，并再过一遍 `mask_inline_secrets` 覆盖路径/正文内联凭据。
    fn redact_unparsed_url(
        &self,
        raw_url: &str,
        mut audit_log: Option<&mut RedactionAuditLog>,
    ) -> String {
        let mut out = if let Some((head, tail)) = raw_url.split_once('?') {
            let (query_part, frag_part) = match tail.split_once('#') {
                Some((q, f)) => (q, Some(f)),
                None => (tail, None),
            };
            let masked_query = query_part
                .split('&')
                .map(|seg| match seg.split_once('=') {
                    Some((k, v)) if self.is_sensitive(k) => {
                        if let Some(ref mut log) = audit_log {
                            log.record(k, None, v.len(), RedactionSource::UrlQuery);
                        }
                        format!("{k}=[REDACTED]")
                    }
                    _ => seg.to_string(),
                })
                .collect::<Vec<_>>()
                .join("&");
            match frag_part {
                Some(f) => format!("{head}?{masked_query}#{f}"),
                None => format!("{head}?{masked_query}"),
            }
        } else {
            raw_url.to_string()
        };
        out = mask_inline_secrets(&out);
        out
    }

    /// 脱敏 URL Query 参数中的敏感键值
    pub fn redact_url(&self, raw_url: &str) -> String {
        self.redact_url_audited(raw_url, None)
    }

    /// 脱敏 URL 凭据并擦除路径/参数中裸露的 PII（S3：报告 URL 出口 SSOT）
    pub fn redact_url_with_pii(&self, raw_url: &str) -> String {
        mask_pii(&self.redact_url(raw_url))
    }

    /// 自由文本 URL 掩码
    pub fn redact_free_text(&self, text: &str) -> String {
        static URL_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = URL_RE
            .get_or_init(|| regex::Regex::new(r#"https?://[^\s"'<>`)]+"#).expect("url regex"));
        re.replace_all(text, |caps: &regex::Captures| self.redact_url(&caps[0]))
            .into_owned()
    }

    /// 自由文本全量脱敏 SSOT：URL 凭据 -> 内联键值/Bearer/Basic -> PII（邮箱/卡号/手机号）
    pub fn mask_free_text_and_secrets(&self, text: &str) -> String {
        mask_pii(&mask_inline_secrets(&self.redact_free_text(text)))
    }

    /// 判断断言表达式引用的字段是否命中本策略敏感键（含项目 extra_keys 与 @sensitive）
    pub fn assertion_targets_sensitive_key(&self, raw: &str) -> bool {
        raw.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|tok| self.is_sensitive(tok))
    }

    /// 策略感知的断言期望/实际/消息值脱敏（S2/S3：命中敏感键整体 `[REDACTED]`，
    /// 否则走全量自由文本脱敏 + 200B UTF-8 安全截断）
    pub fn redact_assertion_value(&self, raw: &str, value: Option<&str>) -> Option<String> {
        if self.assertion_targets_sensitive_key(raw) {
            value.map(|_| "[REDACTED]".to_string())
        } else {
            value.map(|s| {
                super::primitives::truncate_utf8_safe(&self.mask_free_text_and_secrets(s), 200)
            })
        }
    }

    /// 按路径叶子键名掩码差异/展示值（replay Smart Diff 与断言路径同源）：
    /// 路径命中敏感键 → 值整体 `[REDACTED]`，否则原样返回。
    pub fn mask_value_by_key_path(&self, path: &str, value: &str) -> String {
        if self.assertion_targets_sensitive_key(path) {
            "[REDACTED]".to_string()
        } else {
            value.to_string()
        }
    }

    /// 显式密钥按值擦除**先于**自由文本全量脱敏（预检 detail / 回显凭据出口）。
    /// 顺序不可反：`mask_pii` / `mask_inline_secrets` 若先改写凭据子串，
    /// 后续精确替换将失配，残留前后缀（Bugbot #36）。
    pub fn mask_free_text_with_explicit_secrets(&self, text: &str, secrets: &[String]) -> String {
        self.mask_free_text_and_secrets(&super::primitives::redact_explicit_secrets(text, secrets))
    }

    /// 判断断言表达式**引号外**标识符是否命中敏感键（跳过字符串字面量内的词，
    /// 避免 `body.name == "token"` 误伤；与分词版 `assertion_targets_sensitive_key` 互补）。
    pub fn expression_references_sensitive_field(&self, expr: &str) -> bool {
        let mut in_quote: Option<char> = None;
        let mut escaped = false;
        let mut ident = String::new();
        let flush_ident = |buf: &mut String, policy: &Self| -> bool {
            if buf.is_empty() {
                return false;
            }
            let hit = policy.is_sensitive(buf);
            buf.clear();
            hit
        };

        for ch in expr.chars() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == q {
                    in_quote = None;
                }
                continue;
            }
            if ch == '"' || ch == '\'' {
                if flush_ident(&mut ident, self) {
                    return true;
                }
                in_quote = Some(ch);
            } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ident.push(ch);
            } else if flush_ident(&mut ident, self) {
                return true;
            }
        }
        flush_ident(&mut ident, self)
    }

    /// 替换表达式中的字符串字面量为 `"[REDACTED]"`，保留字段名与比较符便于排障
    pub fn redact_quoted_literals(expr: &str) -> String {
        let mut out = String::with_capacity(expr.len());
        let mut in_quote: Option<char> = None;
        let mut escaped = false;
        for ch in expr.chars() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == q {
                    out.push_str("[REDACTED]");
                    out.push(ch);
                    in_quote = None;
                }
            } else {
                out.push(ch);
                if ch == '"' || ch == '\'' {
                    in_quote = Some(ch);
                }
            }
        }
        out
    }

    /// 断言表达式出口：敏感字段引用 → 字面量打码；否则自由文本全量脱敏
    pub fn mask_assertion_expression(&self, expr: &str) -> String {
        if self.expression_references_sensitive_field(expr) {
            Self::redact_quoted_literals(expr)
        } else {
            self.mask_free_text_and_secrets(expr)
        }
    }

    /// 敏感 Header 非 UTF-8 强制 `[REDACTED]` + 敏感值掩码；
    /// 多值 Header（Set-Cookie 等同名多值）逐值掩码，结构保真。
    pub fn mask_header_map(&self, map: &mut reqwest::header::HeaderMap) {
        let mut last_name: Option<reqwest::header::HeaderName> = None;
        let drained: Vec<(reqwest::header::HeaderName, reqwest::header::HeaderValue)> = map
            .drain()
            .filter_map(|(name, value)| {
                if let Some(n) = name {
                    last_name = Some(n);
                }
                last_name.clone().map(|n| (n, value))
            })
            .collect();
        for (name, value) in drained {
            match value.to_str() {
                Ok(val) => {
                    let masked = self.redact_header_value(name.as_str(), val);
                    if let Ok(hv) = reqwest::header::HeaderValue::from_str(&masked) {
                        map.append(name, hv);
                    }
                }
                Err(_) => {
                    if self.is_sensitive(name.as_str()) {
                        map.append(
                            name,
                            reqwest::header::HeaderValue::from_static("[REDACTED]"),
                        );
                    } else {
                        map.append(name, value);
                    }
                }
            }
        }
    }

    /// 策略感知的响应体脱敏并安全截断至 `max_bytes`
    pub fn redact_and_truncate_body(&self, body: &str, max_bytes: usize) -> String {
        let masked = self.mask_body_secrets(body);
        super::primitives::truncate_utf8_safe(&masked, max_bytes)
    }

    /// 快照 body 掩码：支持注入定制策略，豁免无需打码的字段
    pub fn mask_body_secrets(&self, body: &str) -> String {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if (trimmed.starts_with('{') || trimmed.starts_with('['))
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
        {
            let out = self.mask_json_pii(&val);
            serde_json::to_string(&out).unwrap_or_else(|_| trimmed.to_string())
        } else {
            self.mask_free_text_and_secrets(trimmed)
        }
    }

    /// JSON 掩码变体（原地改写）：敏感键 `[REDACTED]`，PII 数值键（phone/mobile/id_card）`***`，字符串叶子上的 PII 也打码
    pub fn mask_json_pii_in_place(&self, val: &mut serde_json::Value) {
        match val {
            serde_json::Value::Object(map) => {
                for (k, v) in map.iter_mut() {
                    if self.is_sensitive(k) {
                        *v = serde_json::Value::String("[REDACTED]".to_string());
                    } else if is_pii_key(k) && v.is_number() {
                        *v = serde_json::Value::String("***".to_string());
                    } else {
                        self.mask_json_pii_in_place(v);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items.iter_mut() {
                    self.mask_json_pii_in_place(item);
                }
            }
            serde_json::Value::String(s) => {
                *s = self.mask_free_text_and_secrets(s);
            }
            _ => {}
        }
    }

    /// JSON 掩码变体：敏感键 `[REDACTED]` 之外，PII 数值键与普通字符串叶子上的 PII 也打码
    pub fn mask_json_pii(&self, val: &serde_json::Value) -> serde_json::Value {
        let mut cloned = val.clone();
        self.mask_json_pii_in_place(&mut cloned);
        cloned
    }
}
