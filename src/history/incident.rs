//! 故障复现包（Incident Bundle）领域工件（差异化执行计划 WP-3，Phase 1 主线）。
//!
//! 把既有高价值资产——掩码快照（`save_batch_snapshot`）、JSON 报告
//! （`report::json`）、安全写入原语（`security::fs`）——收束为一个稳定、
//! 脱敏、可重放、可移交的单一交付物；绝不重新执行请求、绝不复制源
//! Markdown/`.http`（避免字面凭据二次落盘）。
//!
//! 依赖边界：本模块属历史/工件层，可以依赖领域数据、报告 JSON 与安全原语；
//! 不得依赖 `cli`、`web`、`tui`。

use crate::Result;
use crate::history::model::MaskingMode;
use crate::history::snapshot_io::save_batch_snapshot;
use crate::report::json::report_json_with_secrets;
use crate::runner::types::TestResult;
use crate::security::fs::{publish_private_dir_atomically, write_private_file_atomic};
use crate::utils::path_guard::to_portable_relative_path;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// 工件完整性摘要（WP-R6）：只防传输损坏/无意篡改；防恶意篡改需密钥签名（登记不做）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactDigest {
    pub file: String,
    /// 64 位小写 hex sha256（编码写法复用 snapshot_io 的 format!("{b:02x}") 模式）
    pub sha256: String,
    pub bytes: u64,
}

/// 复现包 manifest 契约版本（Incident schema 1.0；只追加字段，不改字段语义）
pub const INCIDENT_SCHEMA_VERSION: &str = "1.0";

/// 复现包固定工件名集合（目录结构契约：三文件齐全方可交付）
pub struct IncidentArtifactNames;

impl IncidentArtifactNames {
    pub const MANIFEST: &'static str = "manifest.json";
    pub const REPORT: &'static str = "report.json";
    pub const SNAPSHOT: &'static str = "snapshot.json";
    /// M2（F-03/F-15）：脱敏可执行复现用例文件
    pub const REPRO: &'static str = "repro.http";
    /// 发布顺序无关；manifest 列出的固定核心数组（外部消费者据此校验完整性）
    pub const ALL: [&'static str; 3] = [Self::MANIFEST, Self::REPORT, Self::SNAPSHOT];
}

/// M2（F-15/Q15-A）：复现包归档日志工件元数据（Incident schema 1.0 追加字段）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LogArtifact {
    /// 包内相对 POSIX 路径，格式 `logs/<file_seq>-<req_seq>-<sanitized_src>.log`（1-based）
    pub file: String,
    /// 对应来源测试文件的规整路径
    pub file_path: String,
    /// 对应请求在文件内的 1-based 序号
    pub request_number: usize,
    /// 日志源名称
    pub source_name: String,
    /// 抓取状态（matched / no_match / source_error）
    pub status: String,
    /// 匹配模式（exact_correlation_id / time_window / raw_window）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_mode: Option<String>,
    /// 是否被预算或体积上限截断
    #[serde(default)]
    pub truncated: bool,
}

/// M2（F-15）：复现包 v2 扩展产物参数对象（由外层 `cli/suite_presenter` 注入，保持 DAG 零环）
#[derive(Debug, Clone, Default)]
pub struct IncidentExtras {
    /// 脱敏后的 `repro.http` 正文（含 `# Variables:` 头，绝不含明文凭据）
    pub repro_http: Option<String>,
    /// 待归档的日志工件列表 `(元数据, 已脱敏正文)`
    pub logs: Vec<(LogArtifact, String)>,
}

/// Q15-A：生成 1-based 归档日志相对路径 `logs/<file_seq>-<req_seq>-<sanitized_src>.log`。
/// 源名仅保留 `[A-Za-z0-9_-]`，其余字符归一为 `_`（空串回退 `log`）。
pub fn format_log_artifact_rel_path(
    file_seq: usize,
    request_number: usize,
    source_name: &str,
) -> String {
    let mut sanitized = String::with_capacity(source_name.len());
    let mut prev_underscore = false;
    for c in source_name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            sanitized.push(c);
            prev_underscore = false;
        } else if !prev_underscore {
            sanitized.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = sanitized.trim_matches('_');
    let src = if trimmed.is_empty() { "log" } else { trimmed };
    format!("logs/{file_seq}-{request_number}-{src}.log")
}

fn is_safe_bundle_rel_path(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('/')
        && !rel.contains('\\')
        && !rel
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
}

