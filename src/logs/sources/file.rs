//! M0 C1-2（02-architecture-and-tech-choices.md §2.3 Tier 1 · `file://`）：本地/轮转文件逆向扫描。
//!
//! 算法（冻结）：按 64KB 块从文件尾部逆向读取（硬上限 2MB），逐行
//! `String::from_utf8_lossy` 解码（免疫 GBK/二进制乱码崩盘）；若最旧时间戳
//! 仍晚于 `start_ts - 5s` 且 `rotate_fallback = true`，探测同目录轮转文件
//! （`<name>.1` 或按 mtime 最近的 `<name>.*`）继续补读。

use crate::RupostError;
use crate::logs::correlate::correlate_and_filter;
use crate::logs::sources::LogSource;
use crate::logs::types::{LogFetchResult, LogQuery, LogSourceSpec};
use crate::security::redact::RedactionPolicy;
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// 逆向读块大小
const TAIL_BLOCK: u64 = 64 * 1024;
/// 单文件逆向读取硬上限
const MAX_TAIL_BYTES: u64 = 2 * 1024 * 1024;
/// 轮转补读判定余量：最旧时间戳仍晚于 start - 5s 时补读
const ROTATE_HEADROOM_SECS: i64 = 5;

/// Tier 1 文件源
pub struct FileLogSource {
    spec: LogSourceSpec,
    path: PathBuf,
}

impl FileLogSource {
    /// 从命名规格构造（`path` 必填；缺失属配置错误）
    pub fn from_spec(spec: LogSourceSpec) -> Result<Self, RupostError> {
        let Some(path) = spec.path.clone() else {
            return Err(RupostError::LogSourceError(format!(
                "文件日志源 {:?} 缺少 path 字段",
                spec.name
            )));
        };
        Ok(Self {
            spec,
            path: path.into(),
        })
    }

    /// 轮转候选：`<name>.1` 优先；其余同目录 `<name>.*`（不含当前文件）按
    /// mtime 新→旧排序。探测不到返回空表。
    pub fn rotation_candidates(path: &Path) -> Vec<PathBuf> {
        let Some(parent) = path.parent() else {
            return Vec::new();
        };
        let Some(file_name) = path.file_name().and_then(|f| f.to_str()) else {
            return Vec::new();
        };
        let mut cands: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
        // <name>.1 优先（logrotate 惯例）
        let dot_one = parent.join(format!("{file_name}.1"));
        if let Ok(meta) = std::fs::metadata(&dot_one) {
            cands.push((dot_one, meta.modified().unwrap_or(std::time::UNIX_EPOCH)));
        }
        // 其余 <name>.* 按 mtime 新→旧
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                if name == file_name
                    || name == format!("{file_name}.1")
                    || !name.starts_with(file_name)
                    || !name.contains('.')
                {
                    continue;
                }
                if let Ok(meta) = entry.metadata()
                    && meta.is_file()
                {
                    cands.push((
                        entry.path(),
                        meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                    ));
                }
            }
        }
        cands.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
        cands.into_iter().map(|(p, _)| p).collect()
    }

    /// 从尾部逆向读取至多 `max_bytes` 字节的**完整行**（按行边界对齐；损失性
    /// UTF-8 解码）。返回顺序 = 文件时序（旧 → 新）。
    pub fn read_tail_lines(path: &Path, max_bytes: u64) -> std::io::Result<Vec<String>> {
        let mut file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        let budget = max_bytes.min(len).min(MAX_TAIL_BYTES);
        let mut buf = Vec::with_capacity(budget as usize);
        let mut end = len;
        while buf.len() < budget as usize && end > 0 {
            let block_start = end.saturating_sub(TAIL_BLOCK);
            let take = usize::try_from(end - block_start).unwrap_or(0);
            file.seek(SeekFrom::Start(block_start))?;
            let mut block = vec![0u8; take];
            file.read_exact(&mut block)?;
            buf.splice(0..0, block); // 头插保持时序
            end = block_start;
        }
        // 首块可能截半行：丢掉第一段残行（对齐行边界；恰好从行首开始则不丢）
        let text = String::from_utf8_lossy(&buf).into_owned();
        let start_idx = if len > budget {
            text.find('\n').map(|i| i + 1).unwrap_or(0)
        } else {
            0
        };
        Ok(text[start_idx..].lines().map(|l| l.to_string()).collect())
    }
}

