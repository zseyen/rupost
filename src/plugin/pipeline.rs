use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::Mutex;

use serde_json::json;

use super::driver::invoke_plugin;
pub use super::protocol::MAX_PLUGIN_PAYLOAD_BYTES;
use super::protocol::{PluginFailureKind, parse_patch_from_output};
use super::registry::{PluginRegistry, preflight_runtime};
use super::types::{PluginCacheScope, PluginDirective, PluginRuntime, PluginStage};

/// 插件外部子进程默认执行超时 (5 秒硬熔断，`--plugin-timeout` 可覆盖)
pub const DEFAULT_PLUGIN_TIMEOUT_SECS: u64 = 5;

/// 插件降级 / 门禁运行时选项（03-plugin-spi-and-degradation.md §2 唯一权威语义的执行载体）
#[derive(Debug, Clone)]
pub struct PluginRuntimeOptions {
    /// CLI `--allow-missing-plugins`：缺失/失败统一降级为警告跳过
    pub allow_missing_plugins: bool,
    /// CLI `--strict-plugins`：发生任何降级 → 套件整体判失败（CI 门禁）
    pub strict_plugins: bool,
    /// 单次插件调用超时（默认 5s，`--plugin-timeout` 覆盖）
    pub plugin_timeout: Duration,
    /// `--plugin-env KEY=VALUE`：requires_env 声明外的显式放行
    pub plugin_env: Vec<(String, String)>,
}

impl Default for PluginRuntimeOptions {
    fn default() -> Self {
        Self {
            allow_missing_plugins: false,
            strict_plugins: false,
            plugin_timeout: Duration::from_secs(DEFAULT_PLUGIN_TIMEOUT_SECS),
            plugin_env: Vec::new(),
        }
    }
}

/// 单条规格决策（批三-6 #16：三函数族收敛——单条决策唯一，batch 委托之）
fn parse_plugin_env_spec_outcome(spec: &str) -> (Option<(String, String)>, Option<String>) {
    if let Some((key, value)) = spec.split_once('=') {
        let key = key.trim();
        if key.is_empty() {
            return (
                None,
                Some(format!("--plugin-env '{spec}': 变量名为空，变量未生效")),
            );
        }
        (Some((key.to_string(), value.to_string())), None)
    } else {
        let key = spec.trim();
        if key.is_empty() {
            return (None, Some(format!("--plugin-env '{spec}': 缺少参数内容")));
        }
        match std::env::var(key) {
            Ok(val) => (Some((key.to_string(), val)), None),
            Err(_) => (
                None,
                Some(format!(
                    "--plugin-env {key}: 父进程环境变量未设置，变量未传给插件"
                )),
            ),
        }
    }
}

/// 批量解析 `--plugin-env` 参数列表（带告警，走查缺口 #6 家族收尾）：
/// `=VALUE`（空键）与 `KEY`（父进程环境变量缺失）此前经 filter_map 静默丢弃——
/// 用户确信传了凭据，插件实际什么都没拿到。两种形态现各产出一条告警；
/// 调用方（suite_setup / executor_factory / plugin_exec）自行渲染。
pub fn parse_plugin_env_specs_with_warnings(
    specs: &[String],
) -> (Vec<(String, String)>, Vec<String>) {
    let mut values = Vec::new();
    let mut warnings = Vec::new();
    // 告警在构造处即 tracing::warn!（Release CLI 默认 warn 级可见），
    // 返回值仅供需要结构化处理的调用方叠加使用。
    for spec in specs {
        let (value, warning) = parse_plugin_env_spec_outcome(spec);
        if let Some(w) = warning {
            tracing::warn!("{}", w);
            warnings.push(w);
        }
        if let Some(pair) = value {
            values.push(pair);
        }
    }
    (values, warnings)
}

/// 批量解析 `--plugin-env` 参数列表（无告警兼容形态）
pub fn parse_plugin_env_specs(specs: &[String]) -> Vec<(String, String)> {
    parse_plugin_env_specs_with_warnings(specs).0
}

