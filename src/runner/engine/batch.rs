use super::parallel::ParallelScheduler;
use crate::Result;
use crate::parser::ParsedFile;
use crate::parser::ParsedRequest;
use crate::parser::types::SeedKind;
use crate::runner::executor::TestExecutor;
use crate::runner::path::display_path;
use crate::runner::types::ExecutionPhase;
use crate::runner::types::TestResult;
use crate::variable::VariableContext;
use crate::variable::resolver::VariableResolver;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// F-06 ensure 探活：GET + 继承 seed 身份字段（headers / timeout / plugins），不继承 seed/captures
pub(crate) fn build_ensure_probe(
    req: &ParsedRequest,
    probe_url: &Option<String>,
) -> ParsedRequest {
    let mut metadata = crate::parser::RequestMetadata::default();
    metadata.timeout = req.metadata.timeout;
    metadata.plugins = req.metadata.plugins.clone();
    ParsedRequest {
        method: Some("GET".to_string()),
        url: probe_url.clone().unwrap_or_else(|| req.url.clone()),
        headers: req.headers.clone(),
        body: None,
        metadata,
        line_number: req.line_number,
        base_path: req.base_path.clone(),
        redacted_var_hints: req.redacted_var_hints.clone(),
    }
}

/// fail-fast 未启动文件：按请求表合成完整结果形状（seed 实值 + 其余 skipped）
fn synthesize_unstarted_file_results(
    path: &Path,
    parsed: &ParsedFile,
    seed_results: &HashMap<(PathBuf, usize), TestResult>,
) -> Vec<TestResult> {
    let mut list = Vec::new();
    for (pos, req) in parsed.requests.iter().enumerate() {
        let n = pos + 1;
        if let Some(sr) = seed_results.get(&(path.to_path_buf(), n)) {
            list.push(sr.clone());
            continue;
        }
        let name = req.name().map(|s| s.to_string());
        let method = req.method_or_default().to_string();
        let mut r = TestResult::skipped(n, name, method, req.url.clone());
        r.phase = ExecutionPhase::of(&req.metadata);
        r.warnings
            .push("主阶段未启动（fail-fast）".to_string());
        list.push(r);
    }
    list
}

/// Stage1 seed 结果并入主阶段报告：已有完整列表则原位替换；缺失/空列表则合成完整形状
fn merge_seed_results_into_report(
    results: &mut Vec<(PathBuf, Vec<TestResult>)>,
    seed_results: &HashMap<(PathBuf, usize), TestResult>,
    file_shapes: &HashMap<PathBuf, ParsedFile>,
) {
    let seed_paths: HashSet<PathBuf> = seed_results.keys().map(|(p, _)| p.clone()).collect();
    for path in seed_paths {
        let needs_synth = match results.iter().find(|(p, _)| p == &path) {
            None => true,
            Some((_, fr)) if fr.is_empty() => true,
            Some(_) => false,
        };
        if needs_synth {
            if let Some(parsed) = file_shapes.get(&path) {
                let list = synthesize_unstarted_file_results(&path, parsed, seed_results);
                if let Some((_, fr)) = results.iter_mut().find(|(p, _)| p == &path) {
                    *fr = list;
                } else {
                    results.push((path, list));
                }
            }
            continue;
        }
        if let Some((_, file_results)) = results.iter_mut().find(|(p, _)| p == &path) {
            for ((_, n), result) in seed_results.iter().filter(|((p, _), _)| p == &path) {
                match file_results.iter_mut().find(|r| r.request_number == *n) {
                    Some(slot) => *slot = result.clone(),
                    None => file_results.push(result.clone()),
                }
            }
        }
    }
}

/// 批量执行运行模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchMode {
    /// 顺序串行执行
    Serial,
    /// 拓扑并行执行
    Parallel,
}

