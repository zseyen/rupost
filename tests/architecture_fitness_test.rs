//! 架构适应度测试（fitness functions）
//!
//! 把《架构审查与改进项跟踪》(doc/architecture/architecture_review_2026-11.md) §1 的
//! 依赖矩阵从"人肉维护的文档"变成可执行守护：
//! - **边全集冻结**：新出现的 `crate::` 引用边必须先入登记簿，否则此处变红
//!   （同时终结 §11 的"矩阵时效"问题——矩阵即代码，不存在过期）
//! - **门控边文件级锁定**：登记簿 G1/G4 的触发条件（"第三个消费者出现"）
//!   由 `gated_edges_stay_within_registered_files` 机械检测
//! - **错误体系棘轮**（登记簿 N1）：`RupostError::Other` 与 `Result<_, String>` 只减不增
//! - **头值保真棘轮**（2026-11-28 查漏补缺批）：`HeaderValue::to_str()` 静默丢值形态
//!   （空串 / if-let 跳过臂）硬零，`.to_str().ok()` 清单锁数——见
//!   `header_value_to_str_silent_loss_patterns_ratchet`
//! - **魔法键 SSOT**（登记簿 N2）：`__` 前缀键的字符串字面量必须单点定义
//!
//! 反假守护检验（AGENTS.md §9）：每条规则的注释写明"如何让它确定性变红"。
//! eprintln 通道不在此处重复——已有 ci.yml 棘轮（基线 7）守护。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const SRC: &str = "src";

