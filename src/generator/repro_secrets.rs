//! 复现包 `repro.http` 凭据占位变量分配器（N2b 方案 Y）与残留 Cookie 注释化脱敏（F2 方案 B）。
//!
//! 设计要点：
//! - 与日常 `rupost generate`（`Standard` 模式）严格解耦，零破坏既有单测；
//! - `ReproScoped` 模式下，Header/Query/Fragment/JSON Body/Form Body 中未命中 T2 `@capture` 的
//!   凭据类敏感字段统一分配 `repro_<slug>`（跨请求、跨位置同值复用，同键异值递增 `_2`）；
//! - 自动预占 `base_url` 与全部 T2 `capture_name`，杜绝与本地 `.env` 或上游捕获撞名。

use crate::security::redact::{RedactionPolicy, is_sensitive_key};
use std::collections::{BTreeSet, HashMap};

/// 敏感凭据模板化模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SecretTemplateMode {
    /// 日常 `rupost generate`：Header/Query 语义化，Body 维持原样。
    #[default]
    Standard,
    /// 复现包 `repro.http`：Header/Query/Body 统一 `repro_<slug>` + 同值复用。
    ReproScoped,
}

/// 复现包作用域凭据变量分配器（纯内存状态，单次 `repro.http` 生成生命周期）。
#[derive(Debug, Default)]
pub(crate) struct ReproSecretAllocator {
    /// 原始明文凭据本体 -> 已分配变量名（跨请求、跨位置同值复用）
    by_value: HashMap<String, String>,
    /// 变量名计数（同键异值递增：repro_password -> repro_password_2）
    used_names: HashMap<String, usize>,
}

impl ReproSecretAllocator {
    /// 初始化分配器并预占保留变量名（如 `base_url` 与上游 `@capture` 变量名）。
    pub(crate) fn new<'a>(reserved_names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut used_names = HashMap::new();
        used_names.insert("base_url".to_string(), 1);
        for name in reserved_names {
            if !name.is_empty() {
                used_names.insert(name.to_string(), 1);
            }
        }
        Self {
            by_value: HashMap::new(),
            used_names,
        }
    }

    /// 跳过空串、`[REDACTED]` 或已是 `{{...}}` 占位形态的值，避免重复包装。
    pub(crate) fn should_skip_value(raw: &str) -> bool {
        let trimmed = raw.trim();
        trimmed.is_empty()
            || trimmed == "[REDACTED]"
            || (trimmed.starts_with("{{") && trimmed.ends_with("}}"))
    }

    /// 为敏感键 `key` 的凭据本体 `raw_core` 分配或复用 `repro_<slug>` 变量名并登记到 `variables`。
    pub(crate) fn allocate(
        &mut self,
        key: &str,
        raw_core: &str,
        variables: &mut BTreeSet<String>,
    ) -> Option<String> {
        let core = raw_core.trim();
        if Self::should_skip_value(core) {
            return None;
        }
        if let Some(existing) = self.by_value.get(core) {
            variables.insert(existing.clone());
            return Some(existing.clone());
        }

        let slug = sanitize_key_slug(key);
        let base = format!("repro_{slug}");
        let var_name = if let Some(&prev) = self.used_names.get(&base) {
            let mut next = prev + 1;
            let mut candidate = format!("{base}_{next}");
            while self.used_names.contains_key(&candidate) {
                next += 1;
                candidate = format!("{base}_{next}");
            }
            self.used_names.insert(base, next);
            self.used_names.insert(candidate.clone(), 1);
            candidate
        } else {
            self.used_names.insert(base.clone(), 1);
            base
        };

        self.by_value.insert(core.to_string(), var_name.clone());
        variables.insert(var_name.clone());
        Some(var_name)
    }
}

/// 键名规范化为小写下划线 slug（与 `HttpGenerator::var_name_from_key` 同规则）。
pub(crate) fn sanitize_key_slug(key: &str) -> String {
    let mut s = String::with_capacity(key.len());
    let mut prev_underscore = false;
    for c in key.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore {
            s.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() {
        "secret".to_string()
    } else {
        trimmed.to_string()
    }
}

/// F2 方案 B：剥离上游 `Set-Cookie` 后的残留 Cookie 文本写入注释前的安全清洗。
/// 若残留项中包含敏感键名（如 `token`/`sid`/`auth`），将其值掩码为 `[REDACTED]`，绝不把明文写进注释。
pub(crate) fn sanitize_residual_cookie_for_comment(
    residual: &str,
    policy: Option<&RedactionPolicy>,
) -> String {
    residual
        .split(';')
        .filter_map(|seg| {
            let trimmed = seg.trim();
            if trimmed.is_empty() {
                return None;
            }
            match trimmed.split_once('=') {
                Some((k, v)) => {
                    let key = k.trim();
                    let sensitive = match policy {
                        Some(p) => p.is_sensitive(key),
                        None => is_sensitive_key(key),
                    };
                    if sensitive {
                        Some(format!("{key}=[REDACTED]"))
                    } else {
                        Some(format!("{key}={}", v.trim()))
                    }
                }
                None => Some(trimmed.to_string()),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allocator_dedups_same_value_and_increments_same_key_diff_value() {
        let mut alloc = ReproSecretAllocator::new(["token"]);
        let mut vars = BTreeSet::new();

        let v1 = alloc.allocate("password", "secret_a", &mut vars).unwrap();
        let v2 = alloc.allocate("X-Api-Key", "secret_a", &mut vars).unwrap();
        let v3 = alloc.allocate("password", "secret_b", &mut vars).unwrap();

        assert_eq!(v1, "repro_password");
        assert_eq!(v2, "repro_password", "same value must reuse variable");
        assert_eq!(
            v3, "repro_password_2",
            "same key with different value must increment"
        );
        assert!(vars.contains("repro_password"));
        assert!(vars.contains("repro_password_2"));
    }

    #[test]
    fn test_allocator_skips_empty_redacted_and_templated_values() {
        let mut alloc = ReproSecretAllocator::new([]);
        let mut vars = BTreeSet::new();
        assert_eq!(alloc.allocate("password", "", &mut vars), None);
        assert_eq!(alloc.allocate("password", "[REDACTED]", &mut vars), None);
        assert_eq!(alloc.allocate("password", "{{existing}}", &mut vars), None);
        assert!(vars.is_empty());
    }

    #[test]
    fn test_sanitize_residual_cookie_masks_sensitive_keys() {
        let out = sanitize_residual_cookie_for_comment(
            "pref=compact; auth_token=raw999; theme=dark",
            None,
        );
        assert_eq!(out, "pref=compact; auth_token=[REDACTED]; theme=dark");
    }
}
