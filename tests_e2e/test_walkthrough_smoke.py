"""C0-2 CI 防腐烂包装器：直接复用 tests_e2e/walkthrough/ 同一套靶场、数据与执行器。

ci.yml `e2e-pytest` Job 每次 PR 自动运行 `RUPOST_BIN=... pytest tests_e2e -q`，
确保 WALKTHROUGH_GUIDE.md / run_walkthrough.py 与最新二进制参数同步演进，
杜绝“测试指引随版本腐烂”。

本文件同时守护走查包数据集自洽性（零 rupost 二进制依赖，纯 Python 3 标准库）：
- release_incident_sample：manifest.artifact_digests 与真实文件字节逐一吻合
- fake_log_plugin：Stdio IPC 三态协议 + 植入密钥待二次脱敏
- mock_target_server：A–H 有状态端点 / admin 行为开关 / Loki 延迟重试
"""
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
WALKTHROUGH = pathlib.Path(__file__).resolve().parent / "walkthrough"
WALKTHROUGH_RUNNER = WALKTHROUGH / "run_walkthrough.py"
BIN = os.environ.get("RUPOST_BIN", str(ROOT / "target" / "release" / "rupost"))


def test_walkthrough_baseline_w01_to_w08_and_f0_probes(tmp_path):
    """复用 L4 走查包执行 W01–W08 + W-F0 回归探针，断言 0 FAIL 并产出合法 JSON/MD 报告。"""
    report_json = tmp_path / "walkthrough-report.json"
    report_md = tmp_path / "walkthrough-report.md"

    proc = subprocess.run(
        [
            sys.executable,
            str(WALKTHROUGH_RUNNER),
            "--bin",
            BIN,
            "--only",
            "W01-W08,W-F0",
            "--report-json",
            str(report_json),
            "--report-md",
            str(report_md),
        ],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        timeout=180,
    )
    assert proc.returncode == 0, (
        f"walkthrough failed (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
    )
    assert report_json.exists() and report_md.exists()

    report = json.loads(report_json.read_text(encoding="utf-8"))
    assert report["verdict"] == "GREEN"
    assert report["counts"].get("FAIL", 0) == 0
    assert report["counts"].get("PASS", 0) >= 8
    assert len(report["evidence"]) > 0


def test_walkthrough_phase_flag_pends_undelivered_by_default(tmp_path):
    """缺省（无 --phase）时未交付里程碑场景必须显式 PENDING 且不改变 GREEN 判定。"""
    report_json = tmp_path / "report.json"
    proc = subprocess.run(
        [sys.executable, str(WALKTHROUGH_RUNNER), "--bin", BIN,
         "--only", "W15,W-M0PRE,W-F1,W13,W23", "--report-json", str(report_json)],
        cwd=tmp_path, capture_output=True, text=True, timeout=120,
    )
    assert proc.returncode == 0, f"rc={proc.returncode}: {proc.stdout}\n{proc.stderr}"
    report = json.loads(report_json.read_text(encoding="utf-8"))
    assert report["verdict"] == "GREEN"
    assert {r["status"] for r in report["results"]} == {"PENDING"}


def test_walkthrough_phase_flag_runs_real_red_light(tmp_path):
    """加 --phase 后对应场景必须真正执行（PASS/FAIL，绝不停留 PENDING）。

    本断言与交付状态解耦： delivered → PASS(verdict GREEN)；未交付 → FAIL(RED)。
    两种情况都证明 --phase 接线生效，且退出码协议（GREEN=0 / RED=1）成立。
    """
    report_json = tmp_path / "report.json"
    proc = subprocess.run(
        [sys.executable, str(WALKTHROUGH_RUNNER), "--bin", BIN,
         "--phase", "f1", "--report-json", str(report_json)],
        cwd=tmp_path, capture_output=True, text=True, timeout=120,
    )
    assert proc.returncode in (0, 1)
    report = json.loads(report_json.read_text(encoding="utf-8"))
    assert report["phase"] == "f1"
    assert {r["id"] for r in report["results"]} == {"W-F1"}
    assert {r["status"] for r in report["results"]} <= {"PASS", "FAIL"}
    assert (proc.returncode == 0) == (report["verdict"] == "GREEN")


