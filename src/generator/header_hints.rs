//! 导出 / 复现包生成时保留原始敏感头占位符，同时拒绝把混合字面凭据写回文件。

use super::trace::TracePlan;
use crate::history::model::HistoryEntry;
use std::collections::BTreeSet;

pub(super) fn first_placeholder_name(template: &str) -> Option<String> {
    let start = template.find("{{")?;
    let rest = &template[start + 2..];
    let end = rest.find("}}")?;
    let name = rest[..end].trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn strip_placeholders(template: &str) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("}}") {
            rest = &after[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// 提示模板只有在去掉占位符后不再残留字面凭据时才可原样写出。
fn hint_template_is_safe(template: &str) -> bool {
    if !template.contains("{{") {
        return false;
    }
    let leftover = strip_placeholders(template);
    let trimmed = leftover.trim();
    trimmed.is_empty()
        || matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "bearer" | "basic" | "digest" | "token"
        )
}

fn header_matches_traced_value(resolved: &str, traced: &str) -> bool {
    resolved == traced
        || resolved
            .split_once(' ')
            .is_some_and(|(_, rest)| rest.trim() == traced)
}

pub(super) fn align_capture_names_with_hints(plan: &mut TracePlan, entries: &[HistoryEntry]) {
    for link in &mut plan.links {
        let mut names = BTreeSet::new();
        for entry in entries.iter().skip(link.upstream_idx + 1) {
            for (header, template) in &entry.request.redacted_var_hints {
                let Some(value) = entry.request.headers.get(header.as_str()) else {
                    continue;
                };
                let resolved = String::from_utf8_lossy(value.as_bytes());
                if header_matches_traced_value(&resolved, &link.value)
                    && let Some(name) = first_placeholder_name(template)
                {
                    names.insert(name);
                }
            }
        }
        if names.len() == 1 {
            link.capture_name = names.into_iter().next().expect("unique hint name");
        }
    }
}

/// 仅当提示安全、且与当前 `@capture` 名一致（或没有溯源命中）时返回可写出的模板。
pub(super) fn safe_header_hint<'a>(
    entry: &'a HistoryEntry,
    key: &str,
    resolved: &str,
    traced: Option<&TracePlan>,
    entry_idx: usize,
) -> Option<&'a str> {
    let template = entry
        .request
        .redacted_var_hints
        .iter()
        .find(|(hint_key, _)| hint_key.eq_ignore_ascii_case(key))
        .map(|(_, template)| template.as_str())?;
    if !hint_template_is_safe(template) {
        return None;
    }
    let hint_name = first_placeholder_name(template)?;
    let traced_name = traced.and_then(|plan| {
        let core = resolved
            .split_once(' ')
            .map(|(_, rest)| rest.trim())
            .unwrap_or(resolved);
        plan.links
            .iter()
            .find(|link| link.value == core && entry_idx > link.upstream_idx)
            .map(|link| link.capture_name.as_str())
    });
    match traced_name {
        Some(traced) if hint_name != traced => None,
        _ => Some(template),
    }
}