/// 行首时间戳解析：RFC3339（含 Z/偏移）优先；naive `YYYY-MM-DD HH:MM:SS(.fff)`
/// 按 `timezone` 配置解释（`utc` → UTC，`local` → 本地时区）。
pub fn parse_timestamp(text: &str, utc_assumed: bool) -> Option<DateTime<Utc>> {
    let (raw_ts, _rest) = crate::logs::correlate::strip_log_prefix(text);
    if let Some(ts) = raw_ts {
        return Some(ts);
    }
    // naive 形态（strip_log_prefix 只认 RFC3339；此处补本地格式）
    let trimmed = text.trim_start();
    let head: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | '.' | ' ' | 'T'))
        .collect::<String>()
        .trim_end()
        .to_string();
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&head, fmt) {
            return Some(if utc_assumed {
                Utc.from_utc_datetime(&naive)
            } else {
                let offset = chrono::Local.from_local_datetime(&naive).single();
                match offset {
                    Some(dt) => dt.with_timezone(&Utc),
                    None => Utc.from_utc_datetime(&naive), // 歧义/缺口回落 UTC
                }
            });
        }
    }
    None
}

impl LogSource for FileLogSource {
    fn name(&self) -> &str {
        &self.spec.name
    }

    fn fetch(&self, query: &LogQuery) -> LogFetchResult {
        let t0 = Instant::now();
        let rotate = self.spec.rotate_fallback.unwrap_or(false);
        let utc_assumed = self.spec.timezone.as_deref() == Some("utc");
        let mut collected: Vec<String> = Vec::new();

        let mut paths: Vec<PathBuf> = vec![self.path.clone()];
        if rotate {
            for cand in Self::rotation_candidates(&self.path) {
                paths.push(cand);
            }
        }

        // N13（AF-4b）：主路径缺件/不可读 = 来源错误（exit 2 面），不是「未命中」
        // （exit 1）——Agent 必须能区分「路径写错」与「没有事件」；轮转候选缺失
        // 仍静默跳过（补读语义）
        if let Err(e) = std::fs::metadata(&self.path) {
            let t0e = t0.elapsed().as_millis() as u64;
            return crate::logs::types::LogFetchResult {
                source_name: self.spec.name.clone(),
                status: crate::logs::types::LogFetchStatus::SourceError,
                match_mode: None,
                events: Vec::new(),
                truncated: false,
                elapsed_ms: t0e,
                concurrent_requests_in_window: None,
                warning: Some(format!(
                    "file:// {} 不可读（{e}）——请核对路径或权限",
                    self.path.display()
                )),
                dropped_error_events: None,
            };
        }

        for (i, p) in paths.iter().enumerate() {
            let Ok(lines) =
                Self::read_tail_lines(p, (query.max_bytes as u64).max(MAX_TAIL_BYTES / 2))
            else {
                continue;
            };
            if i > 0 {
                // 轮转段在时序上先于当前文件
                collected.splice(0..0, lines);
            } else {
                collected = lines;
            }
            // 轮转补读判定：最旧时间戳（旧 → 新顺序首条可解析者）晚于 start - 5s 则继续补读
            let oldest = collected
                .iter()
                .find_map(|l| parse_timestamp(l, utc_assumed));
            let enough = oldest
                .map(|o| o <= query.start_ts - chrono::Duration::seconds(ROTATE_HEADROOM_SECS))
                .unwrap_or(false);
            if enough {
                break;
            }
        }

        let raw_events = crate::logs::correlate::group_multiline(&collected);
        let policy = RedactionPolicy::builtin();
        let outcome = correlate_and_filter(&raw_events, query, resolve_slack(), &policy, 0);
        let (match_mode, events, truncated) =
            (outcome.match_mode, outcome.events, outcome.truncated);
        let dropped_error_events =
            crate::logs::types::dropped_error_count(outcome.dropped_error_events);
        let status = if match_mode.is_some() {
            crate::logs::types::LogFetchStatus::Matched
        } else {
            crate::logs::types::LogFetchStatus::NoMatch
        };
        LogFetchResult {
            source_name: self.spec.name.clone(),
            status,
            match_mode,
            events,
            truncated,
            elapsed_ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
            concurrent_requests_in_window: None,
            warning: None,
            dropped_error_events,
        }
    }
}

