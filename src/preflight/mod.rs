//! M1 C2-2（04 §Stage 3 / R6）：部署预检 `src/preflight/`。
//!
//! 职责：现场部署前一次性校验「必检变量 / 变量正则 / 文件 SHA-256 / HTTP+TCP
//! 探活（TLS 有效性经 rustls 握手门隐式覆盖）」，产出 [`PreflightReport`]。
//! 三值退出码契约：全绿 exit 0；任一不满足或配置错误 exit 2
//! （[`crate::RupostError::PreflightFailed`] / ParseError 同流）。
//!
//! DRY 归口：变量合并复用 `ConfigLoader::load_context_with_var_specs`
//! （environments < .env 基座），`--site-file` 与 `--var` 按优先级在此之上叠加
//! （F-10：`--var` > `--site-file` > `.env` > `[environments]`）；`--var` 解析
//! 复用 W22 SSOT [`crate::variable::parse_var_specs`]；rupost.toml `[preflight]`
//! 段经 `ConfigLoader` 既有 `load_toml_document` 单点读取。

use crate::RupostError;
use crate::security::redact::{
    RedactionPolicy, is_sensitive_key, redact_explicit_secrets, redact_url,
};
use crate::variable::types::VariableContext;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::TcpStream;
use std::time::Duration;

/// 单次探活缺省超时
pub const DEFAULT_PROBE_TIMEOUT_MS: u64 = 3_000;

// ---------- 配置面（rupost.toml [preflight] 段） ----------

#[derive(Debug, Default, Deserialize)]
pub struct PreflightSectionToml {
    #[serde(default)]
    pub required_vars: Vec<String>,
    #[serde(default)]
    pub var_patterns: BTreeMap<String, String>,
    #[serde(default)]
    pub env: BTreeMap<String, PreflightEnvScopeToml>,
    #[serde(default)]
    pub files: Vec<PreflightFileToml>,
    #[serde(default)]
    pub endpoints: Vec<PreflightEndpointToml>,
}

/// `[preflight.env.<name>]`：按 `-e <env>` 追加（同键覆盖全局）的检查项
#[derive(Debug, Default, Deserialize)]
pub struct PreflightEnvScopeToml {
    #[serde(default)]
    pub required_vars: Vec<String>,
    #[serde(default)]
    pub var_patterns: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct PreflightFileToml {
    pub path: String,
    pub sha256: String,
}

/// 探活目标二选一：`url`（HTTP，2xx 即绿，rustls 握手同时充当证书有效性门）
/// 或 `host`+`port`（TCP connect_timeout）
#[derive(Debug, Clone, Deserialize)]
pub struct PreflightEndpointToml {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

/// rupost.toml 包装（只取 [preflight] 段；其余段不反序列化）
#[derive(Debug, Deserialize)]
struct PreflightTomlDocument {
    #[serde(default)]
    preflight: Option<PreflightSectionToml>,
}

// ---------- 报告面 ----------

#[derive(Debug, Clone, Serialize)]
pub struct PreflightItem {
    pub kind: &'static str,
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct PreflightReport {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    pub items: Vec<PreflightItem>,
}

impl PreflightReport {
    /// stdout 纯 JSON（诊断日志走 stderr——与 rupost 其它 JSON 出口同一纪律）
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{\"ok\":false}".to_string())
    }