# ---- 数据集自洽守护（零二进制依赖）----


def test_release_incident_sample_digests_self_consistent():
    """W21/W22 静态消费样本：artifact_digests 独立复算必须逐一吻合，且凭据全脱敏。"""
    sample = WALKTHROUGH / "data" / "release_incident_sample"
    manifest = json.loads((sample / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["schema_version"] == "1.0"
    assert manifest["artifacts"][:3] == ["manifest.json", "report.json", "snapshot.json"]
    assert manifest["masking"] == "secrets"
    assert manifest.get("repro_file") == "repro.http"
    assert manifest["log_artifacts"], "log_artifacts must bind the stack log"

    for artifact in manifest["artifact_digests"]:
        data = (sample / artifact["file"]).read_bytes()
        assert hashlib.sha256(data).hexdigest() == artifact["sha256"], artifact["file"]
        assert len(data) == artifact["bytes"], artifact["file"]

    snapshot_text = (sample / "snapshot.json").read_text(encoding="utf-8")
    assert "[REDACTED]" in snapshot_text, "snapshot must mask credentials"
    assert "redacted_var_hints" in snapshot_text
    # 样本内绝不允许出现真实明文凭据
    bundle_text = "".join(p.read_text(encoding="utf-8", errors="replace")
                          for p in sample.rglob("*") if p.is_file())
    for planted in ("sk_live_walkthrough_999", "sk_live_deploy_secret_555",
                    "sk_live_flood_SECRET_4242", "sk_live_plugin_secret_777"):
        assert planted not in bundle_text, f"sample polluted with {planted}"

    log_art = manifest["log_artifacts"][0]
    log_path = sample / log_art["file"]
    assert log_path.exists()
    log_text = log_path.read_text(encoding="utf-8")
    assert log_art["request_number"] == 3 and log_art["match_mode"] == "exact_correlation_id"
    assert "request_id=RID-SHIP-9F3C" in log_text and "ShipService.ship" in log_text

    repro_text = (sample / "repro.http").read_text(encoding="utf-8")
    assert "# Variables: base_url, auth_token" in repro_text
    assert "{{auth_token}}" in repro_text and "[REDACTED]" not in repro_text


def test_fake_log_plugin_stdio_protocol():
    """W17 Tier 3 替身：Stdio IPC 三态协议 + 事件内植入密钥（核心须二次脱敏）。"""
    plugin = WALKTHROUGH / "data" / "fake_log_plugin" / "rupost-plugin-fake-logs"

    def run(payload):
        proc = subprocess.run(
            [sys.executable, "-I", str(plugin)],
            input=json.dumps(payload), capture_output=True, text=True, timeout=20,
        )
        assert proc.returncode == 0, proc.stderr
        return json.loads(proc.stdout)

    ok = run({"schema_version": "1.0", "query": {"request_id": "RID-X1"}})
    assert ok["ok"] is True and ok["events"], "must return matched events"
    joined = "\n".join(ev["text"] for ev in ok["events"])
    assert "RID-X1" in joined, "events must carry the queried correlation id"
    assert "ShipService.ship" in joined, "multiline stack frames expected"
    # 植入密钥必须在替身输出中存在（证明核心管线的二次脱敏确有对象可脱）
    assert "sk_live_plugin_secret_777" in joined and "13700137000" in joined
    for ev in ok["events"]:
        assert "timestamp" in ev and isinstance(ev["text"], str)

    empty = run({"schema_version": "1.0", "query": {}})
    assert empty["ok"] is True  # 无 rid → RID-UNKNOWN 仍算命中替身事件

    err = run({"schema_version": "1.0", "query": {"request_id": "PLUGIN_ERROR"}})
    assert err["ok"] is False and "error" in err

    bad = run({"schema_version": "9.9"})
    assert bad["ok"] is False and "schema_version" in bad["error"]


# ---- 靶场自检（mock_target_server 新路由，零 rupost 二进制依赖）----


class _Target:
    """mock_target_server.py 子进程包装（--port 0 + --ready-file）。"""

    def __init__(self, tmp_path, log_file=None):
        self.ready = tmp_path / "ready.json"
        args = [sys.executable, str(WALKTHROUGH / "mock_target_server.py"),
                "--port", "0", "--ready-file", str(self.ready), "--env-tag", "dev"]
        if log_file:
            args += ["--log-file", str(log_file)]
        self.proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.time() + 10
        self.port = None
        while time.time() < deadline:
            if self.ready.exists():
                self.port = json.loads(self.ready.read_text())["port"]
                break
            if self.proc.poll() is not None:
                break
            time.sleep(0.05)
        assert self.port, "target server failed to become ready"

    @property
    def base(self):
        return f"http://127.0.0.1:{self.port}"

    def req(self, method, path, body=None, headers=None):
        data = json.dumps(body).encode() if body is not None else None
        r = urllib.request.Request(self.base + path, data=data, method=method,
                                   headers=headers or {"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(r, timeout=5) as resp:
                return resp.status, json.loads(resp.read().decode())
        except urllib.error.HTTPError as exc:
            return exc.code, json.loads(exc.read().decode())

    def stop(self):
        self.proc.terminate()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def test_mock_target_server_stateful_routes(tmp_path):
    """A–H 有状态端点 + admin 开关 + Loki 延迟重试 + 洪泛日志（W11–W23 靶点自检）。"""
    log_file = tmp_path / "target.log"
    target = _Target(tmp_path, log_file=log_file)
    try:
        assert target.req("GET", "/healthz")[1] == {"ok": True}

        # A 类 ensure：探测 404 → 补写 201（计数 1）→ 再探 200 → 重复 POST 幂等不计数
        status, _ = target.req("GET", "/api/baseline/widgets")
        assert status == 404
        status, _ = target.req("POST", "/api/baseline/widgets", {"widget": "w"})
        assert status == 201
        assert target.req("GET", "/api/baseline/widgets")[0] == 200
        status, _ = target.req("POST", "/api/baseline/widgets", {"widget": "w"})
        assert status == 200  # 幂等
        counters = target.req("GET", "/__admin/counters")[1]["counters"]
        assert counters["baseline_writes"] == 1

        # B 类配置 Upsert + 回读
        assert target.req("PUT", "/api/config", {"callback_url": "https://c.invalid/h"})[0] == 200
        readback = target.req("GET", "/api/config")[1]
        assert readback == {"callback_url": "https://c.invalid/h"}

        # H 类状态机：DRAFT → PAID → ship 500；未支付 ship 409
        order_id = target.req("POST", "/api/orders", {"item": "x"})[1]["order_id"]
        assert target.req("POST", f"/api/orders/{order_id}/pay")[1]["state"] == "PAID"
        status, body = target.req("POST", f"/api/orders/{order_id}/ship")
        assert status == 500 and body["error"]["message"] == "ship failed after payment"
        other = target.req("POST", "/api/orders", {})[1]["order_id"]
        status, body = target.req("POST", f"/api/orders/{other}/ship")
        assert status == 409 and body["error"]["code"] == "STATE_VIOLATION"
        # 旧字面量路由保持：/api/orders/1/pay|ship
        assert target.req("POST", "/api/orders/1/pay")[0] == 200
        assert target.req("POST", "/api/orders/1/ship")[0] == 500

        # E 类租户 + Cookie；F 类临时夹具 + 清零
        status, tenant = target.req("POST", "/api/tenants", {"name": "t"})
        assert status == 201 and tenant["tenant_id"]
        assert target.req("GET", f"/api/tenants/{tenant['tenant_id']}")[0] == 200
        fid = target.req("POST", "/api/ephemeral", {"name": "rupost_smoke_x"})[1]["fixture_id"]
        assert target.req("GET", "/api/ephemeral/count")[1]["count"] == 1
        assert target.req("DELETE", f"/api/ephemeral/{fid}")[0] == 200
        assert target.req("GET", "/api/ephemeral/count")[1]["count"] == 0

        # C/D 类：计数 + 不回显明文
        target.req("POST", "/api/hardware", {"device_sn": "SN-PROBE20261203"})
        target.req("POST", "/api/secrets", {"api_secret": "sk_live_x"})
        counters = target.req("GET", "/__admin/counters")[1]["counters"]
        assert counters["hardware_posts"] == 1 and counters["secret_posts"] == 1

        # /api/echo-secret 回显 Bearer（M0-Pre 脱敏靶点）
        status, echo = target.req("GET", "/api/echo-secret",
                                  headers={"Authorization": "Bearer sk_live_walkthrough_999",
                                           "X-Phone": "13800138000"})
        assert echo["bearer_received"] == "Bearer sk_live_walkthrough_999"
        assert echo["phone_received"] == "13800138000"

        # admin：emit_rid 关闭后日志无 request_id=；恢复后恢复
        target.req("POST", "/__admin/config", {"emit_rid": False, "multiline_style": "cri"})
        target.req("GET", "/api/boom")
        target.req("POST", "/__admin/config", {"emit_rid": True, "multiline_style": "java"})
        target.req("GET", "/api/boom")
        log_text = log_file.read_text(encoding="utf-8")
        assert "Caused by: java.lang.IllegalStateException" in log_text  # 默认 java 堆栈
        lines = log_text.strip().splitlines()
        ridless = [ln for ln in lines if "GET /api/boom" in ln and "request_id=" not in ln]
        assert ridless, "emit_rid=False lines must omit request_id="
        assert any("stdout F ERROR" in ln for ln in lines), "cri style emitted"

        # SSRF 探针计数
        target.req("GET", "/ssrf-probe")
        assert target.req("GET", "/__admin/counters")[1]["counters"]["ssrf_hits"] == 1

        # Loki 延迟重试：loki_lag 开启后首查空、后续命中（wait_ms 退避靶点）
        target.req("POST", "/__admin/config", {"loki_lag": True})
        first = target.req("GET", "/loki/loki/api/v1/query_range")[1]
        assert first["data"]["result"] == []
        second = target.req("GET", "/loki/loki/api/v1/query_range")[1]
        assert second["data"]["result"], "second query must hit after lag"
        assert target.req("GET", "/es/orders/_search")[1]["hits"]["hits"]
        target.req("POST", "/__admin/config", {"loki_lag": False})

        # 洪泛：含密钥/手机号日志写入（W18 脱敏靶点供体）
        flooded = target.req("POST", "/__admin/config", {"flood_lines": 40})[1]["flooded"]
        assert flooded == 40
        assert "sk_live_flood_SECRET_4242" in log_file.read_text(encoding="utf-8")

        # reset 归零
        assert target.req("POST", "/__admin/reset")[1]["ok"] is True
        counters = target.req("GET", "/__admin/counters")[1]["counters"]
        assert counters["business_requests"] == 0 and counters["ssrf_hits"] == 0
    finally:
        target.stop()


def test_mock_target_server_backward_compat_routes(tmp_path):
    """既有路由 100% 向后兼容：W01–W08 消费的接口形态不变。"""
    target = _Target(tmp_path)
    try:
        assert target.req("GET", "/api/envtag")[1] == {"env": "dev"}
        assert target.req("GET", "/api/users/3")[1] == {"id": "3", "name": "user-3", "role": "member"}
        status, body = target.req("GET", "/api/notfound")
        assert status == 404 and body["error"]["code"] == "NOT_FOUND"
        status, body = target.req("GET", "/api/boom")
        assert status == 500 and body["error"]["message"] == "ship failed after payment"
        status, body = target.req("POST", "/api/orders", {"item": "probe", "qty": 1})
        assert status == 201 and body["state"] == "DRAFT" and "echo" in body
        assert target.req("POST", "/api/hardware", {}) == (200, {"accepted": True, "device_sn_masked": "***"})
        assert target.req("POST", "/api/secrets", {})[1]["valid"] is True
        assert target.req("PUT", "/api/config", {"a": 1}) == (200, {"updated": True, "len": 8})
        status, body = target.req("GET", "/api/echo-headers", headers={"X-Probe": "1"})
        assert body["headers"].get("X-Probe") == "1"
        with urllib.request.urlopen(target.base + "/api/large", timeout=5) as resp:
            assert len(resp.read().decode().splitlines()) == 1500
        loki = target.req("GET", "/loki/loki/api/v1/query_range")[1]
        assert loki["status"] == "success"
        es = target.req("GET", "/es/orders/_search")[1]
        assert es["hits"]["hits"]
    finally:
        target.stop()