/// 批量测试运行请求参数防腐层
pub struct BatchRunRequest<'a> {
    /// 解析排好序的文件路径列表
    pub execution_order: Vec<PathBuf>,
    /// 节点的依赖映射图
    pub dependencies: HashMap<PathBuf, Vec<PathBuf>>,
    /// 所有的解析文件数据
    pub files_map: HashMap<PathBuf, ParsedFile>,
    /// 变量上下文引用
    pub context: &'a mut VariableContext,
    /// 执行模式
    pub mode: BatchMode,
    /// 并行时的并发度
    pub concurrency: usize,
    /// 失败时是否立刻中断
    pub fail_fast: bool,
    /// M1 C2-3：Stage 1（Seed Barrier）编排模式（--seed-only / --skip-seed）
    pub seed_stage: SeedStage,
    /// M1 C2-3：Stage 1 过滤——@name 含该子串的 seed 才执行（None = 全部）
    pub seed_filter: Option<String>,
    /// M1 C2-3（W20）：预演模式——渲染脱敏预览，0 外发
    pub dry_run: bool,
}

/// M1 C2-3：Stage 1（Seed Barrier）编排模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeedStage {
    /// 缺省：执行全部非 skip 的 @seed 后进主测试
    #[default]
    Run,
    /// `--seed-only`：仅 Stage 1，主测试与 teardown 不执行
    Only,
    /// `--skip-seed`：整段跳过（seed 占位 skipped 保留，teardown 照常）
    Skip,
}

/// 批量测试执行器
pub struct BatchExecutor {
    executor: TestExecutor,
}

impl BatchExecutor {
    /// 创建批量执行器
    pub fn new(executor: TestExecutor) -> Self {
        Self { executor }
    }

