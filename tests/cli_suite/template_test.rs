//! CLI integration tests for `rupost init` templates (including `smoke` cold-start template).
use assert_cmd::Command;
use rupost::parser::HttpFileParser;
use rupost::variable::ConfigLoader;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn rupost_cmd(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("rupost").unwrap();
    cmd.env("NO_COLOR", "1").current_dir(dir);
    cmd
}

#[test]
fn test_cli_template_list_includes_smoke() {
    let dir = TempDir::new().unwrap();
    let out = rupost_cmd(dir.path())
        .args(["init", "--list"])
        .output()
        .expect("run rupost init --list");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("smoke"),
        "init --list must list smoke template, got:\n{stdout}"
    );
}

#[test]
fn test_cli_template_smoke_generates_valid_http_and_toml() {
    let dir = TempDir::new().unwrap();
    let out = rupost_cmd(dir.path())
        .args(["init", "smoke"])
        .output()
        .expect("run rupost init smoke");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Next step:"),
        "init smoke stdout must include next-step hint, got:\n{stdout}"
    );
    assert!(
        stdout.contains("127.0.0.1:8080"),
        "init smoke stdout must mention default target, got:\n{stdout}"
    );
    assert!(
        stdout.contains("--var base_url="),
        "init smoke stdout must show --var base_url= override, got:\n{stdout}"
    );

    let http_path = dir.path().join("smoke_template.http");
    let toml_path = dir.path().join("rupost.toml");
    assert!(http_path.exists(), "default smoke_template.http must exist");
    assert!(toml_path.exists(), "accompanying rupost.toml must exist");

    let http_content = fs::read_to_string(&http_path).unwrap();
    assert!(http_content.contains("=="));
    assert!(http_content.contains("!contains"));
    assert!(http_content.contains("!exists"));

    let parsed = HttpFileParser::parse_content(&http_content)
        .expect("generated smoke_template.http must parse cleanly");
    assert!(
        !parsed.requests.is_empty(),
        "generated smoke_template.http must contain at least one request"
    );

    let config = ConfigLoader::load_from_path(&toml_path)
        .expect("generated rupost.toml must be valid VariableConfig");
    assert!(
        !config.environments.is_empty(),
        "generated rupost.toml must contain at least one environment"
    );
}

#[test]
fn test_cli_template_smoke_overwrite_protection_and_force() {
    let dir = TempDir::new().unwrap();
    let http_path = dir.path().join("gate.http");
    let toml_path = dir.path().join("rupost.toml");

    fs::write(&toml_path, "default_env = \"custom\"\n").unwrap();

    let deny = rupost_cmd(dir.path())
        .args(["init", "smoke", "-o", "gate.http"])
        .output()
        .expect("run rupost init smoke without force");
    assert!(
        !deny.status.success(),
        "must fail when rupost.toml already exists"
    );
    let stderr = String::from_utf8_lossy(&deny.stderr);
    assert!(
        stderr.contains("already exists"),
        "expected already exists error, got: {stderr}"
    );
    assert!(!http_path.exists(), "must not write gate.http on conflict");
    assert_eq!(
        fs::read_to_string(&toml_path).unwrap(),
        "default_env = \"custom\"\n"
    );

    let force = rupost_cmd(dir.path())
        .args(["init", "smoke", "-o", "gate.http", "--force"])
        .output()
        .expect("run rupost init smoke --force");
    assert!(
        force.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&force.stderr)
    );
    assert!(http_path.exists());
    let config = ConfigLoader::load_from_path(&toml_path).unwrap();
    assert!(!config.environments.is_empty());
}