/// 允许的桶级依赖边（2026-11-19 对 src/ 全量扫描冻结，与登记簿 §1 矩阵同源）。
/// **如何变红**：在任一 src 文件引入一条不在表内的 `crate::<其他模块>` 引用。
const ALLOWED_EDGES: &[(&str, &str)] = &[
    // ai
    ("ai", "assertion"),
    ("ai", "diagnostics"),
    ("ai", "error"),
    ("ai", "generator"),
    ("ai", "history"),
    ("ai", "http"),
    ("ai", "platform"),
    ("ai", "report"),
    ("ai", "runner"),
    ("ai", "security"),
    ("ai", "utils"),
    ("ai", "variable"),
    // assertion（http 为 G4 门控边，见 GATED_EDGES）
    ("assertion", "http"),
    ("assertion", "utils"),
    // error（From<ParseError> 转换，初评即存在）
    ("error", "parser"),
    // exporter
    ("exporter", "http"),
    ("exporter", "middleware"),
    ("exporter", "parser"),
    ("exporter", "security"),
    ("exporter", "utils"),
    ("exporter", "variable"),
    // generator
    ("generator", "history"),
    ("generator", "http"),
    ("generator", "security"),
    ("generator", "variable"),
    // history（runner 为 G1 门控边）
    ("history", "assertion"),
    ("history", "diagnostics"),
    ("history", "error"),
    ("history", "http"),
    ("history", "parser"),
    ("history", "platform"),
    ("history", "report"),
    ("history", "runner"),
    ("history", "security"),
    ("history", "utils"),
    ("history", "variable"),
    // http
    ("http", "parser"),
    ("http", "utils"),
    ("http", "variable"),
    // importer
    ("importer", "error"),
    ("importer", "generator"),
    ("importer", "history"),
    ("importer", "http"),
    ("importer", "parser"),
    // middleware
    ("middleware", "error"),
    ("middleware", "http"),
    ("middleware", "variable"),
    // mock
    ("mock", "error"),
    ("mock", "history"),
    ("mock", "parser"),
    ("mock", "runner"),
    ("mock", "utils"),
    ("mock", "variable"),
    // parser（http 仅为共享词汇表类型 Method——纯枚举；若 Method 携带行为则需迁移）
    ("parser", "error"),
    ("parser", "http"),
    ("parser", "utils"),
    // F1 C-F1-1：@assert 载入期经 assertion SSOT 校验 matches 静态模式
    // （非法正则解析期 exit 2）；校验与求值共用同一 find_operator 切分
    ("parser", "assertion"),
    // platform
    ("platform", "diagnostics"),
    ("platform", "variable"),
    // plugin
    ("plugin", "diagnostics"),
    ("plugin", "parser"),
    ("plugin", "platform"),
    ("plugin", "security"),
    ("plugin", "variable"),
    // report
    ("report", "assertion"),
    ("report", "error"),
    ("report", "http"),
    ("report", "runner"),
    ("report", "security"),
    ("report", "utils"),
    // M0-Pre C1-0a：report 出口加载项目 RedactionPolicy（[export.redaction] extra_keys）
    ("report", "variable"),
    // M0 C1-1：logs 取证管道——安全出口复用 redaction SSOT（ANSI→policy→PII），
    // 配置发现复用 ConfigLoader（[logs] 段 + ~/.rupost/logs.toml 优先级）
    ("logs", "security"),
    ("logs", "variable"),
    // M0 C1-3：cmd:// 执行复用 platform::ProcessGroupGuard（超时组杀防孤儿）
    ("logs", "platform"),
    // reporter（表现层）
    ("reporter", "http"),
    // AF-3b/N4：终端失败详情按本次请求自身凭据值掩码（redact_explicit_secrets）
    ("reporter", "security"),
    ("reporter", "report"),
    ("reporter", "runner"),
    ("reporter", "utils"),
    // runner（应用层编排者，允许依赖一切业务模块）
    ("runner", "assertion"),
    ("runner", "diagnostics"),
    ("runner", "error"),
    ("runner", "history"),
    ("runner", "http"),
    // M0 C1-4/W15：replay 失败条目经 logs::collect::extract_anchors 从响应头取
    // request/trace 锚点，注入取证摘要（log_excerpt）
    ("runner", "logs"),
    // M1 C2-2/C2-3：preflight 变量合并复用 ConfigLoader（load_context_with_var_specs_base /
    // find_config_path_with_base，M1-0 config_base 贯穿）；@seed Site 严检同源
    ("preflight", "variable"),
    // M1 PR #24 S1：失败 detail 出口复用 Secrets Masker（RedactionPolicy / redact_url）
    ("preflight", "security"),
    ("runner", "middleware"),
    ("runner", "parser"),
    ("runner", "platform"),
    ("runner", "plugin"),
    ("runner", "security"),
    ("runner", "utils"),
    ("runner", "variable"),
    ("runner", "ws"),
    // security
    ("security", "diagnostics"),
    ("security", "error"),
    ("security", "parser"),
    ("security", "platform"),
    ("security", "utils"),
    // tui（表现层）
    ("tui", "ai"),
    ("tui", "assertion"),
    ("tui", "diagnostics"),
    ("tui", "error"),
    ("tui", "exporter"),
    ("tui", "generator"),
    ("tui", "history"),
    ("tui", "http"),
    ("tui", "middleware"),
    ("tui", "mock"),
    ("tui", "parser"),
    ("tui", "plugin"),
    ("tui", "runner"),
    ("tui", "security"),
    ("tui", "utils"),
    ("tui", "variable"),
    ("tui", "ws"),
    // utils（http 为 G 表登记的中性边）
    ("utils", "http"),
    // variable
    ("variable", "diagnostics"),
    ("variable", "error"),
    // G26: variable/capture 复用 http::extract_header_joined 多值头合并 SSOT
    ("variable", "http"),
    ("variable", "parser"),
    ("variable", "platform"),
    ("variable", "security"),
    // web（表现层）
    ("web", "diagnostics"),
    ("web", "error"),
    ("web", "exporter"),
    ("web", "history"),
    ("web", "http"),
    ("web", "importer"),
    ("web", "mock"),
    ("web", "parser"),
    ("web", "plugin"),
    ("web", "report"),
    ("web", "runner"),
    ("web", "security"),
    ("web", "utils"),
    ("web", "variable"),
    ("web", "ws"),
    // ws
    ("ws", "assertion"),
    ("ws", "parser"),
    ("ws", "utils"),
    ("ws", "variable"),
];

/// 门控边：不仅桶级受限于 ALLOWED_EDGES，还**文件级**锁定在登记簿注册的文件内。
/// 出现任何新文件携带该边 = 触发条件成立 = 本测试变红 = 门控升级为立即决策。
/// **如何变红（G1 示例）**：在 history 下新建一个引用 `crate::runner` 的文件。
const GATED_EDGES: &[(&str, &str, &[&str])] = &[
    // G1: save_batch_snapshot 吃 TestResult；触发 = 第三个跨模块持久化消费者
    (
        "history",
        "runner",
        &[
            "src/history/incident.rs",
            "src/history/recorder.rs",
            "src/history/snapshot_io.rs",
        ],
    ),
    // G4: impl AssertTarget for Response 现居 assertion 侧；触发 = crate 拆分
    (
        "assertion",
        "http",
        &["src/assertion/extractor.rs", "src/assertion/evaluator.rs"],
    ),
    // 中性边登记（评估为可接受，仍锁定位置防漂移）
    (
        "variable",
        "parser",
        &["src/variable/resolver.rs", "src/variable/capture.rs"],
    ),
    // G26: capture 复用 http::extract_header_joined 多值 Header 合并提取 SSOT；防漂移锁定于 capture.rs
    ("variable", "http", &["src/variable/capture.rs"]),
    ("utils", "http", &["src/utils/formatter.rs"]),
    ("parser", "http", &["src/parser/http_file.rs"]),
];

