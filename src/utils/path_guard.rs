//! 路径围栏判定：从 runner 的 DAG 沙箱提取的共用实现（DRY）。
//! 词法前缀比较——调用方必须先 canonicalize，否则 `..` 段会逃逸判定。

use std::fs;
use std::path::{Path, PathBuf};

/// 判定 path 是否落在任一根之下。这是正确性护栏而非安全边界（对网络零限制）。
pub fn is_within_roots(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

/// 将文件路径或相对路径统一规范化为跨平台标准的 POSIX 正斜杠字符串（彻底抹平 Windows 反斜杠差异）。
pub fn normalize_posix_path(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().replace('\\', "/")
}

fn is_portable_absolute_path(p: &Path, norm_posix: &str) -> bool {
    let bytes = norm_posix.as_bytes();
    p.is_absolute()
        || p.has_root()
        || norm_posix.starts_with('/')
        || (bytes.get(1) == Some(&b':') && bytes.first().is_some_and(u8::is_ascii_alphabetic))
}

fn strip_single_base(norm_path: &str, norm_base: &str) -> Option<String> {
    let trimmed = norm_base.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let rest = norm_path.strip_prefix(trimmed)?.strip_prefix('/')?;
    (!rest.is_empty()).then(|| rest.to_string())
}

fn strip_base_prefix_str(norm_path: &str, base_dir: &Path) -> Option<String> {
    let norm_base = normalize_posix_path(base_dir);
    if let Some(rel) = strip_single_base(norm_path, &norm_base) {
        return Some(rel);
    }
    // 懒加载 canonicalize：仅当直接前缀未命中时才解析符号链接（如 macOS /var -> /private/var）
    let canon_base = normalize_posix_path(fs::canonicalize(base_dir).ok()?);
    (canon_base != norm_base)
        .then(|| strip_single_base(norm_path, &canon_base))
        .flatten()
}

/// 尝试将 `path` 相对 `base_dir`（含 `canonicalize` 符号链接解析）剥离为 POSIX 相对路径；
/// 若 `path` 不在 `base_dir` 之下则返回 `None`。
pub fn strip_base_prefix(path: impl AsRef<Path>, base_dir: impl AsRef<Path>) -> Option<String> {
    let norm_p = normalize_posix_path(path.as_ref());
    strip_base_prefix_str(&norm_p, base_dir.as_ref())
}

/// 尝试将 `path` 相对当前工作目录（`cwd`）转为 POSIX 相对路径；
/// 返回 `(展示路径, 是否成功相对化)`：无法相对化时回退为 `normalize_posix_path(path)` 并返回 `false`。
pub fn display_relative_to_cwd(path: impl AsRef<Path>) -> (String, bool) {
    let norm_p = normalize_posix_path(path.as_ref());
    match std::env::current_dir()
        .ok()
        .and_then(|cwd| strip_base_prefix_str(&norm_p, &cwd))
    {
        Some(rel) => (rel, true),
        None => (norm_p, false),
    }
}

/// F5-a SSOT：将待写入可分享工件（如复现包 `manifest.json`）的路径转为可移植相对 POSIX 路径。
/// - 相对路径：直接经 `normalize_posix_path` 规整；
/// - 绝对路径（兼容 Unix `/` 与 Windows 盘符 `C:\`）：优先剥离 `base_dir`（含 `canonicalize`）；
/// - 不在 `base_dir` 下：安全降级仅保留文件名，杜绝本机用户名与目录结构泄漏。
pub fn to_portable_relative_path(path: impl AsRef<Path>, base_dir: impl AsRef<Path>) -> String {
    let p = path.as_ref();
    let norm_p = normalize_posix_path(p);
    if !is_portable_absolute_path(p, &norm_p) {
        return norm_p;
    }
    if let Some(rel) = strip_base_prefix_str(&norm_p, base_dir.as_ref()) {
        return rel;
    }
    norm_p
        .rsplit('/')
        .find(|seg| !seg.is_empty())
        .map(str::to_string)
        .unwrap_or(norm_p)
}

/// 支持的活文档扩展名白名单（大小写不敏感）
pub const LIVE_DOC_EXTENSIONS: &[&str] = &["http", "md", "markdown"];

/// 支持的 Markdown 活文档扩展名白名单（大小写不敏感）
pub const MARKDOWN_DOC_EXTENSIONS: &[&str] = &["md", "markdown"];

fn has_any_extension(path: &Path, exts: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| exts.iter().any(|&e| e.eq_ignore_ascii_case(ext)))
        .unwrap_or(false)
}

