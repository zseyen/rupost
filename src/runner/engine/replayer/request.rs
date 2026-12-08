//! 快照请求还原、目标 URL 覆写与 `[REDACTED]` 脱敏头回填校验（W22/N16 纯逻辑层）。

use crate::Result;
use crate::history::SnapshotEntry;
use crate::http::Request;
use std::collections::HashMap;

/// 根据 `--target` 覆写快照请求的 scheme / host / port，并拼接可选路径前缀。
pub(super) fn rewrite_target_url(original_url: &str, parsed_target: Option<&url::Url>) -> String {
    let Some(parsed_target) = parsed_target else {
        return original_url.to_string();
    };
    let Ok(mut parsed_url) = url::Url::parse(original_url) else {
        return original_url.to_string();
    };
    parsed_url.set_scheme(parsed_target.scheme()).ok();
    parsed_url.set_host(parsed_target.host_str()).ok();
    parsed_url.set_port(parsed_target.port()).ok();

    let target_path = parsed_target.path().trim_end_matches('/');
    if !target_path.is_empty() {
        let original_path = parsed_url.path();
        let combined_path = crate::http::url::join_paths(&[target_path, original_path]);
        parsed_url.set_path(&combined_path);
    }
    parsed_url.to_string()
}

/// 发送前整套预检：任一条目的 `[REDACTED]` 头无法回填即 fail-closed 拦截（0 外发）。
pub(super) fn validate_suite_redacted_headers(
    entries: &[SnapshotEntry],
    refill_vars: &HashMap<String, String>,
) -> Result<()> {
    for entry in entries {
        resolve_entry_headers(entry, refill_vars)?;
    }
    Ok(())
}

/// 将快照条目还原为可发送的 `Request`（含 `[REDACTED]` 回填、Body 与 `@timeout` 恢复）。
pub(super) fn restore_request(
    entry: &SnapshotEntry,
    target_url: &str,
    refill_vars: &HashMap<String, String>,
) -> Result<Request> {
    let mut req = Request::new(&entry.request.method, target_url)?;
    let resolved_pairs = resolve_entry_headers(entry, refill_vars)?;
    for (name, val_str) in resolved_pairs {
        req = req.with_header(name.as_str(), &val_str)?;
    }
    if let Some(body_str) = &entry.request.body {
        req = req.with_body(body_str);
    }
    req = req.with_timeout(entry.request.timeout);
    Ok(req)
}

/// 单条目请求头提取 + `[REDACTED]` 回填统一入口（预检与发送共用 SSOT）。
fn resolve_entry_headers(
    entry: &SnapshotEntry,
    refill_vars: &HashMap<String, String>,
) -> Result<Vec<(String, String)>> {
    let pairs: Vec<(String, String)> = entry
        .request
        .headers
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let strict = !entry.request.redacted_var_hints.is_empty();
    resolve_redacted_headers_str(&pairs, &entry.request.redacted_var_hints, refill_vars).map_err(
        |missing| {
            let hint = if strict {
                "请用 --var KEY=VALUE 提供".to_string()
            } else {
                "快照无回填线索（redacted_var_hints 为空），--var 无法解析——请用当前版本带 --var-state 重录，或手工修正快照中的 [REDACTED] 头".to_string()
            };
            crate::RupostError::ParseError(format!(
                "脱敏头无法回填：{}——{hint}（W22/N16：发送前拦截，0 外发）",
                missing.join(", ")
            ))
        },
    )
}