/// 错误体系棘轮基线（2026-11-19 全量扫描；登记簿 N1）。
/// 还债后应**下调**这两个数字；上调即变红。
const RATCHET_OTHER_MAX: usize = 59;
const RATCHET_STRING_RESULT_MAX: usize = 42;

/// Windows `display()` 产反斜杠路径——与测试内正斜杠注册清单比对前统一归一
/// （2026-11-30 Windows CI 首跑暴露：gated_edges 与头值棘轮双双假红）
fn display_posix(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

fn collect_rs_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(Path::new(SRC), &mut out);
    out
}

/// 文件路径 → 模块桶：`src/<bucket>/...` 或 `src/<bucket>.rs`；
/// crate 根（main/lib）不参与矩阵。
fn bucket_of(path: &Path) -> Option<String> {
    let rel = path.strip_prefix(SRC).ok()?;
    let first = rel.components().next()?.as_os_str().to_str()?;
    if first == "main" || first == "lib" {
        return None;
    }
    Some(first.trim_end_matches(".rs").to_string())
}

fn collect_edges() -> BTreeMap<(String, String), BTreeSet<String>> {
    let mut edges: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    let re = regex::Regex::new(r"crate::([a-z_][a-z0-9_]*)").unwrap();
    for file in collect_rs_files() {
        let Some(bucket) = bucket_of(&file) else {
            continue;
        };
        let text = fs::read_to_string(&file).unwrap_or_default();
        for cap in re.captures_iter(&text) {
            let target = cap[1].to_string();
            if target != bucket {
                edges
                    .entry((bucket.clone(), target))
                    .or_default()
                    .insert(display_posix(&file));
            }
        }
    }
    edges
}

fn count_pattern(pattern: &str) -> usize {
    let re = regex::Regex::new(pattern).unwrap();
    collect_rs_files()
        .iter()
        .map(|f| fs::read_to_string(f).unwrap_or_default())
        .map(|text| re.find_iter(&text).count())
        .sum()
}

#[test]
fn no_dependency_edges_outside_allowed_set() {
    let edges = collect_edges();
    let allowed: BTreeSet<_> = ALLOWED_EDGES.iter().copied().collect();
    let unknown: Vec<_> = edges
        .keys()
        .filter(|e| !allowed.contains(&(e.0.as_str(), e.1.as_str())))
        .collect();
    assert!(
        unknown.is_empty(),
        "出现登记簿之外的依赖边（先入 doc/architecture/architecture_review_2026-11.md §10 再改代码）:\n{unknown:?}"
    );
}

