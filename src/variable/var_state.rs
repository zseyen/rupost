//! R-2（免重填主线）：捕获变量跨运行持久化（`--var-state`）。
//!
//! 契约：套件结束时把运行期捕获的变量（`@capture`/插件 `set_variables`）写入
//! 指定文件（0600 原子写，同快照安全防线）；下次运行经 `load_suite_context`
//! 回灌为**最低优先级层**（只补缺，绝不覆盖 `--var`/`.env`/toml 显式值）——
//! token 型 API 第二次运行免重跑登录。

use crate::security::fs::write_private_file_atomic;
use crate::{Result, RupostError};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

/// 持久化捕获变量（0600 + 原子替换，防 symlink/权限漂移）
pub fn save_var_state(path: &Path, vars: &HashMap<String, String>) -> Result<()> {
    let json = serde_json::to_vec_pretty(&vars)?;
    write_private_file_atomic(path, &json)
}

/// 读取持久化变量；文件缺失/损坏返回 None（损坏不静默——由调用方告警区分缺失与损坏）
pub fn load_var_state(path: &Path) -> Option<Result<HashMap<String, String>>> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => return Some(Err(RupostError::IoError(e))),
    };
    match serde_json::from_str::<HashMap<String, String>>(&raw) {
        Ok(vars) => Some(Ok(vars)),
        Err(e) => Some(Err(RupostError::JsonError(e))),
    }
}

/// 回灌为最低优先级层：仅补 `context` 中未设置的键，显式值（--var/.env/toml）恒优先
pub fn backfill_missing(
    context: &mut crate::variable::VariableContext,
    vars: &HashMap<String, String>,
) -> usize {
    let mut filled = 0;
    for (k, v) in vars {
        if context.get(k).is_none() {
            context.insert(k.clone(), v.clone());
            filled += 1;
        }
    }
    filled
}

/// B1/KI-14（M0-Pre C1-0b）：持久化前过滤——**按值**排除 CLI `--var` 注入的键值
/// 对（操作员手工注入的密钥面不得经 var-state 文件带去其他主机/会话），显式
/// `--var-state-include-cli` 放行。按值而非按键：若运行期 `@capture`/插件覆盖了
/// 同名键，覆盖后的**新值**照常落盘（安全排除的是操作员注入值，不是该键的全部数据）；
/// `default_scheme` 系统键恒排除。
pub fn filter_persisted_vars(
    vars: &HashMap<String, String>,
    cli_vars: &[(String, String)],
    include_cli: bool,
) -> HashMap<String, String> {
    vars.iter()
        .filter(|(k, v)| {
            k.as_str() != crate::variable::types::DEFAULT_SCHEME_KEY
                && (include_cli || !cli_vars.iter().any(|(ck, cv)| ck == k.as_str() && cv == *v))
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variable::VariableContext;

    #[test]
    fn test_var_state_roundtrip_and_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vars.json");
        assert!(load_var_state(&path).is_none(), "缺失返回 None");

        let mut vars = HashMap::new();
        vars.insert("auth_token".to_string(), "tok-42".to_string());
        save_var_state(&path, &vars).unwrap();

        if let Some(mode) = crate::platform::unix_mode(&path).unwrap() {
            assert_eq!(mode, 0o600, "var-state 落盘必须 0600");
        }

        let loaded = load_var_state(&path).unwrap().unwrap();
        assert_eq!(loaded.get("auth_token").map(String::as_str), Some("tok-42"));
    }

    #[test]
    fn test_var_state_corrupt_file_is_reported_not_silent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.json");
        std::fs::write(&path, "{not json").unwrap();
        let outcome = load_var_state(&path);
        assert!(
            outcome.is_some() && outcome.unwrap().is_err(),
            "损坏必须可报告"
        );
    }

    #[test]
    fn test_backfill_missing_never_overrides_explicit_values() {
        let mut ctx = VariableContext::new();
        ctx.insert("auth_token", "explicit-value");
        ctx.insert("fresh_key", "from-capture");
        let mut persisted = HashMap::new();
        persisted.insert("auth_token".to_string(), "stale-token".to_string());
        persisted.insert("only_in_state".to_string(), "filled".to_string());

        let filled = backfill_missing(&mut ctx, &persisted);
        assert_eq!(filled, 1, "仅补缺");
        assert_eq!(ctx.get("auth_token").as_deref(), Some("explicit-value"));
        assert_eq!(ctx.get("only_in_state").as_deref(), Some("filled"));
        assert_eq!(ctx.get("fresh_key").as_deref(), Some("from-capture"));
    }

    /// B1/KI-14 决策表（反假守护：删「值相等」比对臂 → CLI 密钥值落盘，测试
    /// 确定性变红；换成按键全排除 → 运行期覆盖值丢失臂变红）。
    #[test]
    fn test_filter_persisted_vars_cli_exclusion_table() {
        let mut vars = HashMap::new();
        // CLI 注入且未被运行期覆盖 → 排除
        vars.insert("cli_password".to_string(), "Sup3rCliVar999".to_string());
        // CLI 注入但运行期 @capture 覆盖出新值 → 新值照常落盘
        vars.insert("cap_token".to_string(), "runtime-refreshed-tok".to_string());
        // 纯运行期捕获 → 保留
        vars.insert("cap_bearer".to_string(), "captured-tok".to_string());
        vars.insert(
            crate::variable::types::DEFAULT_SCHEME_KEY.to_string(),
            "https".to_string(),
        );

        let cli_vars = vec![
            ("cli_password".to_string(), "Sup3rCliVar999".to_string()),
            ("cap_token".to_string(), "cli-stale-value".to_string()),
        ];

        // 默认：CLI 注入值排除；运行期覆盖值保留；capture 保留；系统键排除
        let out = filter_persisted_vars(&vars, &cli_vars, false);
        assert!(
            !out.values().any(|v| v == "Sup3rCliVar999"),
            "CLI 注入值默认不落盘: {out:?}"
        );
        assert_eq!(
            out.get("cap_token").map(String::as_str),
            Some("runtime-refreshed-tok"),
            "运行期覆盖的新值必须保留（按键全排除会误伤）"
        );
        assert_eq!(
            out.get("cap_bearer").map(String::as_str),
            Some("captured-tok")
        );
        assert!(!out.contains_key(crate::variable::types::DEFAULT_SCHEME_KEY));

        // 显式放行：CLI 注入值随行
        let out = filter_persisted_vars(&vars, &cli_vars, true);
        assert_eq!(
            out.get("cli_password").map(String::as_str),
            Some("Sup3rCliVar999"),
            "--var-state-include-cli 显式放行"
        );
    }
}