/// W22 纯函数：脱敏头回填/拦截裁决（N16/AF-3c 起 legacy 与 strict **同轨 fail-closed**）。
pub(super) fn resolve_redacted_headers_str(
    headers: &[(String, String)],
    hints: &[(String, String)],
    refill: &HashMap<String, String>,
) -> std::result::Result<Vec<(String, String)>, Vec<String>> {
    let mut ctx = crate::variable::VariableContext::new();
    for (k, v) in refill {
        ctx.insert(k, v.clone());
    }
    let mut missing: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        if !value.contains("[REDACTED]") {
            out.push((name.clone(), value.clone()));
            continue;
        }
        let template = hints
            .iter()
            .find(|(hk, _)| hk.eq_ignore_ascii_case(name))
            .map(|(_, t)| t.clone());
        match template {
            Some(t) => {
                let resolved = crate::variable::VariableResolver::resolve(&t, &ctx);
                if resolved.contains("{{") {
                    let inner = resolved
                        .split("{{")
                        .skip(1)
                        .filter_map(|seg| seg.split("}}").next())
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>();
                    missing.extend(inner);
                    out.push((name.clone(), resolved));
                } else if resolved.contains("[REDACTED]") {
                    missing.push(format!("{name}(模板无回填变量)"));
                    out.push((name.clone(), resolved));
                } else {
                    out.push((name.clone(), resolved));
                }
            }
            None => {
                missing.push(format!("{name}(无模板线索)"));
            }
        }
    }
    if missing.is_empty() {
        Ok(out)
    } else {
        Err(missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn test_restore_request_preserves_non_ascii_header() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "x-note",
            reqwest::header::HeaderValue::from_bytes("中文备注".as_bytes()).unwrap(),
        );
        let entry = SnapshotEntry::new_success(
            "e1".to_string(),
            crate::history::model::RequestSnapshot {
                timeout: None,
                method: "GET".to_string(),
                url: "http://origin/x".to_string(),
                headers,
                body: None,
                redacted_var_hints: Vec::new(),
            },
            crate::history::model::ResponseSnapshot {
                status: 200,
                headers: reqwest::header::HeaderMap::new(),
                body: "ok".to_string(),
                body_truncated: Some(false),
            },
        );
        let req = restore_request(&entry, "http://127.0.0.1:1/x", &HashMap::new())
            .expect("restore must succeed");
        let restored = req.headers.get("x-note").expect("header must survive");
        assert_eq!(
            String::from_utf8_lossy(restored.as_bytes()),
            "中文备注",
            "non-ASCII header value must be lossy-preserved"
        );
    }

    #[test]
    fn resolve_redacted_headers_decision_table() {
        let headers = vec![
            ("content-type".to_string(), "application/json".to_string()),
            ("authorization".to_string(), "Bearer [REDACTED]".to_string()),
        ];
        let hints = vec![(
            "Authorization".to_string(),
            "Bearer {{auth_token}}".to_string(),
        )];

        let out = resolve_redacted_headers_str(
            &headers,
            &hints,
            &vars(&[("auth_token", "tok-refill-123")]),
        )
        .unwrap();
        assert_eq!(
            out[0],
            ("content-type".to_string(), "application/json".to_string())
        );
        assert_eq!(
            out[1],
            (
                "authorization".to_string(),
                "Bearer tok-refill-123".to_string()
            )
        );

        let err = resolve_redacted_headers_str(&headers, &hints, &vars(&[])).unwrap_err();
        assert!(err.iter().any(|m| m.contains("auth_token")), "{err:?}");

        let literal_headers = vec![
            ("authorization".to_string(), "Bearer [REDACTED]".to_string()),
            ("x-legacy".to_string(), "[REDACTED]".to_string()),
        ];
        let literal_hints = vec![("x-legacy".to_string(), "X [REDACTED]".to_string())];
        let err = resolve_redacted_headers_str(
            &literal_headers,
            &literal_hints,
            &vars(&[("auth_token", "tok-x")]),
        )
        .unwrap_err();
        assert!(err.iter().any(|m| m.contains("x-legacy")), "{err:?}");

        let legacy_headers = vec![("authorization".to_string(), "Bearer [REDACTED]".to_string())];
        let err = resolve_redacted_headers_str(&legacy_headers, &[], &vars(&[])).unwrap_err();
        assert!(err.iter().any(|m| m.contains("authorization")), "{err:?}");
    }
}