    /// terminal 渲染：每检查项一行；绿行 OK / 红行 FAIL + 处方 detail
    pub fn render_terminal(&self) -> String {
        let mut out = String::new();
        for it in &self.items {
            let mark = if it.ok { "OK " } else { "FAIL" };
            out.push_str(&format!("[{mark}] {}: {}\n", it.name, it.detail));
        }
        let failed = self.items.iter().filter(|i| !i.ok).count();
        if self.ok {
            out.push_str(&format!(
                "[preflight] 全部就绪（{} 项检查）\n",
                self.items.len()
            ));
        } else {
            out.push_str(&format!(
                "[preflight] 未就绪：{failed} 项不满足（exit 2）——修正上方清单后重跑\n"
            ));
        }
        out
    }
}

/// CLI 参数面（库内持有——AGENTS §6 高阶控制下沉）
#[derive(Debug, Clone, Default)]
pub struct PreflightOptions {
    pub env: Option<String>,
    pub site_file: Option<String>,
    pub var_specs: Vec<String>,
    pub env_file: Option<String>,
    pub format: String,
    /// M1-0（N-1/W18 语义同流）：配置发现基点——`t --preflight` 传套件目录
    /// （套件相邻上溯优先于 cwd 链）；`rupost preflight` 独立命令保持 cwd 语义。
    pub config_base: Option<std::path::PathBuf>,
}

// ---------- 纯函数（单测锁定） ----------

/// F-10 方案 C：在上下文键里找「仅大小写不同」的近似键（确定性取排序首键）
pub fn find_case_variant(missing: &str, keys: &[String]) -> Option<String> {
    let mut hit: Vec<&String> = keys
        .iter()
        .filter(|k| k.eq_ignore_ascii_case(missing) && k.as_str() != missing)
        .collect();
    hit.sort();
    hit.into_iter().next().cloned()
}

/// 合并叠加（优先级低 → 高）：environments/.env 基座 → site-file → CLI --var
fn overlay_variables(
    base: &mut VariableContext,
    site_file: Option<&str>,
    var_specs: &[String],
) -> Result<(), RupostError> {
    if let Some(site) = site_file {
        let pairs = crate::variable::EnvFileParser::parse_file(site)
            .map_err(|e| RupostError::ParseError(format!("--site-file 读取失败: {e}")))?;
        for (k, v) in pairs {
            base.insert(&k, &v);
        }
    }
    for (k, v) in crate::variable::parse_var_specs(var_specs) {
        base.insert(&k, &v);
    }
    Ok(())
}

/// 检查项作用域合并：全局 + `-e` 命名的 env 段（同键 env 覆盖全局）
fn scope_for(
    section: &PreflightSectionToml,
    env: Option<&str>,
) -> (Vec<String>, BTreeMap<String, String>) {
    let mut required = section.required_vars.clone();
    let mut patterns = section.var_patterns.clone();
    if let Some(scope) = env.and_then(|name| section.env.get(name)) {
        required.extend(scope.required_vars.iter().cloned());
        for (k, v) in &scope.var_patterns {
            patterns.insert(k.clone(), v.clone());
        }
    }
    (required, patterns)
}

/// 解析预检文件路径：绝对路径原样；相对路径相对 `toml_dir`（发现到的 rupost.toml 父目录）
fn resolve_preflight_file_path(
    item_path: &str,
    toml_dir: Option<&std::path::Path>,
) -> std::path::PathBuf {
    let p = std::path::Path::new(item_path);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(dir) = toml_dir {
        dir.join(p)
    } else {
        p.to_path_buf()
    }
}

/// 文件 SHA-256 校验（相对路径相对 toml 目录，见 [`resolve_preflight_file_path`]）
fn check_file(
    item_path: &str,
    expected: &str,
    toml_dir: Option<&std::path::Path>,
) -> PreflightItem {
    let fail = |detail: String| PreflightItem {
        kind: "file",
        name: item_path.to_string(),
        ok: false,
        detail,
    };
    let resolved = resolve_preflight_file_path(item_path, toml_dir);
    let bytes = match std::fs::read(&resolved) {
        Ok(b) => b,
        Err(e) => return fail(format!("文件缺失或不可读: {e}")),
    };
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(&bytes);
    let actual = format!("{:x}", h.finalize());
    let expected = expected.trim();
    if actual.eq_ignore_ascii_case(expected) {
        PreflightItem {
            kind: "file",
            name: item_path.to_string(),
            ok: true,
            detail: format!("SHA-256 匹配（{}）", &actual[..16.min(actual.len())]),
        }
    } else {
        fail(format!(
            "SHA-256 不匹配（期望 {}…，实际 {}…）",
            &expected[..16.min(expected.len())],
            &actual[..16.min(actual.len())]
        ))
    }
}

/// 从变量上下文收集敏感键对应的原值（按值掩码清单，供失败 detail 出口复用）
fn collect_context_secrets(ctx: &VariableContext) -> Vec<String> {
    ctx.variables()
        .iter()
        .filter(|(k, _)| is_sensitive_key(k))
        .map(|(_, v)| v.clone())
        .collect()
}

/// 预检失败 detail 出口 SSOT：自由文本 Secrets Masker + 上下文敏感值按值擦除
fn mask_preflight_detail(text: &str, secrets: &[String]) -> String {
    redact_explicit_secrets(
        &RedactionPolicy::builtin().mask_free_text_and_secrets(text),
        secrets,
    )
}

/// 变量正则不符时的「实际值」展示：敏感键整体 `[REDACTED]`，
/// 否则走策略版断言值脱敏（URL + 内联凭据/JWT + PII），再叠加上下文按值擦除
fn mask_var_pattern_actual(name: &str, value: &str, secrets: &[String]) -> String {
    let shown = RedactionPolicy::builtin()
        .redact_assertion_value(name, Some(value))
        .unwrap_or_else(|| "[REDACTED]".to_string());
    redact_explicit_secrets(&shown, secrets)
}

/// 渲染探活目标中的模板变量（`{{base_url}}` 等），若仍含未解析占位符则直接报错阻断
fn render_endpoint_with_context(
    ep: &PreflightEndpointToml,
    ctx: &VariableContext,
) -> crate::Result<PreflightEndpointToml> {
    let secrets = collect_context_secrets(ctx);
    let mut out = ep.clone();
    if let Some(raw_url) = &ep.url {
        let rendered = crate::variable::VariableResolver::substitute(raw_url, ctx);
        if rendered.contains("{{") && rendered.contains("}}") {
            // 失败出口：已展开片段可能含 token query——走 redact_url + 按值掩码
            let safe = mask_preflight_detail(&redact_url(&rendered), &secrets);
            return Err(RupostError::PreflightFailed(format!(
                "探活 URL 含未解析变量: {safe}"
            )));
        }
        out.url = Some(rendered);
    }
    if let Some(raw_host) = &ep.host {
        let rendered = crate::variable::VariableResolver::substitute(raw_host, ctx);
        if rendered.contains("{{") && rendered.contains("}}") {
            let safe = mask_preflight_detail(&rendered, &secrets);
            return Err(RupostError::PreflightFailed(format!(
                "探活主机名含未解析变量: {safe}"
            )));
        }
        out.host = Some(rendered);
    }
    Ok(out)
}

/// 探活执行：url → HTTP GET（2xx 绿；TLS 失败/过期由 rustls 握手门统一判红）；
/// host+port → TCP connect_timeout。返回 (ok, detail)。
pub fn probe_endpoint(ep: &PreflightEndpointToml) -> (bool, String) {
    let timeout = Duration::from_millis(ep.timeout_ms.unwrap_or(DEFAULT_PROBE_TIMEOUT_MS));
    if let Some(url) = &ep.url {
        // reqwest::blocking 内含私有 tokio runtime——在 #[tokio::main] 工作线程上
        // 构建/丢弃会触发 blocking/shutdown panic；挪到普通 OS 线程执行（create/
        // use/drop 全程不进运行时线程）
        let url = url.clone();
        let http = std::thread::spawn(move || -> (bool, String) {
            let client = match reqwest::blocking::Client::builder()
                .timeout(timeout)
                .build()
            {
                Ok(c) => c,
                Err(e) => return (false, format!("HTTP 客户端构建失败: {e}")),
            };
            match client.get(url).send() {
                Ok(resp) => {
                    let sc = resp.status().as_u16();
                    if (200..300).contains(&sc) {
                        (true, format!("HTTP {sc}"))
                    } else {
                        (false, format!("HTTP {sc}（期望 2xx）"))
                    }
                }
                Err(e) => {
                    // reqwest 错误串常内嵌完整 URL（含 query token）——出口必过 Secrets Masker
                    let raw = format!(
                        "HTTP 探活失败（含 TLS 握手门：证书无效/过期同样判红）: {e}"
                    );
                    (
                        false,
                        RedactionPolicy::builtin().mask_free_text_and_secrets(&raw),
                    )
                }
            }
        });
        match http.join() {
            Ok(r) => r,
            Err(_) => (false, "探活线程异常终止".to_string()),
        }
    } else if let (Some(host), Some(port)) = (&ep.host, &ep.port) {
        let addr = match to_socket_addrs_first(&format!("{host}:{port}")) {
            Ok(a) => a,
            Err(e) => return (false, format!("地址解析失败: {e}")),
        };
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(_) => (true, format!("TCP {}:{} 可达", host, port)),
            Err(e) => (false, format!("TCP {}:{} 不可达: {e}", host, port)),
        }
    } else {
        (
            false,
            "配置错误：endpoints 须给 url 或 host+port".to_string(),
        )
    }
}

/// `host:port` 首个解析地址（独立小函数便于单测注入语义）
fn to_socket_addrs_first(host_port: &str) -> std::io::Result<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    host_port
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "解析结果为空"))
}

