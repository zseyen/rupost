pub trait TemplateStrategy {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn http_content(&self) -> &'static str;
    fn markdown_content(&self) -> &'static str;
    fn env_content(&self) -> Option<&'static str>;
    fn config_content(&self) -> Option<&'static str> {
        None
    }
    /// 生成模板后打印给用户的极简下一步提示（默认无）。
    fn next_step_hint(&self, _output_path: &str) -> Option<String> {
        None
    }
}

pub struct ConfigTemplate;

impl TemplateStrategy for ConfigTemplate {
    fn name(&self) -> &'static str {
        "config"
    }

    fn description(&self) -> &'static str {
        "Initialize default rupost.toml configuration"
    }

    fn http_content(&self) -> &'static str {
        include_str!("../../templates/config/rupost.toml")
    }

    fn markdown_content(&self) -> &'static str {
        include_str!("../../templates/config/rupost.toml")
    }

    fn env_content(&self) -> Option<&'static str> {
        None
    }
}

pub struct SseTemplate;

impl TemplateStrategy for SseTemplate {
    fn name(&self) -> &'static str {
        "sse"
    }

    fn description(&self) -> &'static str {
        "Server-Sent Events generic testing template"
    }

    fn http_content(&self) -> &'static str {
        include_str!("../../templates/sse/template.http")
    }

    fn markdown_content(&self) -> &'static str {
        include_str!("../../templates/sse/template.md")
    }

    fn env_content(&self) -> Option<&'static str> {
        None
    }
}

pub struct LlmTemplate;

impl TemplateStrategy for LlmTemplate {
    fn name(&self) -> &'static str {
        "llm"
    }

    fn description(&self) -> &'static str {
        "Large Language Model (LLM) stream testing template"
    }

    fn http_content(&self) -> &'static str {
        include_str!("../../templates/llm/template.http")
    }

    fn markdown_content(&self) -> &'static str {
        include_str!("../../templates/llm/template.md")
    }

    fn env_content(&self) -> Option<&'static str> {
        Some(include_str!("../../templates/llm/env.example"))
    }
}

pub struct SpecTemplate;

impl TemplateStrategy for SpecTemplate {
    fn name(&self) -> &'static str {
        "spec"
    }

    fn description(&self) -> &'static str {
        "Living API specification and dual-role contract testing template"
    }

    fn http_content(&self) -> &'static str {
        include_str!("../../templates/spec/template.http")
    }

    fn markdown_content(&self) -> &'static str {
        include_str!("../../templates/spec/template.md")
    }

    fn env_content(&self) -> Option<&'static str> {
        Some(include_str!("../../templates/spec/env.example"))
    }
}

pub struct SmokeTemplate;

impl TemplateStrategy for SmokeTemplate {
    fn name(&self) -> &'static str {
        "smoke"
    }

    fn description(&self) -> &'static str {
        "Minimal post-deploy smoke gate (.http + rupost.toml with ==, !contains, !exists)"
    }

    fn http_content(&self) -> &'static str {
        include_str!("../../templates/smoke/template.http")
    }

    fn markdown_content(&self) -> &'static str {
        include_str!("../../templates/smoke/template.md")
    }

    fn env_content(&self) -> Option<&'static str> {
        None
    }

    fn config_content(&self) -> Option<&'static str> {
        Some(include_str!("../../templates/smoke/rupost.toml"))
    }

    fn next_step_hint(&self, output_path: &str) -> Option<String> {
        Some(format!(
            "Next step:\n  Default target in rupost.toml is http://127.0.0.1:8080/health (override if no local server is running).\n  Run: rupost t {output_path} --var base_url=https://api.example.com --strict-vars --no-history"
        ))
    }
}