/// 复现包清单（Incident schema 1.0）：文件名、时间、来源、计数与脱敏声明。
///
/// 隐私契约：绝不写入变量值、Cookie、插件参数、绝对工作目录或 AI 输出——
/// `source_paths` 只承载选择器规整后的输入路径（经 `normalize_posix_path`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IncidentManifest {
    /// 契约版本，恒定 "1.0"
    pub schema_version: String,
    /// 工件生成时间（ISO 8601 UTC）
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// 来源路径列表（选择器规整后的相对展示路径）
    pub source_paths: Vec<String>,
    /// 运行环境标识（--env 提供时非空）
    pub environment: Option<String>,
    /// 请求总数
    pub total: usize,
    /// 失败数（不含 skipped；与 CLI 报告口径一致：`!success && !skipped`）
    pub failed: usize,
    /// 跳过数（不计入失败）
    pub skipped: usize,
    /// 固定工件文件名数组
    pub artifacts: Vec<String>,
    /// 脱敏声明：复现包强制 `secrets`（键名与显式值双重掩码，无关闭开关）
    pub masking: MaskingMode,
    /// 快照响应体录入上限（字节）
    pub max_snapshot_body_bytes: u64,
    /// WP-R6：工件完整性摘要（report/snapshot/repro.http/logs/*.log 全量登记；manifest 自身无法自含）
    #[serde(default)]
    pub artifact_digests: Vec<ArtifactDigest>,
    /// M2（F-03/F-15）：包内可执行脱敏复现用例文件名（通常为 `"repro.http"`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repro_file: Option<String>,
    /// M2（F-15）：归档日志工件元数据列表
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log_artifacts: Vec<LogArtifact>,
}

/// WP-R6：sha256 → 64 位小写 hex（NIST 向量单测锚定编码，防"实现与测试同错互证"）
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 从批处理结果计算 (total, failed, skipped) 纯函数：
/// 与 CLI 报告/Web 套件聚合同口径——`skipped` 不计入失败分母。
pub fn failure_counts(batch_results: &[(PathBuf, Vec<TestResult>)]) -> (usize, usize, usize) {
    let mut total = 0;
    let mut failed = 0;
    let mut skipped = 0;
    for (_, results) in batch_results {
        for r in results {
            total += 1;
            if r.skipped {
                skipped += 1;
            } else if !r.success {
                failed += 1;
            }
        }
    }
    (total, failed, skipped)
}

/// 从一次已完成的失败运行产出复现包目录（三文件齐全，整目录原子发布）。
///
/// 输入只接收已产生的 `batch_results`、`resolved_paths`、环境标识、显式
/// secret values、body 上限与目标路径——不重新执行任何请求。
///
/// 安全语义（WP-3 边界）：
/// - 快照强制掩码（`mask_secrets = true` + 显式值清单），manifest 声明
///   `masking = "secrets"`，绝不提供关闭脱敏的开关；
/// - 目标目录必须不存在（已存在/符号链接一律 `SecurityViolation`，拒绝覆盖）；
/// - 任一文件写入失败：最终目标不存在且无 staging 残留（fail-closed）；
/// - 包含整套非 teardown 交互（登录等依赖是回放的必要上下文，由调用方传入
///   的 `batch_results` 决定），不摘除"非失败请求"。
pub fn create_incident_bundle(
    batch_results: &[(PathBuf, Vec<TestResult>)],
    resolved_paths: &[String],
    environment: Option<&str>,
    secret_values: &[String],
    max_snapshot_body_bytes: usize,
    target_dir: &Path,
) -> Result<()> {
    create_incident_bundle_with_extras(
        batch_results,
        resolved_paths,
        environment,
        secret_values,
        max_snapshot_body_bytes,
        target_dir,
        None,
    )
}