// ---------- 高阶入口 ----------

/// 加载 rupost.toml [preflight] 段（缺失 → None；畸形 → ParseError）。
/// 同时返回 toml 父目录，供 `[preflight].files` 相对路径解析（与 cwd 解耦）。
/// `base` 为配置发现基点（M1-0：套件相邻上溯优先于 cwd 链，与变量/[logs] 同语义）
pub fn load_section_with_base(
    base: Option<&std::path::Path>,
) -> Result<(Option<PreflightSectionToml>, Option<std::path::PathBuf>), RupostError> {
    let path = match crate::variable::ConfigLoader::find_config_path_with_base(base) {
        Some(p) => p,
        None => return Ok((None, None)),
    };
    let toml_dir = path.parent().map(|p| p.to_path_buf());
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| RupostError::ParseError(format!("rupost.toml 读取失败: {e}")))?;
    let doc: PreflightTomlDocument = toml::from_str(&raw)
        .map_err(|e| RupostError::ParseError(format!("rupost.toml [preflight] 段解析失败: {e}")))?;
    Ok((doc.preflight, toml_dir))
}

/// 预检执行（库内高阶入口）：一次性全量检查，不短路——清单完整性优先
pub fn run_preflight(opts: &PreflightOptions) -> Result<PreflightReport, RupostError> {
    let (section, toml_dir) = load_section_with_base(opts.config_base.as_deref())?;
    let Some(section) = section else {
        // 未配置预检 = 无检查项 → 就绪（W09 配置错误场景走解析失败分支）
        return Ok(PreflightReport {
            ok: true,
            env: opts.env.clone(),
            items: Vec::new(),
        });
    };

    // 合并变量上下文：environments/.env 基座 → site-file → CLI --var
    // （M1-0：基点同贯穿变量面，套件相邻 [environments] 压过祖先/ cwd 链）
    let (mut ctx, _warnings) = crate::variable::ConfigLoader::load_context_with_var_specs_base(
        opts.env.as_deref(),
        &[],
        opts.env_file.as_deref(),
        opts.config_base.as_deref(),
    );
    overlay_variables(&mut ctx, opts.site_file.as_deref(), &opts.var_specs)?;
    let keys: Vec<String> = ctx.variables().keys().cloned().collect();
    let secrets = collect_context_secrets(&ctx);

    let (required, patterns) = scope_for(&section, opts.env.as_deref());
    let mut items = Vec::new();

    // 1. 必检变量（含 F-10 大小写诊断）
    for name in &required {
        match ctx.get(name) {
            Some(v) if !v.is_empty() => items.push(PreflightItem {
                kind: "required_var",
                name: name.clone(),
                ok: true,
                detail: "已就绪".to_string(),
            }),
            _ => {
                let hint = match find_case_variant(name, &keys) {
                    Some(near) => {
                        format!("缺失（提示：检测到同名大小写变体 {near:?}，请统一大小写）")
                    }
                    None => "缺失（请用 --var / --site-file / [environments] 提供）".to_string(),
                };
                items.push(PreflightItem {
                    kind: "required_var",
                    name: name.clone(),
                    ok: false,
                    detail: hint,
                });
            }
        }
    }

    // 2. 变量正则（缺变量同样判红——detail 区分于正则不符；失败不回显明文原值）
    for (name, pattern) in &patterns {
        let engine = regex::Regex::new(pattern).map_err(|e| {
            RupostError::ParseError(format!("[preflight.var_patterns] {name} 非法正则: {e}"))
        })?;
        match ctx.get(name) {
            Some(v) if engine.is_match(v.as_str()) => items.push(PreflightItem {
                kind: "var_pattern",
                name: name.clone(),
                ok: true,
                detail: "格式匹配".to_string(),
            }),
            Some(v) => {
                let shown = mask_var_pattern_actual(name, v.as_str(), &secrets);
                items.push(PreflightItem {
                    kind: "var_pattern",
                    name: name.clone(),
                    ok: false,
                    detail: format!("格式不符（期望 /{pattern}/，实际 {shown:?}）"),
                });
            }
            None => items.push(PreflightItem {
                kind: "var_pattern",
                name: name.clone(),
                ok: false,
                detail: "变量缺失，无法校验格式".to_string(),
            }),
        }
    }

    // 3. 文件 SHA-256（相对路径相对 toml 目录）
    for f in &section.files {
        items.push(check_file(&f.path, &f.sha256, toml_dir.as_deref()));
    }

    // 4. 探活（HTTP / TCP；先渲染 {{var}} 再探活，一次性全跑；失败 detail 再过按值掩码）
    for ep in &section.endpoints {
        let (ok, detail) = match render_endpoint_with_context(ep, &ctx) {
            Ok(rendered) => probe_endpoint(&rendered),
            Err(err) => (false, err.to_string()),
        };
        let detail = if ok {
            detail
        } else {
            mask_preflight_detail(&detail, &secrets)
        };
        items.push(PreflightItem {
            kind: "endpoint",
            name: ep.name.clone(),
            ok,
            detail,
        });
    }

    let ok = items.iter().all(|i| i.ok);
    Ok(PreflightReport {
        ok,
        env: opts.env.clone(),
        items,
    })
}