    /// M1 C2-3 Stage 1（Seed Barrier）：按文件拓扑序 + 文件内序**串行**执行全部
    /// 非 skip 的 `@seed`。返回 (seed 结果表, 是否有 seed 失败)。
    ///
    /// 语义（02-architecture-and-tech-choices.md §3.2）：Site 执行前预渲染严检未解析变量（命中 `SeedInputError`
    /// → exit 2、0 外发，F-07）；Secret 的 @capture 产物名经 sensitive_keys 进
    /// 既有脱敏机器（F-22 挂点：值面由 own_credential_values / 形态规则 / 键
    /// 覆盖通道掩码）；ensure 先探测（2xx 跳写 / 404 写入 / 其余判失败，F-06）；
    /// 任一 seed 失败熔断主测试（teardown 清理权保留）；--seed-filter 按 @name
    /// 子串过滤；--dry-run 渲染脱敏预览（0 外发）。屏障先于主阶段派发——seed
    /// 产物与 Cookie 会话对主 worker 即「冻结初始快照」。
    async fn run_seed_barrier(
        &self,
        request: &mut BatchRunRequest<'_>,
    ) -> Result<(HashMap<(PathBuf, usize), TestResult>, bool)> {
        let mut seed_results: HashMap<(PathBuf, usize), TestResult> = HashMap::new();
        let mut seed_failed = false;
        'seed_barrier: for path in &request.execution_order {
            let Some(parsed_file) = request.files_map.get(path) else {
                continue;
            };
            for (pos, req) in parsed_file.requests.iter().enumerate() {
                let n = pos + 1;
                if req.metadata.seed.is_none() || req.metadata.skip {
                    continue;
                }
                if let Some(filter) = &request.seed_filter
                    && !req
                        .name()
                        .is_some_and(|name| name.contains(filter.as_str()))
                {
                    continue;
                }
                let kind = req.metadata.seed.clone().unwrap_or(SeedKind::Env);
                // 预渲染检（P1-9 同流）：渲染副本检残留——Site 命中即拦（F-07）
                let mut rendered = req.clone();
                VariableResolver::resolve_parsed_request(&mut rendered, request.context);
                let unresolved = VariableResolver::placeholder_names(&rendered);
                if matches!(kind, SeedKind::Site) && !unresolved.is_empty() {
                    // 未发出任何请求 → Err 冒泡 exit 2（不产业务报告/复现包）
                    return Err(crate::RupostError::SeedInputError(format!(
                        "@seed site 缺少变量（请用 --var / --site-file / [environments] 提供）: {}",
                        unresolved.join(", ")
                    )));
                }
                let name = req.name().map(|s| s.to_string());
                let method = req.method_or_default().to_string();
                let result = if request.dry_run {
                    // W20：渲染脱敏预演，0 外发
                    let preview_url = crate::security::redact::mask_inline_secrets(&rendered.url);
                    let mut r = TestResult::skipped(n, name, method, preview_url);
                    r.phase = ExecutionPhase::Seed;
                    r.warnings.push("[dry-run] 预演（0 外发）".to_string());
                    r
                } else {
                    // F-06 ensure 探测：PUT/PATCH 缺省同 URL GET；2xx 跳写 /
                    // 404 写入 / 其余状态码判 seed 失败
                    if let SeedKind::Ensure { probe_url } = &kind {
                        let probe = build_ensure_probe(req, probe_url);
                        let pr = self
                            .executor
                            .execute_one(
                                probe,
                                n,
                                &mut *request.context,
                                Some(path.to_string_lossy().to_string()),
                            )
                            .await;
                        let probe_status = pr.status;
                        if probe_status.is_some_and(|s| (200..300).contains(&s)) {
                            let mut r = pr;
                            r.phase = ExecutionPhase::Seed;
                            r.warnings.push(format!(
                                "ensure 探测 {probe_status:?} → 已就绪（2xx），跳过写入"
                            ));
                            seed_results.insert((path.clone(), n), r);
                            continue;
                        }
                        if probe_status != Some(404) {
                            let mut r = pr;
                            r.phase = ExecutionPhase::Seed;
                            r.error = r
                                .error
                                .or_else(|| Some("ensure 探测失败（非 2xx/404）".to_string()));
                            seed_results.insert((path.clone(), n), r);
                            seed_failed = true;
                            break 'seed_barrier;
                        }
                        // 404 → 资源不存在，落到写入
                    }
                    // seed 本体：执行**原始克隆**（execute_one 内单次渲染——与
                    // 主阶段/teardown 同语义；rendered 仅用于上文预检与 dry-run
                    // 预览，杜绝变量值含字面 `{{…}}` 时的深度 2 替换分叉）。
                    // captures 进上下文——屏障先于主阶段派发即冻结广播。
                    let mut r = self
                        .executor
                        .execute_one(
                            req.clone(),
                            n,
                            &mut *request.context,
                            Some(path.to_string_lossy().to_string()),
                        )
                        .await;
                    r.phase = ExecutionPhase::Seed;
                    if matches!(kind, SeedKind::Secret) {
                        let names: Vec<String> = req
                            .metadata
                            .captures
                            .iter()
                            .map(|c| c.name.clone())
                            .collect();
                        r.warnings.push(format!(
                            "@seed secret：{} 个捕获产物纳入脱敏集",
                            names.len()
                        ));
                        r.sensitive_keys.extend(names);
                    }
                    if !r.success {
                        seed_failed = true;
                    }
                    r
                };
                seed_results.insert((path.clone(), n), result);
                if seed_failed {
                    break 'seed_barrier;
                }
            }
        }
        Ok((seed_results, seed_failed))
    }

    /// 执行批处理测试
    pub async fn execute_batch(
        &self,
        mut request: BatchRunRequest<'_>,
    ) -> Result<Vec<(PathBuf, Vec<TestResult>)>> {
        let mut results = Vec::new();

        // M3：@teardown 切分必须在派发之前完成（并行分支 files_map 会 move 进
        // scheduler，Finally 阶段拿不到数据——评审 P0 修订）。
        // teardowns: 每文件 (原始序号, 请求) 列表，按执行序排列；
        // 已被 skip 标记（@skip / --only 未选中）的 teardown 豁免抽取。
        let mut teardowns_map: HashMap<PathBuf, Vec<(usize, ParsedRequest)>> = HashMap::new();
        // 只记录不抽取：teardown 请求保留在 files_map 中，常规阶段由 executor 产出
        // 原序号占位 skipped（execute_all_streaming 的 is_teardown 跳过），
        // Finally 阶段原位替换——编号契约零破坏（P0-2）
        for (path, parsed_file) in request.files_map.iter() {
            for (pos, req) in parsed_file.requests.iter().enumerate() {
                let original_number = pos + 1;
                if req.metadata.is_teardown && !req.metadata.skip {
                    teardowns_map
                        .entry(path.clone())
                        .or_default()
                        .push((original_number, req.clone()));
                }
            }
        }
        let mut parallel_cookie_state: Option<serde_json::Value> = None;
        let mut parallel_started_files: Option<Vec<PathBuf>> = None;
        let mut serial_started: Vec<PathBuf> = Vec::new();
        // 主阶段会 move/remove files_map——保留形状供 fail-fast 补插合成完整报告
        let file_shapes = request.files_map.clone();

        // ───── M1 C2-3 Stage 1：Seed Barrier（串行）─────
        // 语义（02-architecture-and-tech-choices.md §3.2）：按文件拓扑序 + 文件内序串行执行全部非 skip 的 @seed；
        // Site 执行前预渲染严检未解析变量（命中 SeedInputError → exit 2，0 外发，
        // F-07）；Secret 的 @capture 产物名经 sensitive_keys 进既有脱敏机器（F-22
        // 挂点：值面由 own_credential_values / 形态规则 / 键覆盖通道掩码）；ensure
        // 先探测（2xx 跳写 / 404 写入 / 其余判失败，F-06）；任一 seed 失败熔断主
        // 测试（teardown 清理权保留）；--seed-only 仅 Stage 1；--skip-seed 跳过；
        // --dry-run 渲染脱敏预览（0 外发）。
        let mut seed_results: HashMap<(PathBuf, usize), TestResult> = HashMap::new();
        let mut seed_failed = false;
        let seed_only = request.seed_stage == SeedStage::Only;
        if request.seed_stage != SeedStage::Skip {
            let (barrier_results, barrier_failed) = self.run_seed_barrier(&mut request).await?;
            seed_results = barrier_results;
            seed_failed = barrier_failed;
        }

        // ───── 主阶段派发（seed 失败 / --seed-only / --dry-run 时挂起合成）─────
        let suspend_main = seed_only || seed_failed || request.dry_run;
        if suspend_main {
            // 合成完整报告形状的占位结果（0 业务外发）
            for path in &request.execution_order {
                let Some(parsed_file) = request.files_map.get(path) else {
                    continue;
                };
                let mut list = Vec::new();
                for (pos, req) in parsed_file.requests.iter().enumerate() {
                    let n = pos + 1;
                    if let Some(sr) = seed_results.get(&(path.clone(), n)) {
                        list.push(sr.clone());
                        continue;
                    }
                    let name = req.name().map(|s| s.to_string());
                    let method = req.method_or_default().to_string();
                    let mut r = TestResult::skipped(n, name, method, req.url.clone());
                    r.phase = ExecutionPhase::of(&req.metadata);
                    if request.dry_run {
                        r.warnings.push("[dry-run] 预演（0 外发）".to_string());
                    } else if seed_only {
                        r.warnings.push("--seed-only：本请求未执行".to_string());
                    } else if seed_failed && r.phase == ExecutionPhase::Main {
                        r.warnings.push("前置 @seed 失败，主测试熔断".to_string());
                    }
                    list.push(r);
                }
                results.push((path.clone(), list));
            }
        } else {
            match request.mode {
                BatchMode::Parallel => {
                    // 02 §3.2：Seed Cookie Store 冻结为并行 worker 初始快照
                    let initial_cookie = self.executor.export_cookie_state()?;
                    let scheduler = ParallelScheduler::new(
                        &self.executor,
                        request.execution_order.clone(),
                        request.dependencies,
                        request.files_map,
                        request.context,
                        request.concurrency,
                        request.fail_fast,
                    )
                    .with_initial_cookie(initial_cookie);
                    let out = scheduler.run().await?;
                    results = out.results;
                    parallel_started_files = Some(out.started_files);
                    parallel_cookie_state = out.final_cookie_state;
                }
                BatchMode::Serial => {
                    'outer: for file_path in &request.execution_order {
                        if let Some(parsed_file) = request.files_map.remove(file_path) {
                            serial_started.push(file_path.clone());
                            let res = match self
                                .executor
                                .execute_all(parsed_file, request.context)
                                .await
                            {
                                Ok(res_list) => res_list,
                                Err(e) => vec![TestResult::error(
                                    1,
                                    None,
                                    "BATCH".to_string(),
                                    display_path(file_path),
                                    e.to_string(),
                                    Duration::from_secs(0),
                                )],
                            };
                            let has_failure = res.iter().any(|r| !r.success);
                            results.push((file_path.clone(), res));

                            // 每个文件落盘一次：崩溃丢失窗口 = 单个文件
                            self.executor.persist_cookies();

                            if has_failure && request.fail_fast {
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }

        // Stage 1 结果并入报告（缺文件时合成完整形状，禁止短向量 seed-only）
        merge_seed_results_into_report(&mut results, &seed_results, &file_shapes);

        // ───── M3 Finally：@teardown 确定性清理 ─────
        // M1 C2-3 门控：--seed-only / --dry-run 不做清理（seed_only 测试锁
        // 「只发 seed PUT」；dry-run 全程 0 外发）；seed 失败熔断时保留清理权。
        // 已实际执行（或已启动，包括 parallel+fail_fast 被取消的在途文件）的文件，
        // 按执行序的**逆序**执行其 teardown；
        // serial 的 fail-fast break 已由 'outer 标签记录中断点。
        let skip_teardowns = seed_only || request.dry_run;
        let started: Vec<PathBuf> = if skip_teardowns {
            Vec::new()
        } else if let Some(p) = parallel_started_files {
            p
        } else if !serial_started.is_empty() {
            serial_started
        } else {
            // seed_failed 挂起路径：主阶段未跑，仍保留 teardown 清理权
            results.iter().map(|(p, _)| p.clone()).collect()
        };
        // 并行分支若带有捕获的会话 Cookie，只装配临时 teardown 执行器消费，
        // 避免污染主执行器的持久化仓库（守护 cookie_persistence_test 契约 2a/2b）。
        let ephemeral_teardown_executor = if !teardowns_map.is_empty()
            && let Some(cookie_state) = parallel_cookie_state
        {
            Some(ParallelScheduler::build_ephemeral_clone_with_cookies(
                &self.executor,
                Some(cookie_state),
            ))
        } else {
            None
        };
        let teardown_executor = ephemeral_teardown_executor
            .as_ref()
            .unwrap_or(&self.executor);

        for file_path in started.iter().rev() {
            if let Some(teardowns) = teardowns_map.remove(file_path) {
                for (orig_number, req) in teardowns {
                    // P1-9 变量防呆（单次渲染判定）：先渲染副本检残留，
                    // 命中则 skipped（杜绝脏请求外发）；宏双求值限制已在 PRD 声明
                    let mut rendered = req.clone();
                    VariableResolver::resolve_parsed_request(&mut rendered, request.context);
                    let unresolved = VariableResolver::unresolved_placeholders(&rendered);
                    let name = req.name().map(|s| s.to_string());
                    let method = req.method_or_default().to_string();
                    let url = req.url.clone();

                    let mut result = if !unresolved.is_empty() {
                        let mut r = TestResult::skipped(orig_number, name, method, url);
                        r.warnings.push(format!(
                            "@teardown 跳过：{} 个变量未解析（{:?}）——前置步骤可能失败",
                            unresolved.len(),
                            unresolved
                        ));
                        r
                    } else {
                        let mut r = teardown_executor
                            .execute_one(
                                req,
                                orig_number,
                                request.context,
                                Some(file_path.to_string_lossy().to_string()),
                            )
                            .await;
                        r.is_teardown = true;
                        r.phase = ExecutionPhase::Teardown;
                        r
                    };
                    result.is_teardown = true;
                    result.phase = ExecutionPhase::Teardown;

                    // 替换常规阶段占位结果（保持原序号定位；若被 fail_fast 中断未产出常规结果，仍登记 teardown 结果）
                    if let Some((_, file_results)) =
                        results.iter_mut().find(|(p, _)| p == file_path)
                    {
                        if let Some(slot) = file_results
                            .iter_mut()
                            .find(|r| r.request_number == orig_number)
                        {
                            *slot = result;
                        } else {
                            file_results.push(result);
                        }
                    } else {
                        results.push((file_path.clone(), vec![result]));
                    }
                }
            }
        }

        // 最终按照原定的拓扑顺序排序，以保持稳定输出
        let order_map: HashMap<PathBuf, usize> = request
            .execution_order
            .iter()
            .enumerate()
            .map(|(i, p)| (p.clone(), i))
            .collect();

        results.sort_by_key(|(path, _)| order_map.get(path).cloned().unwrap_or(usize::MAX));

        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::types::{ParsedPluginDirective, ParsedPluginStage};
    use std::time::Duration;

    /// B1：ensure 探活继承 headers / timeout / plugins，不继承 seed / captures / body
    #[test]
    fn build_ensure_probe_inherits_identity_table() {
        let mut meta = crate::parser::RequestMetadata {
            timeout: Some(Duration::from_secs(3)),
            seed: Some(SeedKind::Ensure {
                probe_url: Some("http://x/probe".into()),
            }),
            ..Default::default()
        };
        meta.plugins.push(ParsedPluginDirective {
            directive: "auth".into(),
            name: "bearer".into(),
            stage: ParsedPluginStage::Prepare,
            optional: false,
            params: HashMap::new(),
        });
        meta.captures
            .push(crate::parser::types::ParsedVariableCapture {
                name: "id".into(),
                source: "body.id".into(),
            });
        let req = ParsedRequest {
            method: Some("PUT".into()),
            url: "http://x/item".into(),
            headers: vec![("Authorization".into(), "Bearer secret".into())],
            body: Some("{\"a\":1}".into()),
            metadata: meta,
            line_number: 10,
            base_path: Some("/suite".into()),
            redacted_var_hints: vec![("Authorization".into(), "Bearer {{t}}".into())],
        };

        let probe = build_ensure_probe(&req, &Some("http://x/probe".into()));
        assert_eq!(probe.method.as_deref(), Some("GET"));
        assert_eq!(probe.url, "http://x/probe");
        assert_eq!(probe.headers, req.headers);
        assert!(probe.body.is_none());
        assert_eq!(probe.metadata.timeout, Some(Duration::from_secs(3)));
        assert_eq!(probe.metadata.plugins.len(), 1);
        assert_eq!(probe.metadata.plugins[0].name, "bearer");
        assert!(probe.metadata.seed.is_none(), "探活不得带 seed 标记");
        assert!(
            probe.metadata.captures.is_empty(),
            "探活不得继承 captures"
        );
        assert_eq!(probe.base_path, req.base_path);
        assert_eq!(probe.redacted_var_hints, req.redacted_var_hints);

        let same = build_ensure_probe(&req, &None);
        assert_eq!(same.url, "http://x/item");
    }

    /// B3：未启动文件合成完整形状（seed 实值 + main skipped），禁止短向量
    #[test]
    fn synthesize_unstarted_keeps_full_shape() {
        let path = PathBuf::from("b.http");
        let mut seed_req = ParsedRequest::new(1);
        seed_req.method = Some("PUT".into());
        seed_req.url = "http://x/seed".into();
        seed_req.metadata.seed = Some(SeedKind::Env);
        let mut main_req = ParsedRequest::new(2);
        main_req.method = Some("GET".into());
        main_req.url = "http://x/main".into();
        let mut parsed = ParsedFile::new();
        parsed.requests = vec![seed_req, main_req];

        let mut seed_results = HashMap::new();
        let mut seed_ok =
            TestResult::skipped(1, Some("s".into()), "PUT".into(), "http://x/seed".into());
        seed_ok.phase = ExecutionPhase::Seed;
        seed_ok.skipped = false;
        seed_ok.success = true;
        seed_results.insert((path.clone(), 1), seed_ok);

        let list = synthesize_unstarted_file_results(&path, &parsed, &seed_results);
        assert_eq!(list.len(), 2, "必须保留完整请求表长度");
        assert_eq!(list[0].phase, ExecutionPhase::Seed);
        assert!(!list[0].skipped);
        assert!(list[1].skipped);
        assert!(
            list[1].warnings.iter().any(|w| w.contains("fail-fast")),
            "{:?}",
            list[1].warnings
        );

        let mut results = Vec::new();
        let mut shapes = HashMap::new();
        shapes.insert(path.clone(), parsed);
        merge_seed_results_into_report(&mut results, &seed_results, &shapes);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1.len(), 2, "补插不得变成 seed-only 短向量");
    }
}