/// suite 级 Hook 结果缓存（03-plugin-spi-and-degradation.md §8.3 `cache_scope=suite`：按插件名 + 阶段 + 参数精确隔离）。
/// 外层使用极短同步锁获取独立槽位，各 `cache_key` 异步单飞隔离，避免阻塞无锁的 `PerRequest` 插件。
#[derive(Debug, Default)]
pub struct SuiteHookCache {
    slots: std::sync::Mutex<
        HashMap<String, std::sync::Arc<tokio::sync::Mutex<Option<super::PluginPatch>>>>,
    >,
}

impl SuiteHookCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 获取指定缓存键的独立单飞槽位（外层锁仅覆盖索引查找，不跨 `.await` 持有）。
    pub fn slot_for(
        &self,
        key: &str,
    ) -> std::sync::Arc<tokio::sync::Mutex<Option<super::PluginPatch>>> {
        let mut map = self.slots.lock().unwrap_or_else(|p| p.into_inner());
        map.entry(key.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(None)))
            .clone()
    }
}

/// 单请求插件管线执行产物
#[derive(Debug, Default, Clone)]
pub struct PluginStageOutcome {
    /// 折叠后的最终 Patch（失败/降级时为 None——请求按 .http 原样外发）
    pub patch: Option<super::PluginPatch>,
    /// 本次是否发生降级（缺失或失败被放行跳过）
    pub degraded: bool,
    /// 插件管道总耗时（微秒，时延隔离）
    pub plugin_duration_us: u64,
    /// 降级/失败告警（终端 + 报告 + 快照三处同文，03-plugin-spi-and-degradation.md §2.1）
    pub warnings: Vec<String>,
    /// 未声明降级旗标时的阻断错误（友好报错 + 搜索路径清单，exit 1 路径）
    pub blocking_error: Option<String>,
}

/// Hook 缓存键：suite 与 request 两种作用域共用（插件名 + 阶段 + 排序参数精确隔离）。
/// **不含请求态维度（headers/body/变量）**——缓存命中复用的是旧请求态算出的 Patch，
/// body 敏感的签名类插件应声明 `none`（适用边界裁决见 [`crate::plugin::types::HookCapability`]）。
fn hook_cache_key(directive: &PluginDirective) -> String {
    let sorted_params: BTreeMap<&str, &str> = directive
        .params
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    json!({
        "plugin": directive.name,
        "stage": directive.stage,
        "params": sorted_params,
    })
    .to_string()
}

/// 仅透传 `--plugin-env` 显式放行的环境变量（03-plugin-spi-and-degradation.md §6.2 最小权限原则：严禁静默读取宿主机 `requires_env`）
fn build_plugin_env_overrides(cli_env: &[(String, String)]) -> Vec<(String, String)> {
    let mut merged: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in cli_env {
        merged.insert(k.clone(), v.clone());
    }
    merged.into_iter().collect()
}

fn build_install_prescription_hint(
    failure: &PluginFailureKind,
    manifest_runtime: Option<&PluginRuntime>,
) -> String {
    match failure {
        PluginFailureKind::DependencyMissing {
            module: Some(m), ..
        } => format!("安装运行时/依赖：缺少模块 '{m}'（见 manifest runtime 声明）"),
        PluginFailureKind::DependencyMissing { module: None, .. } => {
            "安装运行时/依赖（见 manifest runtime 声明）".to_string()
        }
        PluginFailureKind::RuntimeMissing { interpreter, .. } => {
            let mut extras = Vec::new();
            if let Some(rt) = manifest_runtime {
                if let Some(ver) = rt.min_version.as_deref().filter(|v| !v.is_empty()) {
                    extras.push(format!("min_version>={ver}"));
                }
                if !rt.modules.is_empty() {
                    extras.push(format!("modules=[{}]", rt.modules.join(", ")));
                }
            }
            if extras.is_empty() {
                format!("安装运行时/依赖：需要解释器 '{interpreter}'（见 manifest runtime 声明）")
            } else {
                format!(
                    "安装运行时/依赖：需要解释器 '{interpreter}'（{}；见 manifest runtime 声明）",
                    extras.join(", ")
                )
            }
        }
        _ => "安装运行时/依赖（见 manifest runtime 声明）".to_string(),
    }
}

/// 插件不可用/缺失三选一处方统一格式化器（pipeline 运行期与 `plugin list` 诊断共用 SSOT）。
pub struct PrescriptionFormatter;