/// 进程内 slack 解析缓存（配置加载失败回落默认——取证不因配置问题放大故障）
fn resolve_slack() -> u32 {
    match crate::logs::resolve_logs_config() {
        Ok(cfg) => cfg.time_window_slack_secs,
        Err(_) => crate::logs::types::DEFAULT_TIME_WINDOW_SLACK_SECS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn ts_rfc(secs: i64) -> String {
        (Utc::now() - Duration::seconds(secs))
            .format("%Y-%m-%dT%H:%M:%S%.9fZ")
            .to_string()
    }

    #[test]
    fn tail_read_returns_full_lines_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("app.log");
        let body: String = (0..500)
            .map(|i| {
                format!(
                    "2026-12-04T10:{:02}:{:02}.000000000Z line-{i}\n",
                    i / 60,
                    i % 60
                )
            })
            .collect();
        std::fs::write(&p, &body).unwrap();
        let lines = FileLogSource::read_tail_lines(&p, 4096).unwrap();
        assert!(!lines.is_empty());
        // 行边界对齐：全部完整行（无半行残片）
        assert!(lines.iter().all(|l| l.starts_with("2026-12-04T10:")));
        // 时序保持（旧 → 新）
        // 时序保持：首行行号 < 末行行号（前缀同一秒格式下字节序即时间序）
        let first = lines.first().unwrap();
        let last = lines.last().unwrap();
        assert!(
            first <= last,
            "tail 读取必须保持时序: first={first:?} last={last:?}"
        );
    }

    /// 损失性解码：GBK/二进制字节不崩盘（lossy 占位）
    #[test]
    fn tail_read_lossy_on_binary_noise() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("bin.log");
        let mut bytes = b"2026-12-04T10:00:00Z ok\n".to_vec();
        bytes.extend([0xff, 0xfe, 0x81, 0x40]); // 非法 UTF-8
        bytes.extend(b"\n2026-12-04T10:00:01Z tail\n");
        std::fs::write(&p, &bytes).unwrap();
        let lines = FileLogSource::read_tail_lines(&p, 4096).unwrap();
        assert!(lines.len() >= 2);
        assert!(
            lines.iter().any(|l| l.contains('\u{fffd}')),
            "非法字节 lossy 化"
        );
    }

    /// 轮转探测：app.1 存在且按 mtime 参与候选；当前文件不在候选内
    #[test]
    fn rotation_candidates_find_dot_one() {
        let dir = tempfile::tempdir().unwrap();
        let cur = dir.path().join("app.log");
        let rot1 = dir.path().join("app.log.1");
        let rot2 = dir.path().join("app.log.2");
        std::fs::write(&cur, "c\n").unwrap();
        std::fs::write(&rot1, "1\n").unwrap();
        std::fs::write(&rot2, "2\n").unwrap();
        let cands = FileLogSource::rotation_candidates(&cur);
        assert!(cands.contains(&rot1));
        assert!(cands.contains(&rot2));
        assert!(!cands.contains(&cur), "当前文件不在候选内");
    }

    /// fetch 契约（真文件）：rid 命中 → Matched + ExactCorrelationId + 脱敏
    #[test]
    fn fetch_matches_by_request_id() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("app.log");
        let mut spec = LogSourceSpec::named("app");
        spec.path = Some(p.to_string_lossy().into_owned());
        spec.timezone = Some("utc".to_string());
        let src = FileLogSource::from_spec(spec).unwrap();
        std::fs::write(
            &p,
            format!(
                "{} GET /x rid-e2e-secret-X phone=13912345678\n{} noise line\n",
                ts_rfc(30),
                ts_rfc(29)
            ),
        )
        .unwrap();
        let now = Utc::now();
        let q = LogQuery {
            request_id: Some("rid-e2e-secret-X".to_string()),
            trace_id: None,
            start_ts: now - Duration::seconds(60),
            end_ts: now - Duration::seconds(20),
            method: "GET".to_string(),
            path: "/x".to_string(),
            status: Some(500),
            max_lines: 200,
            max_bytes: 65_536,
        };
        let out = src.fetch(&q);
        assert_eq!(out.status, crate::logs::types::LogFetchStatus::Matched);
        assert_eq!(
            out.match_mode,
            Some(crate::logs::types::LogMatchMode::ExactCorrelationId)
        );
        assert!(out.events[0].text.contains("rid-e2e-secret-X"));
        assert!(!out.events[0].text.contains("13912345678"), "PII 已掩码");
    }

    /// naive 本地格式时间戳按 timezone 配置解释（utc 臂）
    #[test]
    fn parse_naive_timestamp_with_timezone() {
        let line = "2026-12-04 10:00:00.123 hello";
        let parsed = parse_timestamp(line, true);
        assert!(parsed.is_some(), "naive utc 形态必须可解析");
        let with_prefix = format!("{} stdout F body", ts_rfc(5));
        assert!(parse_timestamp(&with_prefix, true).is_some());
    }
}
