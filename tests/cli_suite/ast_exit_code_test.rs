//! M6-5（P1-5 残尾）：退出码三值契约归位测试（01 §2.1）。
//! 2 = 命令行参数错误或 AST 语法解析错误；1 = 断言失败/网络错误等执行失败。

use std::process::Command;

/// AST 语法错误（非法 HTTP 方法 → parser::ParseError）必须 exit 2，
/// 此前经 main 返回 Err 退出 1（冻结清单登记的归位残尾）。
#[test]
fn test_ast_syntax_error_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.http");
    std::fs::write(&bad, "FTP https://example.invalid\n").unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args(["test", bad.to_str().unwrap(), "--no-history"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(2),
        "AST 语法错误必须 exit 2，实际 {:?}，stderr:\n{stderr}",
        out.status.code(),
    );
    assert!(
        stderr.contains("解析错误") || stderr.contains("FTP"),
        "错误消息必须指明语法问题: {stderr}"
    );
}

/// 防假守护对照组：非语法类执行失败（连接拒绝）仍必须 exit 1。
#[test]
fn test_execution_failure_still_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let ok_syntax = dir.path().join("refused.http");
    // 语法合法但端口 1 无监听 → 连接拒绝 → 断言/网络失败 exit 1
    std::fs::write(
        &ok_syntax,
        "GET http://127.0.0.1:1/refused\n\n===\nassert status: 200\n",
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args(["test", ok_syntax.to_str().unwrap(), "--no-history"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(1),
        "执行失败（连接拒绝）必须维持 exit 1，实际 {:?}，stderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// N2（AF-5）：非法断言语法（`??`）必须在套件载入期 exit 2——坏正则解析期
/// 拒绝（F1）推广到所有运算符。此前请求已发出后才在求值期报
/// 「Invalid assertion syntax」exit 1（外部 repro：命中计数靶场实证请求已外发）。
/// 0 外发由退出码结构性保证：载入期拒绝时执行阶段根本不会启动。
#[test]
fn test_invalid_assertion_syntax_exits_2_before_send() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad-assert.http");
    std::fs::write(
        &bad,
        "GET http://127.0.0.1:1/x\n\n# @assert status ?? 200\n",
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args(["test", bad.to_str().unwrap(), "--no-history"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(2),
        "非法断言必须载入期 exit 2（而非请求后 exit 1）: stderr {stderr}"
    );
    assert!(
        stderr.contains("Invalid assertion syntax"),
        "错误消息须为断言语法问题: {stderr}"
    );
    // P3-1（2026-12-06 review）：必须指名 @assert 所在真实行号（fixture 第 3 行），
    // 不得误报 line 0（parse_assert 未线程化 line_no 时的旧缺口）
    assert!(
        stderr.contains("line 3"),
        "错误必须指名 @assert 所在真实行号（3）: {stderr}"
    );

    // Issue #28：status === 200 / !== 200 同样必须在载入期 exit 2 拒收
    for expr in ["status === 200", "status !== 200"] {
        let bad_eq = dir.path().join("bad-triple-eq.http");
        std::fs::write(
            &bad_eq,
            format!("GET http://127.0.0.1:1/x\n\n# @assert {expr}\n"),
        )
        .unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_rupost"))
            .args(["test", bad_eq.to_str().unwrap(), "--no-history"])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{expr}` 必须在载入期 exit 2 拒收: {stderr}"
        );
        assert!(
            stderr.contains("Invalid assertion syntax"),
            "`{expr}` 错误消息须为断言语法问题: {stderr}"
        );
    }
}

/// N2（AF-5）：`rupost ast` 对同一文件同样 exit 2 并输出诊断
/// （ast 是载入期校验的只读面，不得对非法断言静默 exit 0）
#[test]
fn test_ast_reports_invalid_assertion_syntax() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad-assert.http");
    std::fs::write(
        &bad,
        "GET http://127.0.0.1:1/x\n\n# @assert status ?? 200\n",
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args(["ast", bad.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(2),
        "ast 必须对非法断言 exit 2: stdout {stdout} stderr {stderr}"
    );
    assert!(
        (stdout.contains("Invalid assertion syntax")
            || stderr.contains("Invalid assertion syntax")),
        "诊断须指明断言语法问题: stdout {stdout} stderr {stderr}"
    );
    // P3-1：同上——ast 只读面同样必须指名真实行号
    let diag = format!("{stdout}{stderr}");
    assert!(
        diag.contains("line 3"),
        "诊断必须指名 @assert 所在真实行号（3）: {diag}"
    );
}

/// N8（外部走查 2026-12-07 回流）：无子命令 = 用法错误——契约家族归位
/// exit 2（N1 `--concurrency 0` / N13 缺文件 / N2 非法断言同型）+ 干净
/// stderr 文案，不再是带时间戳/模块路径的 tracing 诊断行
/// （旧行为 `ERROR rupost::cli::dispatch: No command provided` + exit 1；
/// 外部 e2e `test_no_args_is_error_exit1` 锁旧行为，合流时需重基线）。
#[test]
fn test_no_subcommand_is_usage_error_exit2() {
    let out = Command::new(env!("CARGO_BIN_EXE_rupost")).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(2),
        "无子命令是用法错误，必须 exit 2，实际 {:?}，stderr:\n{stderr}",
        out.status.code(),
    );
    assert!(
        stderr.contains("未提供子命令"),
        "stderr 必须是用户可读文案: {stderr}"
    );
    assert!(
        !stderr.contains("rupost::cli::dispatch"),
        "不得再以 tracing 诊断行输出（带时间戳/模块路径）: {stderr}"
    );
}
