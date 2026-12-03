use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
use crate::history::storage::HistoryStorage;
use crate::http::Response;
use chrono::Utc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::warn;
use uuid::Uuid;

/// 进程级历史落盘开关（默认开）。
///
/// `http_runner` 对每次请求都记历史，若测试进程不静音，测试流量会追加进开发者
/// 真实 `.rupost/history.jsonl`（写入不可撤销；单例目录在首次落盘时固化，事后
/// 重定向 env 无效）。静音策略：
/// - lib 单测进程：编译期 `cfg!(test)` 自动关（无需逐测试处理）；
/// - 集成测试进程：`tests/common` 的 `#[ctor]` pre-main 调用
///   [`disable_history_recording`]（测试线程并行启动，逐测试设置存在竞态）。
static RECORDING_ENABLED: AtomicBool = AtomicBool::new(!cfg!(test));

/// Q13-A（M0-Pre C1-0b）：gitignore 告警进程级一次性守卫
static GITIGNORE_WARNED: AtomicBool = AtomicBool::new(false);

/// Q13（M0-Pre C1-0b）：`[history] mode` 进程级记忆——配置文件每请求读取是
/// 可测量的开销（大套件 1500+ 请求），与「历史目录首次落盘固化」同为先例的
/// 进程内一次裁决；解析契约由纯函数 `parse_history_mode` 表驱动锁定。
static HISTORY_REDACTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Q13（M0-Pre C1-0b）：redacted 模式提示进程级一次性守卫（防大套件刷屏）
static REDACTED_MODE_WARNED: AtomicBool = AtomicBool::new(false);

/// 进程级禁用历史落盘（幂等，进程内不可逆）。
///
/// 两个调用方：
/// - 测试进程初始化（`tests/common` 的 `#[ctor]` pre-main）；
/// - CLI `--no-history`（`cli/dispatch.rs` Test 臂与内联 runner 在任何请求
///   执行前关停，CI/共享环境防凭据明文落盘——走查缺口 #1）。
pub fn disable_history_recording() {
    RECORDING_ENABLED.store(false, Ordering::SeqCst);
}

/// Q13（M0-Pre C1-0b）：gitignore 告警决策表——仅当「项目确为 git 仓库 &&
/// `.gitignore` 未声明 `.rupost` && 本进程尚未告警过」时提示。
/// （仓库根 .gitignore 已含 `.rupost` 的开发场景静默；纯 tmp 目录无 .git 也静默。）
pub fn should_warn_history_gitignore(
    has_git_dir: bool,
    gitignore_text: Option<&str>,
    already_warned: bool,
) -> bool {
    if already_warned || !has_git_dir {
        return false;
    }
    !gitignore_text.is_some_and(|t| t.lines().any(|l| l.trim().contains(".rupost")))
}

/// 记录请求历史
///
/// 这是一个 Best-effort 操作，如果写入失败会打印警告，但不会返回错误。
pub fn record_history(request: RequestSnapshot, response: &Response, source: Option<String>) {
    if !RECORDING_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    // Q13-A（M0-Pre C1-0b）：`[history] mode` 就地消费——`redacted` 在落盘前
    // 对凭据/PII 不可逆打码；解析失败显式告警并回落明文模式（行为可见不静默）。
    // 进程级记忆一次裁决（每请求读配置文件在千请求级套件下是可测量开销）。
    let redacted = *HISTORY_REDACTED.get_or_init(|| {
        match crate::variable::ConfigLoader::find_history_mode() {
            Ok(redacted) => redacted,
            Err(e) => {
                warn!("{e}");
                false
            }
        }
    });
    warn_history_gitignore_once();
    let mut history_entry = HistoryEntry {
        id: Uuid::new_v4().to_string(),
        timestamp: Utc::now(),
        // 使用 Response 中记录的 duration (网络耗时)
        duration_ms: response.duration.as_millis() as u64,
        request,
        source,
        response: ResponseMeta {
            status: response.status.code(),
            headers: response.headers.clone(),
            body: Some(response.body.clone()),
        },
    };
    if redacted {
        crate::history::snapshot_mask::mask_history_entry(&mut history_entry);
        if !REDACTED_MODE_WARNED.swap(true, Ordering::SeqCst) {
            warn!(
                "[history] mode=redacted：本次历史记录已就地脱敏（凭据/PII 不可逆打码，含 [REDACTED]/*** 占位）"
            );
        }
    }

    let append_history = || {
        let storage = HistoryStorage::new();
        if let Err(e) = storage.append(&history_entry) {
            warn!("Failed to save request history: {}", e);
        }
    };
    offload_blocking_if_multithread(append_history);
}

