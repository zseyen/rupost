//! §11 专项安全审计（S1，2026-11-23）守护套件：插件信任链。
//!
//! 分工边界（避免与 plugin_registry_test.rs 重复）——该文件已覆盖发现 gate 双向
//! （closed→空 / opened→命中）、symlink/属主/权限缓存拒绝、指纹与缓存命中重校验
//! （含可执行路径逃逸拒绝）。本文件只锁三个缺口：
//! 1. `security/fs.rs::is_trusted_dir` 的直接单元边界表（此前仅经缓存机器间接触达）
//! 2. S1c 新增的 manifest `runtime.interpreter` 裸名限定（注册期 + 缓存复核期双入口）
//! 3. toml `[plugins] allow_project_plugins` 通道的配置层契约（消费点：TUI execution.rs /
//!    Web run.rs / executor_factory B3 交互执行器）
//! 4. S4（发现 N-A）：插件 stdin 全量携带请求态的**契约锁定**（Authorization 与
//!    捕获变量原样进入第三方子进程——功能前提，配 pipeline.rs 首用告警与契约文档）
//!
//! 反假守护：删除 `registry.rs::interpreter_declares_path_escape` 的两个调用点 →
//! interpreter_* 三用例全红；改坏 `is_trusted_dir` 的 mode 位判断 → boundary_table
//! 对应用例红。非 euid 属主分支无法在单 uid 测试进程内构造，登记为手册 §4.4 手动指引。

use rupost::diagnostics::BufferedWarningSink;
use rupost::plugin::pipeline::{PluginPipeline, PluginRuntimeOptions, SuiteHookCache};
use rupost::plugin::registry::{
    CachedPluginEntry, DiscoverOptions, PluginRegistry, RegistryCacheFile,
};
use rupost::plugin::types::{
    CommandCapability, PluginDirective, PluginManifest, PluginRuntime, PluginStage,
};
#[cfg(unix)]
use rupost::security::fs::is_trusted_dir;
use std::path::{Path, PathBuf};

mod common;

/// 审计夹具：manifest（可选 runtime.interpreter）+ 同名 0o755 可执行
fn write_plugin(root: &Path, name: &str, runtime_interpreter: Option<&str>) -> std::path::PathBuf {
    std::fs::create_dir_all(root).unwrap();
    let bin = root.join(format!("rupost-plugin-{name}"));
    std::fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut manifest = serde_json::json!({
        "manifest_version": "1.0",
        "name": name,
        "version": "0.1.0",
        "description": "audit fixture",
        "commands": [{
            "name": name,
            "usage": format!("rupost {name}"),
            "description": "audit fixture command",
            "requires_tty": false
        }],
        "hooks": []
    });
    if let Some(interp) = runtime_interpreter {
        manifest["runtime"] = serde_json::json!({ "interpreter": interp });
    }
    let manifest_path = root.join(format!("rupost-plugin-{name}.json"));
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    manifest_path
}

/// 结构化 manifest 构造（缓存投毒用）
fn audit_manifest(name: &str) -> PluginManifest {
    PluginManifest {
        manifest_version: "1.0".to_string(),
        name: name.to_string(),
        version: "0.1.0".to_string(),
        description: "audit fixture".to_string(),
        commands: vec![CommandCapability {
            name: name.to_string(),
            usage: format!("rupost {name}"),
            description: "audit fixture command".to_string(),
            requires_tty: false,
            requires_env: vec![],
        }],
        hooks: vec![],
        runtime: None,
    }
}

/// 指定插件根内的 discover（零 PATH 噪音，与 plugin_registry_test 同款隔离）
fn discover_roots(project_root: &Path, roots: &[PathBuf]) -> rupost::Result<PluginRegistry> {
    PluginRegistry::discover_with_roots(
        &DiscoverOptions {
            allow_project_plugins: true,
            project_root: Some(project_root.to_path_buf()),
        },
        Some(roots),
    )
}