#[test]
fn gated_edges_stay_within_registered_files() {
    let edges = collect_edges();
    let mut violations = Vec::new();
    for (from, to, registered) in GATED_EDGES {
        if let Some(files) = edges.get(&((*from).to_string(), (*to).to_string())) {
            for file in files {
                if !registered.contains(&file.as_str()) {
                    violations.push(format!("{from} -> {to} 出现在未注册文件: {file}"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "门控边的触发条件成立（登记簿对应 G 项升级为立即决策）:\n{violations:#?}"
    );
}

#[test]
fn error_ratchet_only_decreases() {
    let other = count_pattern(r"RupostError::Other");
    let string_result = count_pattern(r"Result<.*, String>");
    assert!(
        other <= RATCHET_OTHER_MAX,
        "RupostError::Other 计数 {other} 超过棘轮基线 {RATCHET_OTHER_MAX}——定义结构化错误变体，禁止 Other(String) 净增长（登记簿 N1）"
    );
    assert!(
        string_result <= RATCHET_STRING_RESULT_MAX,
        "Result<_, String> 计数 {string_result} 超过棘轮基线 {RATCHET_STRING_RESULT_MAX}——映射为 RupostError（登记簿 N1）"
    );
}

#[test]
fn dunder_keys_have_single_source_of_truth() {
    // N2：`__` 前缀键是隐式参数通道，键名字面量必须单点定义（const），
    // 裸 `"__"` 前缀过滤器（interactive_session 的运行时隔离）豁免。
    // **如何变红**：在任何第二个文件重复书写同一个 `"__xxx"` 键字面量。
    let re = regex::Regex::new(r#""(__[a-z0-9_]+)""#).unwrap();
    let mut sites: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in collect_rs_files() {
        let text = fs::read_to_string(&file).unwrap_or_default();
        for cap in re.captures_iter(&text) {
            sites
                .entry(cap[1].to_string())
                .or_default()
                .insert(display_posix(&file));
        }
    }
    let duplicated: Vec<_> = sites.iter().filter(|(_, files)| files.len() > 1).collect();
    assert!(
        duplicated.is_empty(),
        "`__` 魔法键字面量出现多点定义（违反 N2 单点 SSOT）:\n{duplicated:#?}"
    );
}

/// 逐行剔除整行 `//` 注释后统计（棘轮针对代码形态；文档锚注释中的字面示例不误命中。
/// 局限：跨行书写的形态不在守护范围，与 eprintln 棘轮同等尽力而为）。
fn count_pattern_outside_line_comments(pattern: &str) -> usize {
    let re = regex::Regex::new(pattern).unwrap();
    collect_fidelity_scan_files()
        .iter()
        .map(|f| fs::read_to_string(f).unwrap_or_default())
        .map(|text| {
            text.lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .map(|line| re.find_iter(line).count())
                .sum::<usize>()
        })
        .sum()
}

/// 保真棘轮扫描域：主仓 `src/` + 全部 workspace 子仓 `crates/*/src/`
/// （rupost-ai 等子 crate 与主仓同权重受守护；不并入 collect_rs_files——
/// 那会污染依赖矩阵 bucket_of 的首段分桶）。
fn collect_fidelity_scan_files() -> Vec<PathBuf> {
    let mut out = collect_rs_files();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    walk(Path::new("crates"), &mut out);
    out
}

/// 逐文件统计（P3/P4 锁「文件身份 + 计数」而非总数——防止删一加一导致
/// 总数不变而清单注释漂移）。
fn per_file_pattern_counts(pattern: &str) -> BTreeMap<String, usize> {
    let re = regex::Regex::new(pattern).unwrap();
    let mut map = BTreeMap::new();
    for f in collect_fidelity_scan_files() {
        let text = fs::read_to_string(&f).unwrap_or_default();
        let count: usize = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .map(|line| re.find_iter(line).count())
            .sum();
        if count > 0 {
            map.insert(display_posix(&f), count);
        }
    }
    map
}

/// P3 已登记余点清单（`.to_str().ok()` 跳过形态，逐文件锁定——新增/删除/挪动须同步本表）：
///
/// - `src/web/session.rs` cookie 提取（RFC 6265 cookie-octet 值域 spec-ASCII，跳过 = 跳过续找）
/// - `src/runner/on_failure.rs` trace 锚点提取（W3C traceparent 值域 spec-ASCII）
/// - `src/runner/protocol/http_runner.rs` Content-Type 嗅探（非保真面，误判仅影响 SSE 分流）
/// - `src/tui/handlers/actions/execution.rs` 测试代码（非生产路径）
///
/// 登记理由全文见 future_backlog「2026-11-09 同类 to_str() 丢值点盘点」勘误节。
const TO_STR_OK_INVENTORY: &[(&str, usize)] = &[
    ("src/web/session.rs", 1),
    ("src/runner/on_failure.rs", 1),
    ("src/runner/protocol/http_runner.rs", 1),
    ("src/tui/handlers/actions/execution.rs", 1),
];

/// P4a 已登记存量：`response_headers: HashMap<String, _>` DTO 对象形态仅
/// mock simulate 响应一处（`src/web/types.rs`）——mock 变体头源自配置 JSON
/// （serde 对象语义下同名键已预折叠，无多值可能），显式登记不修；
/// 新增对象形态响应头 DTO 即红（先例事故：run block HashMap 折叠双 Set-Cookie）。
const RESPONSE_HEADERS_HASHMAP_INVENTORY: &[(&str, usize)] = &[("src/web/types.rs", 1)];

/// P4b 已登记存量：`fn(..HeaderMap..) -> HashMap` 收集函数签名仅两处
/// （`src/mock/server.rs` snapshot_response_headers / `src/mock/server/axum_adapter.rs`
/// collect_eval_headers）——mock 源头值来自配置/快照定义，同名重复按构造不可达；
/// 新增 HeaderMap→HashMap 收集函数即红（正确形态：pairs/Vec 收集 + lossy）。
const HEADERMAP_TO_HASHMAP_INVENTORY: &[(&str, usize)] = &[
    ("src/mock/server.rs", 1),
    ("src/mock/server/axum_adapter.rs", 1),
];

/// 头值保真棘轮（2026-11-28/29 查漏补缺事故提炼，development_standards §4.1）：
/// 头值静默丢值/折叠形态在 src/ + crates/ 只减不增。
///
/// - **P1 硬零**：`to_str().unwrap_or("")` / `to_str().unwrap_or_default()`（静默空串）
///   ——wedge P0-T2 漏网（web run 响应头）的精确字面形态；
/// - **P2 硬零**：`if let Ok(..) = ..to_str()`（if-let 静默跳过臂）
///   ——ws_runner 握手头丢值的精确形态；
/// - **P3 逐文件清单锁**：`.to_str().ok()`（and_then 跳过形态）逐文件锁定登记存量；
/// - **P4 折叠类（wedge P0-T1 同源）**：对象形态响应头 DTO 与
///   HeaderMap→HashMap 收集签名锁存量。
///
/// **如何变红**：在扫描域任一非注释行新增上述形态、或登记存量与实际不符 → 对应断言失败
/// （变异实证：还原 run.rs/ws_runner.rs 旧丢值形态即 P1/P2 红；新增折叠签名即 P4 红）。
/// **已知边界**：文本棘轮可被 `match`/`map(..).ok()` 等等价写法绕过——由
/// standards §8「同类 grep 清零」人工步骤与 review 兜底。
#[test]
fn header_value_to_str_silent_loss_patterns_ratchet() {
    let p1 = count_pattern_outside_line_comments(
        r#"to_str\(\)\.unwrap_or\(""\)|to_str\(\)\.unwrap_or_default\(\)"#,
    );
    assert_eq!(
        p1, 0,
        "to_str() 静默空串形态出现 {p1} 处——头值语境改 String::from_utf8_lossy(v.as_bytes())（standards §4.1）；非头值语境（如扩展名匹配）改显式 and_then 形态，不得新增静默空串"
    );

    let p2 = count_pattern_outside_line_comments(
        r#"if let Ok\([A-Za-z_][A-Za-z0-9_]*\) = [^;]*to_str\(\)"#,
    );
    assert_eq!(
        p2, 0,
        "if let Ok(to_str()) 静默跳过臂出现 {p2} 处——改收集式 lossy 纯函数（先例 collect_ws_handshake_headers / response_headers_to_pairs）"
    );

    let p3 = per_file_pattern_counts(r"\.to_str\(\)\.ok\(\)");
    let expected_p3: BTreeMap<String, usize> = TO_STR_OK_INVENTORY
        .iter()
        .map(|(f, c)| (f.to_string(), *c))
        .collect();
    assert_eq!(
        p3, expected_p3,
        ".to_str().ok() 逐文件存量 {p3:?} ≠ 登记清单 {TO_STR_OK_INVENTORY:?}——优先修复为 lossy；确属 spec-ASCII 值域/非保真面时，显式同步 TO_STR_OK_INVENTORY 与 future_backlog 登记节（附理由）"
    );

    let p4a = per_file_pattern_counts(r"response_headers\s*:\s*HashMap<String");
    let expected_p4a: BTreeMap<String, usize> = RESPONSE_HEADERS_HASHMAP_INVENTORY
        .iter()
        .map(|(f, c)| (f.to_string(), *c))
        .collect();
    assert_eq!(
        p4a, expected_p4a,
        "对象形态 response_headers DTO {p4a:?} ≠ 登记存量 {RESPONSE_HEADERS_HASHMAP_INVENTORY:?}——同名多值会被折叠（P0-T1 同源事故），改 Vec<HttpHeaderDto> pairs"
    );

    let p4b = per_file_pattern_counts(r"fn \w+\([^)]*HeaderMap[^)]*\) -> HashMap<");
    let expected_p4b: BTreeMap<String, usize> = HEADERMAP_TO_HASHMAP_INVENTORY
        .iter()
        .map(|(f, c)| (f.to_string(), *c))
        .collect();
    assert_eq!(
        p4b, expected_p4b,
        "HeaderMap→HashMap 收集签名 {p4b:?} ≠ 登记存量 {HEADERMAP_TO_HASHMAP_INVENTORY:?}——同名多值在收集处被折叠，改 pairs/Vec 收集 + lossy（先例 response_headers_to_pairs）"
    );
}

/// N 类（2026-12-07 复盘，standards §15.3）：async 执行上下文禁直调 blocking IO ⚓
/// 事故（360cd45c）：replay/test 日志源 fetch 在 async 上下文直调 `reqwest::blocking`
/// ——loki wait_ms 重试窗内 runtime drop → tokio shutdown panic rc=101；
/// v0.6.0 走查绿仅因 release musl 未落竞态窗（潜伏到概率窗口才爆）。
/// 现存唯一合法点 `src/logs/sources/http.rs`（调用方已全部经 spawn_blocking 接线：
/// cli/dispatch.rs、replayer、web run.rs——接线注释见各调用点）。
/// **如何变红**：在合法点之外的任何 src/crates 文件引入 `reqwest::blocking`
/// 代码引用（注释行自动豁免），即确定性变红。
#[test]
fn reqwest_blocking_confined_to_wrapped_log_source() {
    let counts = per_file_pattern_counts(r"reqwest::blocking");
    let allowed: BTreeMap<String, usize> = [
        (
            "src/logs/sources/http.rs".to_string(),
            1, // reqwest::blocking::Client::builder()——合法点，调用方 spawn_blocking 接线
        ),
        (
            "src/preflight/mod.rs".to_string(),
            1, // reqwest::blocking::Client::builder()——独立 OS 线程 std::thread::spawn 隔离执行
        ),
    ]
    .into_iter()
    .collect();
    assert_eq!(
        counts, allowed,
        "reqwest blocking 命名空间逐文件存量 {counts:?} ≠ 合法清单 {allowed:?}——async 上下文直调 blocking IO 会在 runtime drop 窗口 panic rc=101（事故 360cd45c）；必须经 tokio::task::spawn_blocking 接线，新增合法点须同步本清单并登记调用方（standards §15.3）。注意：本守护消息不得包含被扫描的字面模式，否则自指计数必然变红（首版教训）"
    );
}

/// 生产代码体积棘轮（2026-12-07 全库审计提炼，standards §16.3 ⚓）：
/// 只统计首个行首 `#[cfg(test)]` 之前的生产行数——防止单测覆盖高的文件被总行数误伤
/// （实测先例：variable/config.rs 总 1186 行但生产代码仅 507 行）。
const DEFAULT_MAX_PROD_LINES: usize = 650;

/// 存量超限豁免名单（2026-12-07 实测校准，只许降不许升）：
/// 拆分方案登记于 doc/plans/future_backlog.md N 节（C2 错峰队列），
/// 每拆完一个文件把对应项从名单删除。
const LEGACY_LARGE_PROD_FILES: &[(&str, usize)] = &[
    ("src/plugin/registry.rs", 904),
    ("src/runner/engine/replayer.rs", 818),
    ("src/report/html.rs", 780),
    ("src/plugin/driver.rs", 692),
    ("src/runner/protocol/ws_runner.rs", 670),
    ("src/plugin/pipeline.rs", 659),
];

/// 生产行数 = 首个行首 `#[cfg(test)]` 之前的全部行（含空行/注释，与存量校准口径一致）
fn prod_lines(text: &str) -> usize {
    text.lines()
        .take_while(|line| !line.trim_start().starts_with("#[cfg(test)]"))
        .count()
}

/// **如何变红**：① 任何文件生产行数超过其上限（存量文件抬升名单数值、
/// 新文件超过 650）即红；② 名单漏登记新超限文件即红。
#[test]
fn production_file_lines_ratchet() {
    let legacy: BTreeMap<&str, usize> = LEGACY_LARGE_PROD_FILES.iter().copied().collect();
    let mut violations = Vec::new();
    for file in collect_rs_files() {
        let key = display_posix(&file);
        let limit = legacy
            .get(key.as_str())
            .copied()
            .unwrap_or(DEFAULT_MAX_PROD_LINES);
        let text = fs::read_to_string(&file).unwrap_or_default();
        let lines = prod_lines(&text);
        if lines > limit {
            violations.push(format!(
                "{key}: 生产代码 {lines} 行 > 上限 {limit}（按领域模型/纯策略计算/IO 适配正交拆分）"
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "生产行数棘轮超限（standards §16.3 组件化拆分红线；存量拆分方案见 doc/plans/future_backlog.md N 节 C2）:\n{violations:#?}"
    );
}