/// M2（F-15）：支持注入脱敏 `repro.http` 与 `logs/<file_seq>-<req_seq>-<src>.log` 归档的复现包创建入口。
/// 所有扩展工件均经 `write_private_file_atomic` 落盘，并全量写入 `manifest.artifact_digests`。
pub fn create_incident_bundle_with_extras(
    batch_results: &[(PathBuf, Vec<TestResult>)],
    resolved_paths: &[String],
    environment: Option<&str>,
    secret_values: &[String],
    max_snapshot_body_bytes: usize,
    target_dir: &Path,
    extras: Option<&IncidentExtras>,
) -> Result<()> {
    let (total, failed, skipped) = failure_counts(batch_results);
    publish_private_dir_atomically(target_dir, |staging| {
        // 1. snapshot.json：复用既有黑匣子写入链路，强制掩码（Schema v1.0 不变）
        save_batch_snapshot(
            batch_results,
            resolved_paths,
            staging.join(IncidentArtifactNames::SNAPSHOT),
            true,
            secret_values,
            environment,
            max_snapshot_body_bytes,
        )?;

        // 2. report.json：复用 JSON 报告契约并应用显式 secret_values 脱敏（writer 注入式 → 缓冲 → 私有原子写入）
        let mut report_buf = Vec::new();
        report_json_with_secrets(batch_results, secret_values, &mut report_buf)?;
        write_private_file_atomic(&staging.join(IncidentArtifactNames::REPORT), &report_buf)?;

        // WP-R6：digests 先于 manifest 序列化计算（staging 字节 = 发布字节，rename 不改内容）
        let mut digests = Vec::new();
        for name in [
            IncidentArtifactNames::REPORT,
            IncidentArtifactNames::SNAPSHOT,
        ] {
            let bytes = fs::read(staging.join(name))?;
            digests.push(ArtifactDigest {
                file: name.to_string(),
                sha256: sha256_hex(&bytes),
                bytes: bytes.len() as u64,
            });
        }

        // 2.5 M2（F-15）：扩展产物（repro.http + logs/*.log）全量原子落盘并纳入 artifact_digests
        let mut repro_file = None;
        let mut log_artifacts = Vec::new();
        if let Some(extra) = extras {
            tracing::debug!(
                has_repro = extra.repro_http.is_some(),
                log_count = extra.logs.len(),
                "writing incident bundle extras"
            );
            if let Some(repro_content) = &extra.repro_http {
                let bytes = repro_content.as_bytes();
                write_private_file_atomic(&staging.join(IncidentArtifactNames::REPRO), bytes)?;
                digests.push(ArtifactDigest {
                    file: IncidentArtifactNames::REPRO.to_string(),
                    sha256: sha256_hex(bytes),
                    bytes: bytes.len() as u64,
                });
                repro_file = Some(IncidentArtifactNames::REPRO.to_string());
            }
            if !extra.logs.is_empty() {
                let logs_dir = staging.join("logs");
                fs::create_dir_all(&logs_dir)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&logs_dir, fs::Permissions::from_mode(0o700))?;
                }
                let mut seen_log_paths: std::collections::HashMap<String, usize> =
                    std::collections::HashMap::new();
                for (artifact, content) in &extra.logs {
                    if !is_safe_bundle_rel_path(&artifact.file)
                        || !artifact.file.starts_with("logs/")
                    {
                        return Err(crate::RupostError::SecurityViolation(format!(
                            "非法日志归档相对路径: {}",
                            artifact.file
                        )));
                    }
                    // 审查 P1-3：同名日志源或清洗碰撞自动消歧，避免静默覆写与 artifact_digests 重复自相矛盾
                    let count = seen_log_paths.entry(artifact.file.clone()).or_insert(0);
                    *count += 1;
                    let unique_rel = if *count == 1 {
                        artifact.file.clone()
                    } else if let Some(stem) = artifact.file.strip_suffix(".log") {
                        format!("{stem}-{count}.log")
                    } else {
                        format!("{}-{count}", artifact.file)
                    };
                    if *count > 1 {
                        tracing::debug!(
                            original = %artifact.file,
                            disambiguated = %unique_rel,
                            "disambiguated colliding incident log archive path"
                        );
                    }
                    let mut stored_artifact = artifact.clone();
                    stored_artifact.file = unique_rel.clone();
                    let bytes = content.as_bytes();
                    write_private_file_atomic(&staging.join(&unique_rel), bytes)?;
                    digests.push(ArtifactDigest {
                        file: unique_rel,
                        sha256: sha256_hex(bytes),
                        bytes: bytes.len() as u64,
                    });
                    log_artifacts.push(stored_artifact);
                }
            }
        }

        // 3. manifest.json 最后写（完整性声明以全部工件已落盘为前提）
        let cwd = std::env::current_dir().unwrap_or_default();
        let manifest = IncidentManifest {
            schema_version: INCIDENT_SCHEMA_VERSION.to_string(),
            created_at: Utc::now(),
            source_paths: resolved_paths
                .iter()
                .map(|p| to_portable_relative_path(p, &cwd))
                .collect(),
            environment: environment.map(str::to_string),
            total,
            failed,
            skipped,
            artifacts: IncidentArtifactNames::ALL
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            masking: MaskingMode::Secrets,
            max_snapshot_body_bytes: max_snapshot_body_bytes as u64,
            artifact_digests: digests,
            repro_file,
            log_artifacts,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        write_private_file_atomic(
            &staging.join(IncidentArtifactNames::MANIFEST),
            &manifest_bytes,
        )?;
        Ok(())
    })
}