impl PrescriptionFormatter {
    /// 单行三选一处方（用于 `rupost plugin list` 离线诊断）。
    pub fn format_inline_steps(install_step: &str) -> String {
        format!(
            "① {install_step}  ② 或改用内置宏（如 {{{{$hmac_sha256}}}}）  ③ 或传入 --allow-missing-plugins 显式降级"
        )
    }

    /// 多行三选一处方块（用于执行期阻断与降级现场）。
    pub fn format_multiline_steps(install_hint: &str, auto_degraded: bool) -> String {
        let step3 = if auto_degraded {
            "③ --allow-missing-plugins 显式降级（本次已自动生效）"
        } else {
            "③ --allow-missing-plugins 显式降级"
        };
        format!(
            "处方（三选一）:\n    ① {install_hint}\n    ② 改用内置宏等价能力（如 {{{{$hmac_sha256}}}}，离线闭环）\n    {step3}"
        )
    }

    /// 紧凑三选一处方（用于未安装阻断单行提示）。
    pub fn format_compact_steps() -> &'static str {
        "处方（三选一）：① 安装该插件；② 改用内置宏等价能力；③ --allow-missing-plugins 显式降级"
    }
}

fn format_failure_messages(
    plugin_name: &str,
    failure: &PluginFailureKind,
    manifest_runtime: Option<&PluginRuntime>,
) -> (String, String) {
    match failure {
        PluginFailureKind::RuntimeMissing { .. } | PluginFailureKind::DependencyMissing { .. } => {
            let reason = failure.describe();
            let install_hint = build_install_prescription_hint(failure, manifest_runtime);
            let degraded = format!(
                "插件 '{plugin_name}' 运行环境不满足，已降级跳过（现场数据已记录至快照）\n  原因: {reason}\n  {}",
                PrescriptionFormatter::format_multiline_steps(&install_hint, true)
            );
            let blocking = format!(
                "插件 '{plugin_name}' 运行环境不满足（{}）\n  原因: {reason}\n  {}",
                failure.kind_label(),
                PrescriptionFormatter::format_multiline_steps(&install_hint, false)
            );
            (degraded, blocking)
        }
        _ => {
            let detail = format!("{}: {}", failure.kind_label(), failure.describe());
            let degraded = format!(
                "插件 '{plugin_name}' 失败（{detail}），已降级跳过（现场数据已记录至快照）"
            );
            let blocking = format!("插件 '{plugin_name}' 执行失败（{detail}）");
            (degraded, blocking)
        }
    }
}

fn apply_patch_to_view(
    patch: &super::PluginPatch,
    acc: &mut super::PluginPatch,
    headers: &mut Vec<(String, String)>,
    body: &mut Option<String>,
    vars: &mut serde_json::Map<String, serde_json::Value>,
) {
    patch.apply_to(headers, body);
    for (k, v) in &patch.set_variables {
        vars.insert(k.clone(), serde_json::Value::String(v.clone()));
    }
    acc.merge_with(patch.clone());
}

enum HookInvokeStep {
    Patch(super::PluginPatch),
    Continue,
    Break,
}

/// S4（§11 专项审计，发现 N-A）：插件 stdin 全量携带请求态的披露提示。
/// 信任模型内插件需要请求上下文是设计使然（改写请求的功能前提），但凭据
/// 离开进程边界必须可感知——首次真实 spawn 某插件时告警一行，每进程每插件
/// 仅一次（SuiteHookCache 命中的后续请求不再重复，降级跳过的也不算数）。
/// 脱敏选项经裁决**不做**（见执行手册 S4 预裁决），本提示 + 契约文档是边界。
static DISCLOSURE_NOTIFIED: OnceLock<std::sync::Mutex<HashSet<String>>> = OnceLock::new();

/// 去重判定（独立纯函数，便于单测锁定"每插件仅首用一次"）
fn should_emit_disclosure_notice(plugin: &str, notified: &mut HashSet<String>) -> bool {
    notified.insert(plugin.to_string())
}

