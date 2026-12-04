"""WP-T4 / F1（C-F1-3）断言短尾黑盒守护：matches 正则 + not exists / !exists。

防再漂（KI-15 曾因未实现而删文档）：CI 中以真实编译产物走三态退出码契约——
正向套件 exit 0 / 反向控制组 exit 1 / 非法正则解析期 exit 2。
服务端用 rupost 自身 mock 子命令自举（零外部依赖，dogfooding）。
"""

import json
import os
import pathlib
import socket
import subprocess
import time

import pytest

BIN = os.environ.get(
    "RUPOST_BIN",
    str(pathlib.Path(__file__).resolve().parent.parent / "target" / "release" / "rupost"),
)

MOCK_CONFIG = [
    {
        "method": "GET",
        "path": "/api/users/7",
        "variants": [
            {
                "condition": None,
                "status": 200,
                "headers": {"Content-Type": "application/json"},
                "response_body": json.dumps({"name": "user-7", "role": "member"}),
            }
        ],
    }
]

POSITIVE_SUITE = """### F1 正向：matches 命中 + not exists 缺失字段
# @name matches_ok
# @assert status == 200
# @assert body.name matches "^user-[0-9]+$"
# @assert body.missing_field not exists
# @assert body.missing_field !exists
GET {{base_url}}/api/users/7
"""

NEGATIVE_SUITE = """### F1 反向控制组：必须红（防「断言永远绿」假守护）
# @name matches_neg
# @assert body.role matches "^admin$"
GET {{base_url}}/api/users/7

### not exists 但字段在场 → 红（锁定与 != 的语义差异）
# @name not_exists_neg
# @assert body.name not exists
GET {{base_url}}/api/users/7
"""

BAD_REGEX_SUITE = """### 非法正则：解析期 exit 2（不等运行期才红）
# @name bad_regex
# @assert body.name matches "^user-[unclosed"
GET {{base_url}}/api/users/7
"""


def _free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@pytest.fixture(scope="module")
def mock_port(tmp_path_factory):
    """rupost mock 自举靶场：模块级单实例，就绪轮询后 yield 端口。"""
    workdir = tmp_path_factory.mktemp("f1_mock")
    config = workdir / "mock_config.json"
    config.write_text(json.dumps(MOCK_CONFIG))
    port = _free_port()
    proc = subprocess.Popen(
        [BIN, "mock", str(config), "--port", str(port)],
        cwd=workdir,
        env={**os.environ, "RUPOST_HISTORY_DIR": str(workdir / "h")},
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        deadline = time.time() + 10
        ready = False
        while time.time() < deadline and not ready:
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=0.5):
                    ready = True
            except OSError:
                if proc.poll() is not None:
                    raise RuntimeError(f"rupost mock 提前退出: rc={proc.returncode}")
                time.sleep(0.2)
        assert ready, "mock 靶场 10s 内未就绪"
        yield port
    finally:
        proc.terminate()
        proc.wait(timeout=10)


def _run_suite(tmp_path, suite: str, port: int) -> subprocess.CompletedProcess:
    """隔离目录运行套件（base_url 经 --var 注入 mock 端口）。"""
    (tmp_path / "case.http").write_text(suite)
    return subprocess.run(
        [
            BIN,
            "t",
            "case.http",
            "--var",
            f"base_url=http://127.0.0.1:{port}",
        ],
        cwd=tmp_path,
        env={**os.environ, "RUPOST_HISTORY_DIR": str(tmp_path / "h")},
        capture_output=True,
        text=True,
        timeout=60,
    )


def test_f1_positive_suite_exits_zero(tmp_path, mock_port):
    """matches 命中 + not exists/!exists 缺失字段 → 套件绿（exit 0）。"""
    r = _run_suite(tmp_path, POSITIVE_SUITE, mock_port)
    assert r.returncode == 0, f"正向套件必须 exit 0: rc={r.returncode}\n{r.stdout}\n{r.stderr}"
    assert "✗" not in r.stdout, f"正向套件不得有红断言: {r.stdout}"


def test_f1_negative_control_exits_one(tmp_path, mock_port):
    """反向控制组（matches 不命中 + 字段在场 not exists）→ exit 1。"""
    r = _run_suite(tmp_path, NEGATIVE_SUITE, mock_port)
    assert r.returncode == 1, f"反向控制组必须 exit 1: rc={r.returncode}\n{r.stdout}"
    assert 'matches "^admin$"' in r.stdout, "失败断言必须可见"
    assert "NOT exist" in r.stdout, "not exists 在场失败消息必须可见"


def test_f1_invalid_regex_exits_two(tmp_path, mock_port):
    """非法正则解析期拒绝 → exit 2（配置/用法错误类，不发起任何请求）。"""
    r = _run_suite(tmp_path, BAD_REGEX_SUITE, mock_port)
    assert r.returncode == 2, f"非法正则必须 exit 2: rc={r.returncode}\n{r.stdout}\n{r.stderr}"
    combined = r.stdout + r.stderr
    assert "regex" in combined.lower(), f"错误必须指明正则问题: {combined}"