/// M0 C1-4（W21 完整性门）：打开 incident 复现包——缺件/篡改即拒绝（exit 2 类
/// IncidentBundleError，指名文件），通过则返回 snapshot 路径供 replay。
///
/// 校验序：report.json 在场（缺 → 指名）→ snapshot.json 在场（缺 → 指名）→
/// snapshot.json sha256 对齐 manifest.artifact_digests（篡改 → 指名）。
pub fn open_incident_bundle(dir: &std::path::Path) -> crate::Result<std::path::PathBuf> {
    use crate::RupostError;
    let report_path = dir.join(IncidentArtifactNames::REPORT);
    if !report_path.exists() {
        return Err(RupostError::IncidentBundleError(format!(
            "复现包缺件: {}（不完整的包无法回放，请用 --incident-out 重新生成）",
            report_path.display()
        )));
    }
    let snapshot_path = dir.join(IncidentArtifactNames::SNAPSHOT);
    if !snapshot_path.exists() {
        return Err(RupostError::IncidentBundleError(format!(
            "复现包缺件: {}（不完整的包无法回放，请用 --incident-out 重新生成）",
            snapshot_path.display()
        )));
    }
    let manifest_path = dir.join("manifest.json");
    let manifest_raw = std::fs::read_to_string(&manifest_path).map_err(|e| {
        RupostError::IncidentBundleError(format!(
            "复现包 manifest 不可读（{}）: {e}",
            manifest_path.display()
        ))
    })?;
    let manifest: IncidentManifest = serde_json::from_str(&manifest_raw).map_err(|e| {
        RupostError::IncidentBundleError(format!(
            "复现包 manifest 损坏（{}）: {e}",
            manifest_path.display()
        ))
    })?;
    let snapshot_bytes = std::fs::read(&snapshot_path)?;
    let actual = sha256_hex(&snapshot_bytes);
    let recorded = manifest
        .artifact_digests
        .iter()
        .find(|d| d.file == IncidentArtifactNames::SNAPSHOT)
        .map(|d| d.sha256.as_str());
    match recorded {
        Some(expected) if expected == actual => {}
        Some(expected) => {
            return Err(RupostError::IncidentBundleError(format!(
                "复现包工件被篡改: {}（sha256 期望 {expected}，实际 {actual}）",
                snapshot_path.display()
            )));
        }
        None => return Ok(snapshot_path), // 旧 schema 无 digests——不做完整性裁决
    }
    // 特征化 A（AF-3d）：manifest 登记的**全部**产物逐一校验——旧实现只验
    // snapshot.json，被篡改的 report.json 静默放行（外部审计特征化 A 实证）
    for digest in &manifest.artifact_digests {
        if digest.file == IncidentArtifactNames::SNAPSHOT {
            continue; // 已验
        }
        if !is_safe_bundle_rel_path(&digest.file) {
            return Err(RupostError::IncidentBundleError(format!(
                "复现包 manifest 包含非法工件路径: {}",
                digest.file
            )));
        }
        let path = dir.join(&digest.file);
        // 审查 R1：登记产物缺件/不可读 = 证据灭失，与篡改同级指名拦截——绝不静默跳过
        let bytes = std::fs::read(&path).map_err(|e| {
            RupostError::IncidentBundleError(format!(
                "复现包缺件或不可读: {}（manifest 已登记，{e}）",
                path.display()
            ))
        })?;
        let actual = sha256_hex(&bytes);
        if actual != digest.sha256 {
            return Err(RupostError::IncidentBundleError(format!(
                "复现包工件被篡改: {}（sha256 期望 {}，实际 {actual}）",
                path.display(),
                digest.sha256
            )));
        }
    }
    // 审查 P2-3：交叉校验 manifest 声明的扩展工件（repro_file / log_artifacts）均在 artifact_digests 中登记
    if let Some(ref repro) = manifest.repro_file
        && !manifest.artifact_digests.iter().any(|d| d.file == *repro)
    {
        return Err(RupostError::IncidentBundleError(format!(
            "复现包 manifest 声明了 repro_file ({repro}) 但缺少完整性摘要登记"
        )));
    }
    for log_art in &manifest.log_artifacts {
        if !manifest
            .artifact_digests
            .iter()
            .any(|d| d.file == log_art.file)
        {
            return Err(RupostError::IncidentBundleError(format!(
                "复现包 manifest 声明了日志工件 ({}) 但缺少完整性摘要登记",
                log_art.file
            )));
        }
    }
    Ok(snapshot_path)
}