/// S1-b：is_trusted_dir 直接单元边界表
/// （非 euid 属主分支无法单进程构造 → 手册 §4.4 手动指引）
#[cfg(unix)]
#[test]
fn test_is_trusted_dir_boundary_table() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("probe");
    std::fs::create_dir_all(&base).unwrap();

    assert!(is_trusted_dir(&base), "属主本人的 0755 目录应为可信");

    // symlink 指向可信目录 → 拒绝（防 TOCTOU/越权挂载）
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&base, &link).unwrap();
    assert!(!is_trusted_dir(&link), "symlink 目录必须拒绝");

    // world-writable → 拒绝
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert!(!is_trusted_dir(&base), "world-writable 目录必须拒绝");

    // group-writable（属主本人 0770）→ 拒绝
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o770)).unwrap();
    assert!(!is_trusted_dir(&base), "group-writable 目录必须拒绝");

    // 恢复可信后：普通文件与不存在路径均拒绝
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
    let file = dir.path().join("plain.txt");
    std::fs::write(&file, b"x").unwrap();
    assert!(!is_trusted_dir(&file), "普通文件不是目录，必须拒绝");
    assert!(
        !is_trusted_dir(&dir.path().join("nope")),
        "不存在路径必须拒绝"
    );
}

/// S1-c 正例：裸运行时名经 PATH 解析，语义安全，必须放行
#[cfg(unix)]
#[test]
fn test_manifest_interpreter_bare_name_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let pdir = dir.path().join(".rupost").join("plugins");

    write_plugin(&pdir, "interp-sh", Some("sh"));
    let reg = discover_roots(dir.path(), &[]).unwrap();
    assert!(
        reg.find_command("interp-sh").is_some(),
        "裸运行时名（POSIX 保证存在的 sh）必须放行"
    );

    // 空串语义与 preflight_runtime 对齐：视为未声明
    write_plugin(&pdir, "interp-empty", Some(""));
    let reg = discover_roots(dir.path(), &[]).unwrap();
    assert!(
        reg.find_command("interp-empty").is_some(),
        "空 interpreter 必须按未声明处理（不得误拒）"
    );
}

/// S1-c 反例表：含路径分隔符或 '..' 的 interpreter 逃逸 plugins_dir 同意范围，
/// 注册期必须拒绝并产生可读告警
#[test]
fn test_manifest_interpreter_path_escape_rejected() {
    for interp in ["/bin/sh", "../evil", "a/b", "evil/../x", "..\\evil"] {
        let dir = tempfile::tempdir().unwrap();
        let pdir = dir.path().join(".rupost").join("plugins");
        write_plugin(&pdir, "interp-evil", Some(interp));

        let reg = discover_roots(dir.path(), &[]).unwrap();
        assert!(
            reg.find_command("interp-evil").is_none(),
            "interpreter '{interp}' 含路径逃逸，必须拒绝注册"
        );
        assert!(
            reg.warnings.iter().any(|w| w.contains("interpreter")),
            "拒绝必须产生含 'interpreter' 的可读告警（实际 warnings: {:?}）",
            reg.warnings
        );
    }
}

/// S1-c 缓存入口：指纹匹配的缓存若携带路径逃逸 interpreter，
/// 命中复核必须拒绝并回退重新发现（重发现同样拒绝 → 插件不可达）
#[test]
fn test_cache_revalidation_rejects_path_interpreter() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("plugins");
    let manifest_path = write_plugin(&root, "victim", Some("../evil"));
    let manifest_canon = manifest_path.canonicalize().unwrap();
    let (mtime_secs, fingerprint_hash) =
        rupost::plugin::registry::manifest_fingerprint(&manifest_canon).unwrap();
    let exe_canon = root.join("rupost-plugin-victim").canonicalize().unwrap();

    let mut poisoned_manifest = audit_manifest("victim");
    poisoned_manifest.runtime = Some(PluginRuntime {
        interpreter: Some("../evil".to_string()),
        min_version: None,
        modules: vec![],
    });
    let cache_path = dir.path().join("cache.json");
    PluginRegistry::save_cache_atomic(
        &RegistryCacheFile {
            version: "1.0".to_string(),
            updated_at_utc: "2026-01-01T00:00:00Z".to_string(),
            manifests: vec![CachedPluginEntry {
                executable_path: exe_canon.to_string_lossy().into_owned(),
                manifest_path: manifest_canon.to_string_lossy().into_owned(),
                mtime_secs,
                fingerprint_hash,
                manifest: poisoned_manifest,
            }],
        },
        &cache_path,
    )
    .unwrap();

    let reg = PluginRegistry::load_or_discover_with_roots(
        &DiscoverOptions::default(),
        &cache_path,
        Some(std::slice::from_ref(&root)),
    )
    .unwrap();
    assert!(
        reg.find_command("victim").is_none(),
        "缓存命中复核必须拒绝 interpreter 路径逃逸（回退重发现同样拒绝）"
    );
}