/// 判定给定路径或文件名是否为受支持的活文档（.http / .md，大小写不敏感）。
pub fn is_live_doc(path: impl AsRef<Path>) -> bool {
    has_any_extension(path.as_ref(), LIVE_DOC_EXTENSIONS)
}

/// 判定给定路径是否为 Markdown 活文档（.md / .markdown，大小写不敏感）。
pub fn is_markdown_doc(path: impl AsRef<Path>) -> bool {
    has_any_extension(path.as_ref(), MARKDOWN_DOC_EXTENSIONS)
}

/// 判定给定路径是否为 .http 文件（大小写不敏感）。
pub fn is_http_doc(path: impl AsRef<Path>) -> bool {
    has_any_extension(path.as_ref(), &["http"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_within_roots() {
        let roots = vec![PathBuf::from("/w/a"), PathBuf::from("/w/b")];
        assert!(is_within_roots(Path::new("/w/a/x.http"), &roots));
        assert!(is_within_roots(Path::new("/w/b/sub/y.http"), &roots));
        assert!(!is_within_roots(Path::new("/w/c/z.http"), &roots));
        assert!(!is_within_roots(Path::new("/w"), &roots)); // 根自身不算
    }

    #[test]
    fn test_normalize_posix_path_table() {
        let cases = [
            ("api/spec.md", "api/spec.md"),
            ("api\\spec.md", "api/spec.md"),
            ("a\\b/c\\d.http", "a/b/c/d.http"),
            ("C:\\project\\test.http", "C:/project/test.http"),
            ("", ""),
            ("simple.md", "simple.md"),
        ];

        for (input, expected) in cases {
            assert_eq!(
                normalize_posix_path(Path::new(input)),
                expected,
                "input: {input}"
            );
        }
    }

    #[test]
    fn test_to_portable_relative_path_strips_base_and_falls_back_to_filename() {
        let base = Path::new("/workspace/project");
        assert_eq!(
            to_portable_relative_path(Path::new("/workspace/project/suites/chain.http"), base),
            "suites/chain.http"
        );
        assert_eq!(
            to_portable_relative_path(Path::new("/Users/alice/other/secret.http"), base),
            "secret.http",
            "absolute path outside base_dir must fall back to filename only"
        );
        assert_eq!(
            to_portable_relative_path(Path::new("api\\orders.http"), base),
            "api/orders.http"
        );
        // 跨平台守护：Windows 盘符路径在 Unix 上也必须剥离为仅文件名
        assert_eq!(
            to_portable_relative_path(Path::new(r"C:\Users\alice\secret.http"), base),
            "secret.http"
        );
        assert_eq!(
            to_portable_relative_path(
                Path::new(r"C:\workspace\project\suites\chain.http"),
                Path::new(r"C:\workspace\project")
            ),
            "suites/chain.http"
        );
        assert_eq!(
            strip_base_prefix(Path::new("/workspace/project/suites/chain.http"), base),
            Some("suites/chain.http".to_string())
        );
        assert_eq!(
            strip_base_prefix(Path::new("/Users/alice/other/secret.http"), base),
            None
        );
        let cwd = std::env::current_dir().unwrap();
        let sample_in_cwd = cwd.join("src").join("lib.rs");
        assert_eq!(
            display_relative_to_cwd(&sample_in_cwd),
            ("src/lib.rs".to_string(), true)
        );
        assert_eq!(
            display_relative_to_cwd(Path::new("/nonexistent-outside-cwd/x.http")),
            ("/nonexistent-outside-cwd/x.http".to_string(), false)
        );
    }

    #[test]
    fn test_is_live_doc_table() {
        let cases = [
            ("test.http", true),
            ("test.HTTP", true),
            ("test.md", true),
            ("test.Md", true),
            ("spec.MD", true),
            ("doc.markdown", true),
            ("DOC.MARKDOWN", true),
            ("sub/dir/api.http", true),
            ("test.json", false),
            ("test.txt", false),
            ("test", false),
            ("", false),
        ];

        for (input, expected) in cases {
            assert_eq!(is_live_doc(Path::new(input)), expected, "case: {input}");
        }
    }

    #[test]
    fn test_is_markdown_doc_table() {
        let cases = [
            ("README.md", true),
            ("spec.MD", true),
            ("guide.markdown", true),
            ("GUIDE.MARKDOWN", true),
            ("api.http", false),
            ("notes.txt", false),
            ("noext", false),
        ];

        for (input, expected) in cases {
            assert_eq!(is_markdown_doc(Path::new(input)), expected, "case: {input}");
        }
    }
}
