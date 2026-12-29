use rupost::template::run_template;
use std::fs;
use tempfile::TempDir;

#[test]
fn test_template_generation_http() {
    let temp_dir = TempDir::new().unwrap();
    let http_path = temp_dir.path().join("test_llm.http");
    let env_path = temp_dir.path().join(".env.example");

    // 1. 生成 .http 模板
    let res = run_template("llm", Some(http_path.to_str().unwrap()), false, false);
    assert!(res.is_ok());

    // 2. 检查文件是否存在及内容
    assert!(http_path.exists());
    assert!(env_path.exists());

    let http_content = fs::read_to_string(&http_path).unwrap();
    assert!(http_content.contains("# RuPost 大模型 (LLM) 接口测试与联调模板"));
    assert!(http_content.contains("@base_path /v1/chat/completions"));
    assert!(http_content.contains("POST /"));

    let env_content = fs::read_to_string(&env_path).unwrap();
    assert!(env_content.contains("API_KEY="));
}

#[test]
fn test_template_generation_markdown() {
    let temp_dir = TempDir::new().unwrap();
    let md_path = temp_dir.path().join("test_llm.md");
    let env_path = temp_dir.path().join(".env.example");

    // 1. 生成 .md 模板
    let res = run_template("llm", Some(md_path.to_str().unwrap()), false, false);
    assert!(res.is_ok());

    // 2. 检查文件是否存在及内容
    assert!(md_path.exists());
    assert!(env_path.exists());

    let md_content = fs::read_to_string(&md_path).unwrap();
    assert!(md_content.contains("# RuPost 大模型 (LLM) 接口测试与联调模板 (Markdown)"));
    assert!(md_content.contains("```http"));

    let env_content = fs::read_to_string(&env_path).unwrap();
    assert!(env_content.contains("API_KEY="));
}

#[test]
fn test_template_safety_overwrite_protection() {
    let temp_dir = TempDir::new().unwrap();
    let http_path = temp_dir.path().join("existing.http");
    let env_path = temp_dir.path().join(".env.example");

    // 1. 创建空文件模拟已存在
    fs::write(&http_path, "original user content").unwrap();

    // 2. 尝试不带 --force 生成，预期失败
    let res = run_template("llm", Some(http_path.to_str().unwrap()), false, false);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("already exists"));

    // 3. 验证原内容未被覆盖，且没有生成 .env.example
    assert_eq!(
        fs::read_to_string(&http_path).unwrap(),
        "original user content"
    );
    assert!(!env_path.exists());

    // 4. 尝试带 --force 生成，预期成功
    let res_force = run_template("llm", Some(http_path.to_str().unwrap()), true, false);
    assert!(res_force.is_ok());

    // 5. 验证内容被成功覆盖，并且伴随生成了 .env.example
    let new_content = fs::read_to_string(&http_path).unwrap();
    assert!(new_content.contains("# RuPost 大模型 (LLM)"));
    assert!(env_path.exists());
}

#[test]
fn test_template_safety_overwrite_protection_env() {
    let temp_dir = TempDir::new().unwrap();
    let http_path = temp_dir.path().join("existing.http");
    let env_path = temp_dir.path().join(".env.example");

    // 1. 模拟 .env.example 已存在，而 http 文件不存在
    fs::write(&env_path, "original env config").unwrap();

    // 2. 尝试不带 --force 生成，预期失败，因为 .env.example 冲突
    let res = run_template("llm", Some(http_path.to_str().unwrap()), false, false);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("already exists"));

    // 3. 验证两个文件均处于保护状态，未被生成/覆盖
    assert!(!http_path.exists());
    assert_eq!(
        fs::read_to_string(&env_path).unwrap(),
        "original env config"
    );
}

#[test]
fn test_template_auto_create_parent_dir() {
    let temp_dir = TempDir::new().unwrap();
    let nested_http_path = temp_dir.path().join("nested_a/nested_b/template.http");
    let nested_env_path = temp_dir.path().join("nested_a/nested_b/.env.example");

    // 1. 自动生成多级目录模板
    let res = run_template(
        "llm",
        Some(nested_http_path.to_str().unwrap()),
        false,
        false,
    );
    assert!(res.is_ok());

    // 2. 验证多层父级目录及文件是否被正确建立
    assert!(nested_http_path.exists());
    assert!(nested_env_path.exists());
}

#[test]
fn test_template_unsupported_type() {
    let temp_dir = TempDir::new().unwrap();
    let path = temp_dir.path().join("out.http");

    // 1. 传入无效模板名，预期失败
    let res = run_template(
        "invalid_template_type",
        Some(path.to_str().unwrap()),
        false,
        false,
    );
    assert!(res.is_err());
    assert!(
        res.unwrap_err()
            .to_string()
            .contains("Unsupported template type")
    );

    // 2. 验证未生成任何文件
    assert!(!path.exists());
}

#[test]
fn test_template_list_command() {
    let temp_dir = TempDir::new().unwrap();
    let path = temp_dir.path().join("out.http");

    // 1. 触发 list，预期直接返回 ok，且不在指定路径生成任何文件
    let res = run_template("llm", Some(path.to_str().unwrap()), false, true);
    assert!(res.is_ok());
    assert!(!path.exists());
}