fn emit_disclosure_notice_once(plugin: &str) {
    let set = DISCLOSURE_NOTIFIED.get_or_init(|| std::sync::Mutex::new(HashSet::new()));
    let mut guard = match set.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if should_emit_disclosure_notice(plugin, &mut guard) {
        tracing::warn!(
            "插件 '{plugin}' 可读取完整请求头（含凭据）与捕获变量——隐私边界见 doc/architecture/features/plugin_and_extensibility.md"
        );
    }
}

/// 插件生命周期管线调度器 (Pipeline Dispatcher)
#[derive(Debug, Clone, Default)]
pub struct PluginPipeline;

impl PluginPipeline {
    /// 对声明的插件注解集合执行确定性排序仲裁（03-plugin-spi-and-degradation.md §5.2 唯一权威）：
    /// 1. 严格依据生命周期阶段不可逆流升序 (Prepare -> Transform -> Sign)；
    /// 2. 同阶段内 100% 保留 `.http` 文件书写声明行序（稳定排序）。
    pub fn sort_directives(directives: &mut [PluginDirective]) {
        directives.sort_by_key(|d| d.stage);
    }

    /// 提取属于指定生命周期阶段的指令切片
    pub fn filter_by_stage(
        directives: &[PluginDirective],
        stage: PluginStage,
    ) -> Vec<&PluginDirective> {
        directives.iter().filter(|d| d.stage == stage).collect()
    }

