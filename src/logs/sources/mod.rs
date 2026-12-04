//! M0 C1-1（[02-architecture-and-tech-choices.md §2.1 sources/](file:///Users/zsyzzx/project/rust/rupost/doc/plans/2026-12-03-lifecycle-repro-logs-preflight/02-architecture-and-tech-choices.md)）：
//! 来源适配器契约与子进程依赖注入面。
//!
//! C1-1 只冻结 trait；Tier 1/2/3 适配器在 C1-2 / C1-3 落地：
//! `file.rs` / `http.rs`（C1-2）→ `cli_preset.rs` / `cmd.rs`（C1-3）→ `plugin.rs`（C1-3）。

pub mod cli_preset;
pub mod cmd;
pub mod file;
pub mod http;
pub mod plugin;

use crate::logs::types::{LogFetchResult, LogQuery};

/// 日志来源适配器契约（冻结）。
///
/// 实现纪律：
/// - **三态上浮**——来源故障以 [`LogFetchStatus::SourceError`] 返回（详情写
///   `warning`），绝不 panic / 返回 Err 打断批次（H-04：取证不得放大故障）；
/// - 返回前必须已经过 `correlate::correlate_and_filter` 安全出口（插件来源
///   强制二次脱敏，其余来源按统一流水线）；
/// - `elapsed_ms` 记录真实耗时（报告可审计）。
pub trait LogSource: Sync {
    /// 源名（报告 / incident bundle 归档引用键）
    fn name(&self) -> &str;
    /// 按查询抓取并完成两级过滤 + 脱敏 + 截断
    fn fetch(&self, query: &LogQuery) -> LogFetchResult;
}

/// 子进程执行依赖注入（02-architecture-and-tech-choices.md §2.1：便于 L1/L2 单测——cmd/docker/k8s 适配器
/// 不直接 `std::process::Command`，经此 trait 注入 fake runner 锁 argv 契约）。
pub trait CommandRunner: Sync {
    /// 纯 argv 执行（无 shell）；`env` 为白名单注入键值对（G13 同源纪律）
    fn run(
        &self,
        argv: &[String],
        env: &[(String, String)],
        timeout_ms: u64,
    ) -> std::io::Result<ProcessOutput>;
}

/// 子进程输出（有界读取——实现方负责流截断上限）
#[derive(Debug, Clone, Default)]
pub struct ProcessOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// None = 被信号终止 / 超时击杀
    pub code: Option<i32>,
}