// 测试隔离件②（审查批二）：cwd 是进程级全局——本二进制 10 个测试并行，
// cwd 突变与兄弟测试的相对路径解析真竞争，持互斥锁串行
static CWD_MUTATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// cwd RAII 恢复守卫：测试失败路径也保证还原，防污染同二进制后续测试
struct CwdRestore {
    old: std::path::PathBuf,
}

impl Drop for CwdRestore {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.old);
    }
}

#[test]
fn test_default_output_path_resolution() {
    let _cwd_lock = CWD_MUTATION_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let temp_dir = TempDir::new().unwrap();
    let old_dir = std::env::current_dir().unwrap();
    let _cwd_restore = CwdRestore {
        old: old_dir.clone(),
    };
    std::env::set_current_dir(temp_dir.path()).unwrap();

    let res = run_template("config", None, false, false);
    assert!(res.is_ok());
    assert!(temp_dir.path().join("rupost.toml").exists());

    let res_sse = run_template("sse", None, false, false);
    assert!(res_sse.is_ok());
    assert!(temp_dir.path().join("sse_template.http").exists());

    let res_llm = run_template("llm", None, false, false);
    assert!(res_llm.is_ok());
    assert!(temp_dir.path().join("llm_template.http").exists());

    // 清理已生成的 .env.example，防止干扰下一个带有伴生 env 的模板
    let _ = fs::remove_file(temp_dir.path().join(".env.example"));

    let res_spec = run_template("spec", None, false, false);
    assert!(res_spec.is_ok());
    assert!(temp_dir.path().join("spec_template.http").exists());

    // 清理 config 阶段生成的 rupost.toml，防止干扰 smoke 模板的伴生 rupost.toml
    let _ = fs::remove_file(temp_dir.path().join("rupost.toml"));

    let res_smoke = run_template("smoke", None, false, false);
    assert!(res_smoke.is_ok());
    assert!(temp_dir.path().join("smoke_template.http").exists());
    assert!(temp_dir.path().join("rupost.toml").exists());
}

#[test]
fn test_spec_template_generation_markdown_and_env() {
    let temp_dir = TempDir::new().unwrap();
    let spec_path = temp_dir.path().join("api_spec.md");
    let env_path = temp_dir.path().join(".env.example");

    let res = run_template("spec", Some(spec_path.to_str().unwrap()), false, false);
    assert!(res.is_ok());
    assert!(spec_path.exists());
    assert!(env_path.exists());

    let content = fs::read_to_string(&spec_path).unwrap();
    assert!(content.contains("Living API Specification"));
    assert!(content.contains("@mock-when header.X-Role == admin"));
    assert!(content.contains("@mock-default"));

    let env_content = fs::read_to_string(&env_path).unwrap();
    assert!(env_content.contains("base_url="));
    assert!(env_content.contains("auth_token="));
}

/// 生成物不得携带开发者本机 `file://` 路径（会随 `rupost init` 写给用户）。
/// **如何变红**：把 `templates/sse/template.md` 或 `templates/llm/template.md` 的交叉引用改回 `file://`。
#[test]
fn test_generated_init_artifacts_do_not_contain_file_uri() {
    let temp_dir = TempDir::new().unwrap();
    let cases = [
        ("config", "config/rupost.toml"),
        ("smoke", "smoke-http/gate.http"),
        ("smoke", "smoke-md/gate.md"),
        ("sse", "sse-http/sse.http"),
        ("sse", "sse-md/sse.md"),
        ("llm", "llm-http/llm.http"),
        ("llm", "llm-md/llm.md"),
        ("spec", "spec-http/spec.http"),
        ("spec", "spec-md/spec.md"),
    ];

    for (kind, rel) in cases {
        let path = temp_dir.path().join(rel);
        let res = run_template(kind, Some(path.to_str().unwrap()), false, false);
        assert!(res.is_ok(), "init {kind} -> {rel} failed: {res:?}");

        let content = fs::read_to_string(&path).unwrap();
        assert!(
            !content.contains("file://"),
            "generated {kind} artifact {rel} must not contain file://, got:\n{content}"
        );

        let parent = path.parent().unwrap();
        for companion in [".env.example", "rupost.toml"] {
            let companion_path = parent.join(companion);
            if companion_path == path || !companion_path.exists() {
                continue;
            }
            let companion_content = fs::read_to_string(&companion_path).unwrap();
            assert!(
                !companion_content.contains("file://"),
                "generated companion {} must not contain file://, got:\n{companion_content}",
                companion_path.display()
            );
        }
    }
}

#[test]
fn test_config_overwrite_protection() {
    let temp_dir = TempDir::new().unwrap();
    let toml_path = temp_dir.path().join("rupost.toml");
    fs::write(&toml_path, "user config").unwrap();

    // 1. 不带 force，应当报错
    let res = run_template("config", Some(toml_path.to_str().unwrap()), false, false);
    assert!(res.is_err());
    assert_eq!(fs::read_to_string(&toml_path).unwrap(), "user config");

    // 2. 带 force，应当成功覆盖，并发出警告提醒 (只提醒不终止)
    let res_force = run_template("config", Some(toml_path.to_str().unwrap()), true, false);
    assert!(res_force.is_ok());
    assert!(
        fs::read_to_string(&toml_path)
            .unwrap()
            .contains("environments.dev")
    );
}