#[cfg(test)]
mod tests {
    /// M0 C1-4（W21 门守护）：完整包放行 / 缺 report 指名 / 缺 snapshot 指名 /
    /// 篡改指名。反假守护：删 digest 比对臂 → 篡改臂红。
    #[test]
    fn open_incident_bundle_integrity_gate() {
        use crate::runner::types::TestResult;
        use std::path::PathBuf;
        let dir = tempfile::tempdir().unwrap();
        let failed = TestResult::error(
            1,
            Some("boom".to_string()),
            "GET".to_string(),
            "http://127.0.0.1:9/x".to_string(),
            "boom".to_string(),
            std::time::Duration::from_millis(1),
        );
        let bundle = dir.path().join("inc");
        create_incident_bundle(
            &[(PathBuf::from("boom.http"), vec![failed])],
            &["boom.http".to_string()],
            None,
            &[],
            4096,
            &bundle,
        )
        .unwrap();

        // 完整包 → 放行并指向 snapshot
        let opened = open_incident_bundle(&bundle).unwrap();
        assert!(opened.ends_with("snapshot.json"));

        // 缺 report → 指名 report.json
        let d2 = dir.path().join("inc_missing");
        std::fs::create_dir_all(&d2).unwrap();
        std::fs::copy(bundle.join("snapshot.json"), d2.join("snapshot.json")).unwrap();
        let err = open_incident_bundle(&d2).unwrap_err();
        assert!(err.to_string().contains("report.json"), "{err}");

        // 篡改 snapshot → 指名 snapshot.json
        let d3 = dir.path().join("inc_tampered");
        std::fs::create_dir_all(&d3).unwrap();
        for f in ["manifest.json", "report.json", "snapshot.json"] {
            std::fs::copy(bundle.join(f), d3.join(f)).unwrap();
        }
        let mut raw = std::fs::read(d3.join("snapshot.json")).unwrap();
        let last = raw.len() - 1;
        raw[last] = raw[last].wrapping_add(1);
        std::fs::write(d3.join("snapshot.json"), &raw).unwrap();
        let err = open_incident_bundle(&d3).unwrap_err();
        assert!(err.to_string().contains("snapshot.json"), "{err}");
        assert!(
            err.to_string().contains("sha256"),
            "篡改错误须载明证据: {err}"
        );

        // 特征化 A（AF-3d）：篡改 report.json → 同样指名拦截（manifest 已记录其
        // sha256，旧实现只验 snapshot 导致 report 静默放行）
        let d4 = dir.path().join("inc_tampered_report");
        std::fs::create_dir_all(&d4).unwrap();
        for f in ["manifest.json", "report.json", "snapshot.json"] {
            std::fs::copy(bundle.join(f), d4.join(f)).unwrap();
        }
        let mut raw = std::fs::read(d4.join("report.json")).unwrap();
        let last = raw.len() - 1;
        raw[last] = raw[last].wrapping_add(1);
        std::fs::write(d4.join("report.json"), &raw).unwrap();
        let err = open_incident_bundle(&d4).unwrap_err();
        assert!(err.to_string().contains("report.json"), "{err}");
        assert!(
            err.to_string().contains("sha256"),
            "篡改错误须载明证据: {err}"
        );

        // 审查 R1（fail-closed 收口）：manifest 登记的产物缺件 → 指名拦截，
        // 绝不静默跳过（schema 演进加新工件时，缺件=证据灭失，按篡改同级处理）
        let d5 = dir.path().join("inc_missing_listed");
        std::fs::create_dir_all(&d5).unwrap();
        for f in ["manifest.json", "report.json", "snapshot.json"] {
            std::fs::copy(bundle.join(f), d5.join(f)).unwrap();
        }
        let mut manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(d5.join("manifest.json")).unwrap())
                .unwrap();
        manifest["artifact_digests"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "file": "repro.http",
                "sha256": "0".repeat(64),
                "bytes": 1,
            }));
        std::fs::write(
            d5.join("manifest.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        let err = open_incident_bundle(&d5).unwrap_err();
        assert!(
            err.to_string().contains("repro.http"),
            "登记产物缺件必须指名: {err}"
        );
    }

    use super::*;
    use crate::error::RupostError;
    use crate::history::model::ExecutionSnapshotFile;
    use crate::history::snapshot_io::read_execution_snapshot;
    use crate::http::Response as HttpResponse;
    use reqwest::header::HeaderMap;
    use std::slice;
    use std::time::Duration;
    use tempfile::TempDir;

    /// 表驱动锁定计数口径：空输入、纯失败、skipped、混合、多文件
    #[test]
    fn test_failure_counts_table() {
        fn fail(n: usize) -> TestResult {
            TestResult::error(
                n,
                None,
                "GET".into(),
                "http://x/y".into(),
                "boom".into(),
                Duration::from_millis(1),
            )
        }
        let skipped = |n: usize| TestResult::skipped(n, None, "GET".into(), "http://x/y".into());
        let ok = |n: usize| {
            TestResult::success(
                n,
                None,
                "GET".into(),
                "http://x/y".into(),
                HttpResponse::new(
                    200,
                    HeaderMap::new(),
                    String::new(),
                    Duration::from_millis(1),
                    Duration::ZERO,
                    Duration::ZERO,
                )
                .unwrap(),
            )
        };

        type Batch = Vec<(PathBuf, Vec<TestResult>)>;
        let empty: Batch = Vec::new();
        let cases: Vec<(Batch, (usize, usize, usize), &str)> = vec![
            (empty, (0, 0, 0), "empty"),
            (
                vec![(PathBuf::from("a.http"), vec![fail(1), fail(2)])],
                (2, 2, 0),
                "pure failures",
            ),
            (
                vec![(PathBuf::from("a.http"), vec![skipped(1)])],
                (1, 0, 1),
                "skipped not failed",
            ),
            (
                vec![(PathBuf::from("a.http"), vec![fail(1), skipped(2), ok(3)])],
                (3, 1, 1),
                "mixed",
            ),
            (
                vec![
                    (PathBuf::from("a.http"), vec![fail(1)]),
                    (PathBuf::from("b.http"), vec![ok(1), fail(2)]),
                ],
                (3, 2, 0),
                "multi file",
            ),
        ];
        for (input, expected, name) in cases {
            assert_eq!(failure_counts(&input), expected, "case: {name}");
        }
    }

    /// NIST FIPS-180 已知向量：锚定 hex 编码（独立于实现的算法/编码正确性证明，
    /// 消除"测试与实现共用 sha2 + 同编码写法"的同错互证盲区——子代理审查 P2）
    #[test]
    fn test_sha256_hex_nist_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// manifest 序列化契约：字段集合精确（只增不改），取值符合 schema 1.0
    #[test]
    fn test_manifest_schema_fields_exact_contract() {
        let manifest = IncidentManifest {
            schema_version: INCIDENT_SCHEMA_VERSION.to_string(),
            created_at: chrono::Utc::now(),
            source_paths: vec!["payments.http".to_string()],
            environment: None,
            total: 3,
            failed: 1,
            skipped: 1,
            artifacts: IncidentArtifactNames::ALL
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            masking: MaskingMode::Secrets,
            max_snapshot_body_bytes: 4096,
            artifact_digests: vec![ArtifactDigest {
                file: "snapshot.json".to_string(),
                sha256: "ab".repeat(32),
                bytes: 128,
            }],
            repro_file: None,
            log_artifacts: Vec::new(),
        };
        let v: serde_json::Value = serde_json::to_value(&manifest).unwrap();
        let expected_keys = [
            "schema_version",
            "created_at",
            "source_paths",
            "environment",
            "total",
            "failed",
            "skipped",
            "artifacts",
            "masking",
            "max_snapshot_body_bytes",
            "artifact_digests",
        ];
        let obj = v.as_object().expect("manifest must serialize to object");
        assert_eq!(
            obj.len(),
            expected_keys.len(),
            "field set must match contract exactly: {:?}",
            obj.keys()
        );
        for k in expected_keys {
            assert!(obj.contains_key(k), "missing contract field: {k}");
        }
        assert_eq!(v["schema_version"], "1.0");
        assert_eq!(v["masking"], "secrets");
        assert_eq!(
            v["artifacts"],
            serde_json::json!(["manifest.json", "report.json", "snapshot.json"])
        );
        assert!(v["environment"].is_null());
        assert_eq!(v["max_snapshot_body_bytes"], 4096);
    }

    /// 工件名集合稳定契约（目录结构是外部契约，改动即破坏消费者）
    #[test]
    fn test_artifact_names_stable() {
        assert_eq!(
            IncidentArtifactNames::ALL,
            ["manifest.json", "report.json", "snapshot.json"]
        );
    }

    /// 端到端（领域层）：合成失败结果 → 三文件齐全、masking=secrets、
    /// snapshot 可解析为 Schema v1.0 且 secret 值被掩码
    #[test]
    fn test_create_incident_bundle_end_to_end() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("incident");

        let failing = TestResult::error(
            1,
            Some("charge".into()),
            "POST".into(),
            "http://127.0.0.1:1/charge".into(),
            "connection refused".into(),
            Duration::from_millis(5),
        );
        let batch = vec![(PathBuf::from("payments.http"), vec![failing])];
        let secret = "super-secret-token-xyz";

        create_incident_bundle(
            &batch,
            &["payments.http".to_string()],
            Some("staging"),
            slice::from_ref(&secret.to_string()),
            4096,
            &target,
        )
        .unwrap();

        // 三文件齐全 + 0600/0700
        for name in IncidentArtifactNames::ALL {
            assert!(target.join(name).is_file(), "missing artifact: {name}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            let file_mode = fs::metadata(target.join("manifest.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
        }

        // manifest 契约
        let manifest_bytes = fs::read(target.join("manifest.json")).unwrap();
        let manifest: IncidentManifest = serde_json::from_slice(&manifest_bytes).unwrap();
        assert_eq!(manifest.schema_version, "1.0");
        assert_eq!(manifest.masking, MaskingMode::Secrets);
        assert_eq!(manifest.total, 1);
        assert_eq!(manifest.failed, 1);
        assert_eq!(manifest.skipped, 0);
        assert_eq!(manifest.environment.as_deref(), Some("staging"));
        assert_eq!(manifest.source_paths, vec!["payments.http"]);

        // snapshot 可被既有读取链路消费，且为掩码形态
        let snapshot: ExecutionSnapshotFile =
            read_execution_snapshot(target.join("snapshot.json")).unwrap();
        assert_eq!(snapshot.schema_version, "1.0");
        assert_eq!(snapshot.masking, MaskingMode::Secrets);
        assert_eq!(snapshot.environment.as_deref(), Some("staging"));

        // 显式 secret 值绝不落盘（三文件逐一验证）
        for name in IncidentArtifactNames::ALL {
            let content = fs::read(target.join(name)).unwrap();
            let content = String::from_utf8_lossy(&content);
            assert!(
                !content.contains(secret),
                "secret leaked into {name}: {content}"
            );
        }
    }

    /// 目标已存在：拒绝覆盖且既有内容原样（复用安全原语的 fail-closed 契约）
    #[test]
    fn test_create_incident_bundle_refuses_existing_target() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("incident");
        fs::create_dir(&target).unwrap();
        let sentinel = target.join("sentinel.txt");
        fs::write(&sentinel, b"keep-me").unwrap();

        let batch: Vec<(PathBuf, Vec<TestResult>)> = vec![(
            PathBuf::from("a.http"),
            vec![TestResult::error(
                1,
                None,
                "GET".into(),
                "http://x".into(),
                "e".into(),
                Duration::from_millis(1),
            )],
        )];
        let err = create_incident_bundle(&batch, &["a.http".to_string()], None, &[], 4096, &target)
            .unwrap_err();
        assert!(matches!(err, RupostError::SecurityViolation(_)), "{err:?}");
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep-me");
        for name in IncidentArtifactNames::ALL {
            assert!(!target.join(name).exists(), "no artifact may be written");
        }
    }

    /// Q15-A 契约：1-based 日志归档路径与源名字符清洗
    #[test]
    fn test_format_log_artifact_rel_path_contract() {
        assert_eq!(
            format_log_artifact_rel_path(1, 2, "app.log"),
            "logs/1-2-app_log.log"
        );
        assert_eq!(
            format_log_artifact_rel_path(2, 3, "svc/api"),
            "logs/2-3-svc_api.log"
        );
        assert_eq!(
            format_log_artifact_rel_path(1, 1, "---"),
            "logs/1-1----.log"
        );
    }

    /// M2（F-15/Q15-A）：复现包 v2 注入 repro.http + logs/*.log，全量入 artifact_digests，
    /// open_incident_bundle 放行完整包并拦截 logs/*.log 篡改
    #[test]
    fn test_create_incident_bundle_with_extras_digests_and_tamper_gate() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("inc_v2");

        let failing = TestResult::error(
            2,
            Some("ship".into()),
            "POST".into(),
            "http://example.invalid/orders/ship".into(),
            "500 internal error".into(),
            Duration::from_millis(8),
        );
        let batch = vec![(PathBuf::from("orders.http"), vec![failing])];

        let log_rel = format_log_artifact_rel_path(1, 2, "order-svc");
        let extras = IncidentExtras {
            repro_http: Some(
                "# Variables: base_url\n\n### POST /orders/ship\nPOST {{base_url}}/orders/ship\n"
                    .to_string(),
            ),
            logs: vec![(
                LogArtifact {
                    file: log_rel.clone(),
                    file_path: "orders.http".to_string(),
                    request_number: 2,
                    source_name: "order-svc".to_string(),
                    status: "matched".to_string(),
                    match_mode: Some("exact_correlation_id".to_string()),
                    truncated: false,
                },
                "[logs] source=order-svc\nERROR failure\n".to_string(),
            )],
        };

        create_incident_bundle_with_extras(
            &batch,
            &["orders.http".to_string()],
            Some("staging"),
            &[],
            4096,
            &target,
            Some(&extras),
        )
        .unwrap();

        assert!(target.join("repro.http").is_file());
        assert!(target.join(&log_rel).is_file());

        let manifest: IncidentManifest =
            serde_json::from_slice(&fs::read(target.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest.repro_file.as_deref(), Some("repro.http"));
        assert_eq!(manifest.log_artifacts.len(), 1);
        assert_eq!(manifest.log_artifacts[0].file, log_rel);
        assert!(
            manifest
                .artifact_digests
                .iter()
                .any(|d| d.file == "repro.http")
        );
        assert!(manifest.artifact_digests.iter().any(|d| d.file == log_rel));
        assert!(open_incident_bundle(&target).is_ok());

        fs::write(target.join(&log_rel), "tampered log").unwrap();
        let err = open_incident_bundle(&target).unwrap_err();
        assert!(err.to_string().contains(&log_rel), "{err}");
        assert!(err.to_string().contains("sha256"), "{err}");
    }

    /// 审查 P1-3 + P2-3 回归：同名日志归档路径自动消歧不覆写，且 manifest 声明缺摘要时拦截
    #[test]
    fn test_incident_bundle_log_path_collision_disambiguated_and_cross_checked() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("inc_dup_logs");
        let failing = TestResult::error(
            1,
            Some("boom".into()),
            "GET".into(),
            "http://example.invalid/x".into(),
            "500".into(),
            Duration::from_millis(2),
        );
        let batch = vec![(PathBuf::from("x.http"), vec![failing])];

        let dup_rel = format_log_artifact_rel_path(1, 1, "app.log");
        let dup_rel2 = format_log_artifact_rel_path(1, 1, "app_log");
        assert_eq!(dup_rel, dup_rel2);

        let extras = IncidentExtras {
            repro_http: None,
            logs: vec![
                (
                    LogArtifact {
                        file: dup_rel.clone(),
                        file_path: "x.http".to_string(),
                        request_number: 1,
                        source_name: "app.log".to_string(),
                        status: "matched".to_string(),
                        match_mode: None,
                        truncated: false,
                    },
                    "first log body\n".to_string(),
                ),
                (
                    LogArtifact {
                        file: dup_rel2,
                        file_path: "x.http".to_string(),
                        request_number: 1,
                        source_name: "app_log".to_string(),
                        status: "matched".to_string(),
                        match_mode: None,
                        truncated: false,
                    },
                    "second log body\n".to_string(),
                ),
            ],
        };

        create_incident_bundle_with_extras(
            &batch,
            &["x.http".to_string()],
            None,
            &[],
            4096,
            &target,
            Some(&extras),
        )
        .unwrap();

        assert!(open_incident_bundle(&target).is_ok());
        assert_eq!(
            fs::read_to_string(target.join("logs/1-1-app_log.log")).unwrap(),
            "first log body\n"
        );
        assert_eq!(
            fs::read_to_string(target.join("logs/1-1-app_log-2.log")).unwrap(),
            "second log body\n"
        );

        let manifest_path = target.join("manifest.json");
        let mut mv: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        mv["repro_file"] = serde_json::json!("repro.http");
        fs::write(&manifest_path, serde_json::to_vec_pretty(&mv).unwrap()).unwrap();
        let err = open_incident_bundle(&target).unwrap_err();
        assert!(err.to_string().contains("repro.http"), "{err}");
    }

    /// F5-a 端到端回归：传入本机绝对 source_paths 时，manifest.json 不得泄漏绝对路径前缀
    #[test]
    fn test_incident_manifest_sanitizes_absolute_source_paths() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("inc-abs");
        let abs_suite = "/Users/alice/private_workspace/chain.http".to_string();
        let failing = TestResult::error(
            1,
            Some("step1".into()),
            "POST".into(),
            "http://127.0.0.1:1/orders".into(),
            "connection refused".into(),
            Duration::from_millis(5),
        );
        let batch = vec![(PathBuf::from(&abs_suite), vec![failing])];

        create_incident_bundle(&batch, &[abs_suite], None, &[], 4096, &target).unwrap();

        let manifest: IncidentManifest =
            serde_json::from_slice(&fs::read(target.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest.source_paths, vec!["chain.http"]);
        assert!(
            !manifest.source_paths[0].contains("alice"),
            "manifest.source_paths must not leak host absolute path: {:?}",
            manifest.source_paths
        );
    }
}