/// Q13-A：一次性 gitignore 未声明告警（凭据明文入 git 可见区的防线提示）
fn warn_history_gitignore_once() {
    if GITIGNORE_WARNED.swap(true, Ordering::SeqCst) {
        return;
    }
    let cwd = match std::env::current_dir() {
        Ok(c) => c,
        Err(_) => return,
    };
    let has_git = cwd.join(".git").exists();
    let gitignore = std::fs::read_to_string(cwd.join(".gitignore")).ok();
    if should_warn_history_gitignore(has_git, gitignore.as_deref(), false) {
        warn!(
            "安全提示：当前目录是 git 仓库但 .gitignore 未声明 .rupost/ —— history.jsonl \
             将以明文凭据形态进入 git 可见区；请将 `.rupost/` 加入 .gitignore，或用 \
             `[history] mode = \"redacted\"` 落盘脱敏记录"
        );
    }
}

/// 基于 [`crate::runner::observer::ExecutionObserver`] 的历史记录观察者适配器。
#[derive(Debug, Default, Clone, Copy)]
pub struct HistoryObserver;

impl crate::runner::observer::ExecutionObserver for HistoryObserver {
    fn on_record_history(
        &self,
        request: RequestSnapshot,
        response: &Response,
        source: Option<String>,
    ) {
        record_history(request, response, source);
    }
}

/// 在 Tokio 多线程运行时内通过 `block_in_place` 卸载同步阻塞 I/O（如 `File::lock`），
/// 在单线程运行时或非 Tokio 上下文中直接同步执行（避免 `block_in_place` panic）。
fn offload_blocking_if_multithread<F: FnOnce()>(f: F) {
    match tokio::runtime::Handle::try_current() {
        Ok(handle)
            if matches!(
                handle.runtime_flavor(),
                tokio::runtime::RuntimeFlavor::MultiThread
            ) =>
        {
            tokio::task::block_in_place(f);
        }
        _ => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_offload_blocking_outside_tokio() {
        let mut ran = false;
        offload_blocking_if_multithread(|| {
            ran = true;
        });
        assert!(ran);
    }

    #[tokio::test]
    async fn test_offload_blocking_in_current_thread_runtime() {
        let mut ran = false;
        offload_blocking_if_multithread(|| {
            ran = true;
        });
        assert!(ran);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_offload_blocking_in_multi_thread_runtime() {
        let mut ran = false;
        offload_blocking_if_multithread(|| {
            ran = true;
        });
        assert!(ran);
    }

    /// Q13-A gitignore 告警决策表（反假守护：删 has_git_dir 臂 → 纯 tmp 目录误报）。
    #[test]
    fn test_should_warn_history_gitignore_table() {
        // git 仓库 + 未声明 → 告警
        assert!(should_warn_history_gitignore(true, None, false));
        assert!(should_warn_history_gitignore(
            true,
            Some("target/\n*.log"),
            false
        ));
        // 已声明 → 静默
        assert!(!should_warn_history_gitignore(
            true,
            Some(".rupost/\ntarget/"),
            false
        ));
        // 非 git 仓库 / 已告警过 → 静默
        assert!(!should_warn_history_gitignore(false, None, false));
        assert!(!should_warn_history_gitignore(true, None, true));
    }
}