/// CLI 执行体：渲染 + 三值退出码裁决（0 绿 / 2 红；配置错以 Err 上浮 exit 2）
pub fn run_cli(opts: &PreflightOptions) -> Result<i32, RupostError> {
    match opts.format.as_str() {
        "terminal" | "json" => {}
        other => {
            return Err(RupostError::ParseError(format!(
                "--format 非法值 {other:?}（允许 terminal|json，N7 同流）"
            )));
        }
    }
    let report = run_preflight(opts)?;
    if opts.format == "json" {
        println!("{}", report.to_json());
    } else {
        print!("{}", report.render_terminal());
    }
    if report.ok { Ok(0) } else { Ok(2) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F-10 大小写近似键表：命中唯一变体 / 多变体取排序首键 / 精确同名不算变体 / 无变体 None
    #[test]
    fn case_variant_table() {
        let keys = vec!["DEVICE_SN".to_string(), "Site_ID".to_string()];
        assert_eq!(
            find_case_variant("device_sn", &keys),
            Some("DEVICE_SN".to_string())
        );
        assert_eq!(
            find_case_variant("site_id", &keys),
            Some("Site_ID".to_string()),
            "仅大小写不同即变体"
        );
        assert_eq!(find_case_variant("ghost", &keys), None);

        // 精确同名存在时不算变体（变体只在「缺失键」语境下寻找）
        let exact = vec!["site_id".to_string()];
        assert_eq!(find_case_variant("site_id", &exact), None);

        // 多变体取排序首键（确定性）：exact "a" 被排除，"A"/"TOKEN" 级变体参与
        let multi = vec!["Token".to_string(), "TOKEN".to_string(), "x".to_string()];
        assert_eq!(
            find_case_variant("token", &multi),
            Some("TOKEN".to_string()),
            "ASCII 排序大写在前，取首键保证确定性"
        );
    }

    /// 叠加优先级：base < site < cli（F-10 三层互证）
    #[test]
    fn overlay_precedence() {
        let mut ctx = VariableContext::new();
        ctx.insert("token", "from-env");
        overlay_variables(&mut ctx, None, &["token=from-cli".to_string()]).unwrap();
        assert_eq!(ctx.get("token").as_deref(), Some("from-cli"));

        let dir = tempfile::tempdir().unwrap();
        let site = dir.path().join("site.env");
        std::fs::write(&site, "token=from-site\nextra=1\n").unwrap();
        let mut ctx = VariableContext::new();
        ctx.insert("token", "from-env");
        overlay_variables(&mut ctx, Some(site.to_str().unwrap()), &[]).unwrap();
        assert_eq!(ctx.get("token").as_deref(), Some("from-site"));
        assert_eq!(ctx.get("extra").as_deref(), Some("1"));

        // cli 压过 site
        overlay_variables(&mut ctx, None, &["token=from-cli".to_string()]).unwrap();
        assert_eq!(ctx.get("token").as_deref(), Some("from-cli"));
    }

    /// 作用域合并：env 段追加必检 + 同键 pattern 覆盖全局
    #[test]
    fn scope_merge_table() {
        let doc: PreflightTomlDocument = toml::from_str(
            r#"
[preflight]
required_vars = ["a"]
[preflight.var_patterns]
a = "^1$"
[preflight.env.site]
required_vars = ["b"]
[preflight.env.site.var_patterns]
a = "^2$"
"#,
        )
        .unwrap();
        let section = doc.preflight.expect("[preflight] 段应可解析");
        let (required, patterns) = scope_for(&section, Some("site"));
        assert!(required.contains(&"a".to_string()) && required.contains(&"b".to_string()));
        assert_eq!(patterns.get("a").map(String::as_str), Some("^2$"));

        let (required, patterns) = scope_for(&section, None);
        assert_eq!(required, vec!["a".to_string()]);
        assert_eq!(patterns.get("a").map(String::as_str), Some("^1$"));
    }

    /// 文件 SHA-256：匹配 / 不匹配 / 缺失 / trim 短期望不 panic / 相对 toml_dir
    #[test]
    fn file_check_table() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("fw.bin");
        std::fs::write(&f, b"payload").unwrap();
        let good = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(b"payload");
            format!("{:x}", h.finalize())
        };
        assert!(check_file(f.to_str().unwrap(), &good, None).ok);
        let bad = check_file(f.to_str().unwrap(), &"0".repeat(64), None);
        assert!(!bad.ok);
        assert!(bad.detail.contains("SHA-256 不匹配"), "{}", bad.detail);
        let missing = check_file("/nonexistent/nope.bin", &good, None);
        assert!(!missing.ok);
        assert!(missing.detail.contains("缺失"), "{}", missing.detail);

        // B5：trim 后短于 16 的期望串不得 panic
        let short = check_file(f.to_str().unwrap(), "   abc   ", None);
        assert!(!short.ok);
        assert!(short.detail.contains("SHA-256 不匹配"), "{}", short.detail);
        assert!(short.detail.contains("abc"), "{}", short.detail);

        // B4：相对路径相对 toml_dir，而非进程 cwd
        let rel = check_file("fw.bin", &good, Some(dir.path()));
        assert!(rel.ok, "相对 toml_dir 应命中: {}", rel.detail);
        let wrong_base = tempfile::tempdir().unwrap();
        let miss_rel = check_file("fw.bin", &good, Some(wrong_base.path()));
        assert!(!miss_rel.ok, "错误基点必须判红");
    }

    /// TCP 探活二态：临时监听口绿 / 关闭口红（离线安全）
    #[test]
    fn tcp_probe_two_states() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let ep = PreflightEndpointToml {
            name: "t".into(),
            url: None,
            host: Some("127.0.0.1".into()),
            port: Some(port),
            timeout_ms: Some(500),
        };
        let (ok, detail) = probe_endpoint(&ep);
        assert!(ok, "{detail}");

        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = closed.local_addr().unwrap().port();
        drop(closed);
        let ep = PreflightEndpointToml {
            port: Some(dead),
            ..ep
        };
        let (ok, detail) = probe_endpoint(&ep);
        assert!(!ok, "关闭口必须判红: {detail}");
    }

    /// 报告渲染：terminal 双态 + JSON 形状（stdout 纯 JSON 契约）
    #[test]
    fn report_render_table() {
        let report = PreflightReport {
            ok: false,
            env: Some("site".into()),
            items: vec![
                PreflightItem {
                    kind: "required_var",
                    name: "device_sn".into(),
                    ok: false,
                    detail: "缺失".into(),
                },
                PreflightItem {
                    kind: "endpoint",
                    name: "api".into(),
                    ok: true,
                    detail: "HTTP 200".into(),
                },
            ],
        };
        let t = report.render_terminal();
        assert!(t.contains("[FAIL] device_sn"));
        assert!(t.contains("[OK ] api"));
        assert!(t.contains("exit 2"));

        let json = report.to_json();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["ok"], serde_json::Value::Bool(false));
        assert_eq!(v["items"].as_array().unwrap().len(), 2);
        assert_eq!(v["items"][0]["kind"], "required_var");
        assert_eq!(v["env"], "site");
    }

    /// run_cli 格式白名单（N7 同流）：非法 --format → ParseError
    #[test]
    fn format_whitelist() {
        let err = run_cli(&PreflightOptions {
            format: "yaml".into(),
            ..Default::default()
        })
        .unwrap_err();
        assert!(matches!(err, RupostError::ParseError(_)), "{err}");
        assert!(err.to_string().contains("terminal|json"));
    }

    /// 探活 URL 模板变量渲染：已提供变量正常展开；缺失变量显式阻断
    #[test]
    fn endpoint_url_renders_context_variables() {
        let mut ctx = VariableContext::new();
        ctx.insert("base_url", "http://127.0.0.1:18080");
        let ep = PreflightEndpointToml {
            name: "target-health".into(),
            url: Some("{{base_url}}/healthz".into()),
            host: None,
            port: None,
            timeout_ms: Some(3000),
        };
        let rendered = render_endpoint_with_context(&ep, &ctx).unwrap();
        assert_eq!(
            rendered.url.as_deref(),
            Some("http://127.0.0.1:18080/healthz")
        );

        let empty_ctx = VariableContext::new();
        let err = render_endpoint_with_context(&ep, &empty_ctx).unwrap_err();
        assert!(err.to_string().contains("未解析变量"), "{err}");
    }

    /// 失败 detail 脱敏契约（安全审计 MEDIUM）：
    /// 敏感键原值 / query token / 内联形态不得进入 terminal、JSON、PreflightFailed 拼接面
    #[test]
    fn failure_detail_never_echoes_secrets_table() {
        let secret = "super-secret-token-ns-live";
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.signature_pad_pad_pad";

        // 1) 敏感键变量名 → 实际值整体 [REDACTED]
        let shown = mask_var_pattern_actual("api_token", secret, &[secret.to_string()]);
        assert_eq!(shown, "[REDACTED]");
        assert!(!shown.contains(secret));

        // 2) 非敏感键但值含 JWT 形态 → 自由文本 Secrets Masker 擦除
        let shown = mask_var_pattern_actual("device_sn", jwt, &[]);
        assert!(
            !shown.contains(jwt),
            "JWT 形态不得原样回显: {shown}"
        );
        assert!(
            shown.contains("[REDACTED]") || shown.contains("***"),
            "应留下掩码痕迹: {shown}"
        );

        // 3) 探活 URL 未解析错误：已展开的 token query 必须脱敏
        let mut ctx = VariableContext::new();
        ctx.insert("api_token", secret);
        let ep = PreflightEndpointToml {
            name: "health".into(),
            url: Some("https://api.example.com/h?api_token={{api_token}}&x={{missing}}".into()),
            host: None,
            port: None,
            timeout_ms: Some(500),
        };
        let err = render_endpoint_with_context(&ep, &ctx).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("未解析变量"), "{msg}");
        assert!(
            !msg.contains(secret),
            "未解析探活 URL 错误不得含 token 原值: {msg}"
        );

        // 4) mask_preflight_detail：reqwest 风格错误串内嵌 URL query 必须擦除
        let raw = format!(
            "HTTP 探活失败（含 TLS 握手门：证书无效/过期同样判红）: error sending request for url (https://api.example.com/h?api_key={secret}): connection refused"
        );
        let masked = mask_preflight_detail(&raw, &[secret.to_string()]);
        assert!(
            !masked.contains(secret),
            "探活失败 detail 不得含 query 原值: {masked}"
        );
        assert!(
            masked.contains("[REDACTED]") || masked.contains("%5BREDACTED%5D"),
            "应留下 URL/值掩码痕迹: {masked}"
        );
    }
}