    /// 对单请求执行完整插件管线（03-plugin-spi-and-degradation.md §5.1 阶段串联传递 + §2 统一降级语义）。
    #[allow(clippy::too_many_arguments)]
    pub async fn execute_for_request(
        directives: &[PluginDirective],
        registry: &PluginRegistry,
        options: &PluginRuntimeOptions,
        suite_cache: &SuiteHookCache,
        resolved_url: &str,
        resolved_method: &str,
        resolved_headers: &[(String, String)],
        resolved_body: Option<&str>,
    ) -> PluginStageOutcome {
        let mut outcome = PluginStageOutcome::default();
        let mut ordered = directives.to_vec();
        Self::sort_directives(&mut ordered);

        let mut acc = super::PluginPatch::default();
        let mut current_headers = resolved_headers.to_vec();
        let mut current_body = resolved_body.map(str::to_string);
        let mut current_vars = serde_json::Map::new();
        // 请求局部 Hook 结果备忘录（03-plugin-spi-and-degradation.md §3.1 `cache_scope=request`：同一请求内同指令复用，
        // 跨请求绝不复用——套件级复用专属 suite 作用域）。
        // `None` = 降级哨兵：同请求内同一失败指令不重试、不重复告警（审查 D1/D5 收口）。
        let mut request_cache: HashMap<String, Option<super::PluginPatch>> = HashMap::new();

        for directive in &ordered {
            let Some((exe_path, hook)) = registry
                .find_hook_for_stage(&directive.name, directive.stage)
                .or_else(|| {
                    (directive.directive == "plugin")
                        .then(|| registry.find_hook(&directive.name))
                        .flatten()
                })
            else {
                let degraded_msg = format!(
                    "插件 '{}' 未安装，已降级跳过（现场数据已记录至快照）。搜索路径: $PATH 各目录、~/.rupost/plugins、./.rupost/plugins（需 --allow-project-plugins）",
                    directive.name
                );
                let block_msg = format!(
                    "插件 '{}' 未安装。搜索路径: $PATH 各目录、~/.rupost/plugins、./.rupost/plugins（需 --allow-project-plugins）。{}",
                    directive.name,
                    PrescriptionFormatter::format_compact_steps()
                );
                if Self::gate_degradation(
                    &mut outcome,
                    directive,
                    options,
                    &degraded_msg,
                    &block_msg,
                ) {
                    break;
                }
                continue;
            };

            let manifest_runtime = registry.runtime_for_executable(exe_path);
            if let Err((interpreter, searched_dirs)) =
                preflight_runtime(manifest_runtime, std::env::var_os("PATH").as_deref())
            {
                let failure = PluginFailureKind::RuntimeMissing {
                    interpreter,
                    detail: format!("解释器未找到（PATH 搜索 {searched_dirs} 个目录）"),
                };
                let (degraded_msg, block_msg) =
                    format_failure_messages(&directive.name, &failure, manifest_runtime);
                if Self::gate_degradation(
                    &mut outcome,
                    directive,
                    options,
                    &degraded_msg,
                    &block_msg,
                ) {
                    break;
                }
                continue;
            }

            match hook.cache_scope {
                PluginCacheScope::Suite => {
                    // D6 裁决（审查收口）：失败降级不写套件缓存槽——后续请求按各自现场
                    // 重试（自愈语义：临时性故障如网关抖动可在下一请求恢复），代价是
                    // 持续故障时每请求各记一条降级告警（属各请求现场的如实记录，非缺陷）。
                    let cache_key = hook_cache_key(directive);
                    let slot = suite_cache.slot_for(&cache_key);
                    let mut guard = slot.lock().await;
                    if let Some(cached) = guard.as_ref() {
                        apply_patch_to_view(
                            cached,
                            &mut acc,
                            &mut current_headers,
                            &mut current_body,
                            &mut current_vars,
                        );
                        continue;
                    }
                    match Self::invoke_hook_once(
                        directive,
                        exe_path,
                        manifest_runtime,
                        options,
                        &mut outcome,
                        resolved_url,
                        resolved_method,
                        &current_headers,
                        current_body.as_deref(),
                        &current_vars,
                    )
                    .await
                    {
                        HookInvokeStep::Patch(patch) => {
                            *guard = Some(patch.clone());
                            apply_patch_to_view(
                                &patch,
                                &mut acc,
                                &mut current_headers,
                                &mut current_body,
                                &mut current_vars,
                            );
                        }
                        HookInvokeStep::Continue => continue,
                        HookInvokeStep::Break => break,
                    }
                }
                PluginCacheScope::Request => {
                    let cache_key = hook_cache_key(directive);
                    match request_cache.get(&cache_key) {
                        // 降级哨兵命中：同请求内已判定失败，不重试、不重复告警
                        Some(None) => continue,
                        Some(Some(cached)) => {
                            apply_patch_to_view(
                                cached,
                                &mut acc,
                                &mut current_headers,
                                &mut current_body,
                                &mut current_vars,
                            );
                            continue;
                        }
                        None => {}
                    }
                    match Self::invoke_hook_once(
                        directive,
                        exe_path,
                        manifest_runtime,
                        options,
                        &mut outcome,
                        resolved_url,
                        resolved_method,
                        &current_headers,
                        current_body.as_deref(),
                        &current_vars,
                    )
                    .await
                    {
                        HookInvokeStep::Patch(patch) => {
                            request_cache.insert(cache_key, Some(patch.clone()));
                            apply_patch_to_view(
                                &patch,
                                &mut acc,
                                &mut current_headers,
                                &mut current_body,
                                &mut current_vars,
                            );
                        }
                        // 降级放行：写入哨兵，同请求内后续同指令直接跳过（D1/D5）
                        HookInvokeStep::Continue => {
                            request_cache.insert(cache_key, None);
                            continue;
                        }
                        HookInvokeStep::Break => break,
                    }
                }
                PluginCacheScope::None => {
                    match Self::invoke_hook_once(
                        directive,
                        exe_path,
                        manifest_runtime,
                        options,
                        &mut outcome,
                        resolved_url,
                        resolved_method,
                        &current_headers,
                        current_body.as_deref(),
                        &current_vars,
                    )
                    .await
                    {
                        HookInvokeStep::Patch(patch) => {
                            apply_patch_to_view(
                                &patch,
                                &mut acc,
                                &mut current_headers,
                                &mut current_body,
                                &mut current_vars,
                            );
                        }
                        HookInvokeStep::Continue => continue,
                        HookInvokeStep::Break => break,
                    }
                }
            }
        }

        if outcome.blocking_error.is_none() {
            outcome.patch = Some(acc);
        } else {
            // 阻断时保留已成功插件的 patch.warnings 现场（审查 D4 收口：绝不静默丢弃）
            let mut acc = acc;
            outcome.warnings.append(&mut acc.warnings);
            outcome.patch = None;
        }
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    async fn invoke_hook_once(
        directive: &PluginDirective,
        exe_path: &std::path::Path,
        manifest_runtime: Option<&PluginRuntime>,
        options: &PluginRuntimeOptions,
        outcome: &mut PluginStageOutcome,
        resolved_url: &str,
        resolved_method: &str,
        current_headers: &[(String, String)],
        current_body: Option<&str>,
        current_vars: &serde_json::Map<String, serde_json::Value>,
    ) -> HookInvokeStep {
        // 批三-2（审查漏项 3）：params 序列化经 BTreeMap 归一 key 顺序——
        // std HashMap 迭代序随进程随机，同输入产生不同 IPC 字节，违反
        // 执行期确定性；hook_cache_key 已是 BTreeMap，此处理应对齐
        let sorted_params: BTreeMap<&str, &str> = directive
            .params
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let payload = json!({
            "protocol_version": "1.0",
            "stage": directive.stage,
            "plugin": directive.name,
            "request": {
                "method": resolved_method,
                "url": resolved_url,
                "headers": current_headers,
                "body": current_body,
            },
            "variables": current_vars,
            "params": sorted_params,
        })
        .to_string();

        // S4：凭据离开进程边界的可感知性——首次真实 spawn 前披露一次
        emit_disclosure_notice_once(&directive.name);

        let env_overrides = build_plugin_env_overrides(&options.plugin_env);
        let invocation =
            match invoke_plugin(exe_path, &payload, options.plugin_timeout, &env_overrides).await {
                Ok(inv) => inv,
                Err(e) => {
                    let degraded_msg =
                        format!("插件 '{}' 启动失败：{e}，已降级跳过", directive.name);
                    let block_msg = format!("插件 '{}' 启动失败：{e}", directive.name);
                    return if Self::gate_degradation(
                        outcome,
                        directive,
                        options,
                        &degraded_msg,
                        &block_msg,
                    ) {
                        HookInvokeStep::Break
                    } else {
                        HookInvokeStep::Continue
                    };
                }
            };

        outcome.plugin_duration_us += invocation.duration_us;
        // C-2 + P1-6（review）：stderr 摘要仅在**任一失败形态**入 warnings——
        // failure 在下方 parse 后才最终确定，故先解析再推送（"exit 0 + 非法输出"
        // 形态的 stderr 诊断不再被丢弃）；成功路径的话唠日志不污染 warnings
        let failure = if let Some(failure) = invocation.failure {
            Some(failure)
        } else if let Some(output) = invocation.output {
            match parse_patch_from_output(&output) {
                Ok(patch) => return HookInvokeStep::Patch(patch),
                Err(err) => Some(err),
            }
        } else {
            return HookInvokeStep::Continue;
        };
        if !invocation.stderr_tail.is_empty() {
            let tail: String = invocation
                .stderr_tail
                .chars()
                .rev()
                .take(16 * 1024)
                .collect();
            outcome.warnings.push(format!(
                "插件 '{}' stderr 摘要: {}",
                directive.name,
                tail.chars().rev().collect::<String>()
            ));
        }

        if let Some(failure) = failure {
            let (degraded_msg, block_msg) =
                format_failure_messages(&directive.name, &failure, manifest_runtime);
            return if Self::gate_degradation(outcome, directive, options, &degraded_msg, &block_msg)
            {
                HookInvokeStep::Break
            } else {
                HookInvokeStep::Continue
            };
        }
        HookInvokeStep::Continue
    }

    /// 统一降级门（03-plugin-spi-and-degradation.md §2.1）：返回 `true` 表示必须阻断并中止后续管线。
    fn gate_degradation(
        outcome: &mut PluginStageOutcome,
        directive: &PluginDirective,
        options: &PluginRuntimeOptions,
        degraded_message: &str,
        blocking_message: &str,
    ) -> bool {
        if directive.optional || options.allow_missing_plugins {
            outcome.degraded = true;
            outcome.warnings.push(degraded_message.to_string());
            false
        } else {
            outcome.blocking_error = Some(blocking_message.to_string());
            outcome.patch = None;
            true
        }
    }
}

#[cfg(test)]
mod tests {

