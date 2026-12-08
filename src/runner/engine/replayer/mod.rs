//! 快照基线重放模块门面：仅做子模块装配与公开 API 导出。

mod diff;
mod executor;
mod render;
mod request;
mod types;

pub use self::executor::ReplayExecutor;
pub use self::render::format_repro_hint;
pub use self::types::{ReplayEntryResult, ReplayReport};