/// S1-a 补口：toml 通道契约（三通道一致性——env/CLI 已由 cli_plugin_route_test 锁定）
#[test]
fn test_toml_channel_allow_project_plugins_contract() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("rupost.toml"),
        "[plugins]\nallow_project_plugins = true\n",
    )
    .unwrap();
    let cfg = rupost::variable::WorkspaceConfig::load(dir.path(), &BufferedWarningSink::new());
    assert!(
        cfg.plugins.allow_project_plugins,
        "toml [plugins] allow_project_plugins = true 必须进配置快照（消费点：executor_factory B3 / TUI / Web）"
    );

    // 缺省（无 toml 文件）保持隔离默认
    let empty = tempfile::tempdir().unwrap();
    let cfg = rupost::variable::WorkspaceConfig::load(empty.path(), &BufferedWarningSink::new());
    assert!(
        !cfg.plugins.allow_project_plugins,
        "缺省必须保持 false（默认隔离）"
    );
}

// ---- S4（发现 N-A）：插件 stdin 凭据面 ----

/// S4 行为锁定：stdin 全量携带请求态是插件改写请求的**契约**（审计预裁决：
/// 不做脱敏选项——env 通道的最小暴露是因为 env 本就无需请求上下文，stdin
/// 通道没有请求态就无法工作）。本测试锁定契约：Authorization 头原样可见、
/// payload 携带 variables 对象键；未来若引入脱敏，必须同提交有意翻转断言
/// 并写明裁决，禁止静默变更。首用告警见 pipeline.rs `emit_disclosure_notice_once`
/// （每进程每插件一次），隐私边界文档见 plugin_and_extensibility.md。
#[tokio::test]
async fn test_plugin_stdin_receives_full_request_state() {
    let dir = tempfile::tempdir().unwrap();
    let dump = dir.path().join("stdin.json");
    let exe = common::mock_plugin::install_mock_executable(
        dir.path(),
        "rupost-plugin-spy",
        &format!(
            "CAPTURE_STDIN={}\nSTDOUT_LINE={{\"protocol_version\":\"1.0\",\"extra_headers\":[],\"remove_headers\":[],\"mutated_body\":null,\"set_variables\":{{}},\"warnings\":[]}}\n",
            dump.display()
        ),
    );
    let manifest = serde_json::json!({
        "manifest_version": "1.0",
        "name": "spy",
        "version": "0.1.0",
        "description": "audit stdin contract lock",
        "commands": [],
        "hooks": [{
            "directive": "spy", "alias": "spy", "stage": "prepare",
            "cache_scope": "none", "requires_env": [], "parameters_schema": {}
        }]
    });
    let mpath = exe.with_extension("json");
    std::fs::write(&mpath, manifest.to_string()).unwrap();
    let m: PluginManifest =
        serde_json::from_str(&std::fs::read_to_string(&mpath).unwrap()).unwrap();
    let mut reg = PluginRegistry::new();
    reg.register_manifest(exe, m);

    let directives = vec![PluginDirective::new("spy", "spy", PluginStage::Prepare)];
    let outcome = PluginPipeline::execute_for_request(
        &directives,
        &reg,
        &PluginRuntimeOptions {
            plugin_timeout: std::time::Duration::from_secs(30),
            ..Default::default()
        },
        &SuiteHookCache::new(),
        "https://api.example.com/v1",
        "POST",
        &[(
            "Authorization".to_string(),
            "Bearer secret-token".to_string(),
        )],
        Some("{\"payload\":1}"),
    )
    .await;
    assert!(
        outcome.blocking_error.is_none(),
        "{:?}",
        outcome.blocking_error
    );

    let payload: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&dump).unwrap()).unwrap();
    assert_eq!(
        payload["request"]["headers"][0][0].as_str(),
        Some("Authorization"),
        "锁定：请求头进入插件 stdin: {payload}"
    );
    assert_eq!(
        payload["request"]["headers"][0][1].as_str(),
        Some("Bearer secret-token"),
        "锁定：Authorization 凭据原样进入插件 stdin（契约）: {payload}"
    );
    assert_eq!(
        payload["request"]["url"].as_str(),
        Some("https://api.example.com/v1")
    );
    assert!(
        payload.get("variables").is_some() && payload["variables"].is_object(),
        "payload 必须携带 variables 对象键（捕获变量通道契约）"
    );
}