    /// S4：披露提示去重——每插件仅首用一次（第二个插件独立计数）
    #[test]
    fn test_disclosure_notice_dedup_per_plugin() {
        let mut set = HashSet::new();
        assert!(super::should_emit_disclosure_notice("a", &mut set));
        assert!(!super::should_emit_disclosure_notice("a", &mut set));
        assert!(super::should_emit_disclosure_notice("b", &mut set));
        assert!(!super::should_emit_disclosure_notice("b", &mut set));
    }

    /// 批三-2（审查漏项 3）：IPC payload 的 params key 顺序确定性——
    /// 同一键集无论以何种插入顺序进入 HashMap，序列化字节必须一致。
    #[test]
    fn test_hook_payload_params_key_order_deterministic() {
        // 注意：payload 由 invoke_hook_once 内联构建，此处复刻其排序归一逻辑
        // 锁定"HashMap → BTreeMap"这一行为本身
        let mut h1 = std::collections::HashMap::new();
        h1.insert("alpha", "1");
        h1.insert("beta", "2");
        h1.insert("gamma", "3");
        let mut h2 = std::collections::HashMap::new();
        h2.insert("gamma", "3");
        h2.insert("alpha", "1");
        h2.insert("beta", "2");

        let norm = |m: &std::collections::HashMap<&str, &str>| {
            let sorted: std::collections::BTreeMap<_, _> =
                m.iter().map(|(k, v)| (*k, *v)).collect();
            serde_json::json!({ "params": sorted }).to_string()
        };
        assert_eq!(norm(&h1), norm(&h2), "同键集必须产出相同 IPC 字节");
    }
    use super::*;
    use crate::plugin::PluginPatch;

