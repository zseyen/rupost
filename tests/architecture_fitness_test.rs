//! 架构适应度测试（fitness functions）
//!
//! 把《架构审查与改进项跟踪》(doc/architecture/architecture_review_2026-11.md) §1 的
//! 依赖矩阵从"人肉维护的文档"变成可执行守护：
//! - **边全集冻结**：新出现的 `crate::` 引用边必须先入登记簿，否则此处变红
//!   （同时终结 §11 的"矩阵时效"问题——矩阵即代码，不存在过期）
//! - **门控边文件级锁定**：登记簿 G1/G4 的触发条件（"第三个消费者出现"）
//!   由 `gated_edges_stay_within_registered_files` 机械检测
//! - **错误体系棘轮**（登记簿 N1）：`RupostError::Other` 与 `Result<_, String>` 只减不增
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
    // reporter（表现层）
    ("reporter", "http"),
    ("reporter", "report"),
    ("reporter", "runner"),
    ("reporter", "utils"),
    // runner（应用层编排者，允许依赖一切业务模块）
    ("runner", "assertion"),
    ("runner", "diagnostics"),
    ("runner", "error"),
    ("runner", "history"),
    ("runner", "http"),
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
    ("utils", "http", &["src/utils/formatter.rs"]),
    ("parser", "http", &["src/parser/http_file.rs"]),
];

/// 错误体系棘轮基线（2026-11-19 全量扫描；登记簿 N1）。
/// 还债后应**下调**这两个数字；上调即变红。
const RATCHET_OTHER_MAX: usize = 59;
const RATCHET_STRING_RESULT_MAX: usize = 42;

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
                    .insert(file.display().to_string());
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
                .insert(file.display().to_string());
        }
    }
    let duplicated: Vec<_> = sites.iter().filter(|(_, files)| files.len() > 1).collect();
    assert!(
        duplicated.is_empty(),
        "`__` 魔法键字面量出现多点定义（违反 N2 单点 SSOT）:\n{duplicated:#?}"
    );
}
