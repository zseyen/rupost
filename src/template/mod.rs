pub mod strategy;

use crate::{Result, RupostError};
use colored::Colorize;
use std::fs;
use std::path::Path;
use strategy::{
    ConfigTemplate, LlmTemplate, SmokeTemplate, SpecTemplate, SseTemplate, TemplateStrategy,
};

/// 获取所有可用的模板策略列表
pub fn get_templates() -> Vec<Box<dyn TemplateStrategy>> {
    vec![
        Box::new(ConfigTemplate),
        Box::new(SmokeTemplate),
        Box::new(SseTemplate),
        Box::new(LlmTemplate),
        Box::new(SpecTemplate),
    ]
}

/// 执行模板生成命令的机制层主逻辑
pub fn run_template(r#type: &str, output: Option<&str>, force: bool, list: bool) -> Result<()> {
    let templates = get_templates();

    // 1. 处理 --list 选项
    if list || r#type == "list" {
        println!("Available templates for initialization:");
        for t in templates {
            println!("  - {:<10} : {}", t.name(), t.description());
        }
        return Ok(());
    }

    // 2. 匹配具体模板策略
    let strategy = templates
        .into_iter()
        .find(|t| t.name() == r#type)
        .ok_or_else(|| {
            RupostError::Other(format!(
                "Unsupported template type '{}'. Use 'rupost init --list' to view available templates.",
                r#type
            ))
        })?;

    // 3. 计算默认输出文件名
    let resolved_output = match output {
        Some(path) => path.to_string(),
        None => {
            if strategy.name() == "config" {
                "rupost.toml".to_string()
            } else {
                format!("{}_template.http", strategy.name())
            }
        }
    };

    let http_path = Path::new(&resolved_output);
    let parent_dir = http_path.parent().unwrap_or_else(|| Path::new(""));
    let mut companions = Vec::new();
    if let Some(env_content) = strategy.env_content() {
        let env_path = parent_dir.join(".env.example");
        if env_path != http_path {
            companions.push((env_path, env_content));
        }
    }
    if let Some(config_content) = strategy.config_content() {
        let config_path = parent_dir.join("rupost.toml");
        if config_path != http_path {
            companions.push((config_path, config_content));
        }
    }

    // 4. 安全覆盖预检（全目标一致检查：任一冲突且未传 --force 则整体拒绝，不留半截文件）
    check_overwrite(http_path, &resolved_output, force)?;
    for (path, _) in &companions {
        check_overwrite(path, &path.display().to_string(), force)?;
    }

    // 5. 自动创建父级目录（如果存在父目录且尚未创建）
    if !parent_dir.as_os_str().is_empty() && !parent_dir.exists() {
        fs::create_dir_all(parent_dir)?;
    }

    // 6. 根据文件扩展名选取模板内容
    let ext = http_path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let is_markdown = ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown");

    let template_content = if is_markdown {
        strategy.markdown_content()
    } else {
        strategy.http_content()
    };

    // 7. 执行物理写入
    fs::write(http_path, template_content)?;
    println!(
        "Successfully initialized {}: {}",
        strategy.name(),
        resolved_output
    );

    for (path, content) in companions {
        fs::write(&path, content)?;
        println!("Generated accompanying config file: {}", path.display());
    }

    if let Some(hint) = strategy.next_step_hint(&resolved_output) {
        println!("\n{hint}");
    }

    Ok(())
}

fn check_overwrite(path: &Path, display_path: &str, force: bool) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if force {
        println!(
            "{} Warning: File already exists: {}. Overwriting due to --force.",
            "[!]".bold().yellow(),
            display_path
        );
        return Ok(());
    }
    Err(RupostError::Other(format!(
        "File already exists: {}. Use --force to overwrite.",
        display_path
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_template_smoke_registered_in_list() {
        let templates = get_templates();
        assert!(
            templates.iter().any(|t| t.name() == "smoke"),
            "smoke template must be registered in get_templates()"
        );
    }

    #[test]
    fn test_template_smoke_generates_http_and_valid_toml() {
        let dir = TempDir::new().unwrap();
        let http_path = dir.path().join("smoke_probe.http");
        let toml_path = dir.path().join("rupost.toml");

        run_template("smoke", Some(http_path.to_str().unwrap()), false, false)
            .expect("smoke template generation should succeed");

        assert!(http_path.exists(), "smoke .http must be created");
        assert!(
            toml_path.exists(),
            "accompanying rupost.toml must be created"
        );

        let http_content = fs::read_to_string(&http_path).unwrap();
        assert!(http_content.contains("=="), "must include == assertion");
        assert!(
            http_content.contains("!contains"),
            "must include !contains assertion"
        );
        assert!(
            http_content.contains("!exists"),
            "must include !exists assertion"
        );

        let toml_content = fs::read_to_string(&toml_path).unwrap();
        let parsed: toml::Value =
            toml::from_str(&toml_content).expect("generated rupost.toml must be valid TOML");
        assert!(
            parsed.get("environments").is_some(),
            "rupost.toml must define [environments.*]"
        );
    }

    #[test]
    fn test_template_smoke_overwrite_protection() {
        let dir = TempDir::new().unwrap();
        let http_path = dir.path().join("smoke_probe.http");
        let toml_path = dir.path().join("rupost.toml");

        fs::write(&toml_path, "# existing user config\n").unwrap();

        let err = run_template("smoke", Some(http_path.to_str().unwrap()), false, false)
            .expect_err("must refuse overwriting existing rupost.toml without --force");
        assert!(err.to_string().contains("already exists"));
        assert!(!http_path.exists(), "must not create .http on conflict");
        assert_eq!(
            fs::read_to_string(&toml_path).unwrap(),
            "# existing user config\n"
        );

        run_template("smoke", Some(http_path.to_str().unwrap()), true, false)
            .expect("smoke template with --force should overwrite");
        assert!(http_path.exists());
        assert!(
            fs::read_to_string(&toml_path)
                .unwrap()
                .contains("environments")
        );
    }

    #[test]
    fn test_template_next_step_hint_contract() {
        let smoke_hint = SmokeTemplate
            .next_step_hint("smoke_template.http")
            .expect("smoke template must provide next-step hint");
        assert!(smoke_hint.contains("Next step:"), "{smoke_hint}");
        assert!(smoke_hint.contains("127.0.0.1:8080"), "{smoke_hint}");
        assert!(smoke_hint.contains("--var base_url="), "{smoke_hint}");
        assert!(smoke_hint.contains("smoke_template.http"), "{smoke_hint}");
        assert!(
            ConfigTemplate.next_step_hint("rupost.toml").is_none(),
            "config template should not emit smoke next-step hint"
        );
    }
}