    #[test]
    fn test_sort_directives_stage_invariance_and_declaration_fifo() {
        let mut directives = vec![
            PluginDirective::new("sign", "aws-sigv4", PluginStage::Sign),
            PluginDirective::new("auth", "oauth2-token", PluginStage::Prepare),
            PluginDirective::new("transform", "aes-encrypt", PluginStage::Transform),
            PluginDirective::new("auth", "api-key", PluginStage::Prepare),
        ];

        PluginPipeline::sort_directives(&mut directives);

        let names: Vec<&str> = directives.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["oauth2-token", "api-key", "aes-encrypt", "aws-sigv4"]
        );
    }

    #[test]
    fn test_patch_merge_folding() {
        let mut p1 = PluginPatch {
            extra_headers: vec![("Authorization".to_string(), "Bearer token123".to_string())],
            remove_headers: vec![],
            mutated_body: None,
            set_variables: HashMap::from([("TOKEN".to_string(), "token123".to_string())]),
            warnings: vec!["Warn 1".to_string()],
        };
        let p2 = PluginPatch {
            extra_headers: vec![("X-Signature".to_string(), "sig_abc".to_string())],
            remove_headers: vec![],
            mutated_body: Some(r#"{"encrypted": true}"#.to_string()),
            set_variables: HashMap::new(),
            warnings: vec!["Warn 2".to_string()],
        };
        p1.merge_with(p2);
        assert_eq!(p1.extra_headers.len(), 2);
        assert_eq!(p1.mutated_body.as_deref(), Some(r#"{"encrypted": true}"#));
        assert_eq!(p1.set_variables.get("TOKEN").unwrap(), "token123");
        assert_eq!(p1.warnings, vec!["Warn 1", "Warn 2"]);
    }

    #[test]
    fn test_prescription_formatter_variants() {
        let inline = PrescriptionFormatter::format_inline_steps("pip install foo");
        assert!(inline.contains("① pip install foo"));
        assert!(inline.contains("②"));
        assert!(inline.contains("③"));
        assert!(inline.contains("--allow-missing-plugins"));

        let multi_default = PrescriptionFormatter::format_multiline_steps("安装插件", false);
        assert!(multi_default.contains("① 安装插件"));
        assert!(multi_default.contains("③ --allow-missing-plugins 显式降级"));
        assert!(!multi_default.contains("本次已自动生效"));

        let multi_auto = PrescriptionFormatter::format_multiline_steps("安装插件", true);
        assert!(multi_auto.contains("本次已自动生效"));

        let compact = PrescriptionFormatter::format_compact_steps();
        assert!(compact.contains("处方（三选一）"));
        assert!(compact.contains("--allow-missing-plugins"));
    }
}
