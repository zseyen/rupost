#!/usr/bin/env python3
"""L4 云电脑走查一键执行器（零三方依赖，纯 Python 3 标准库）。

- CI / Agent / 人工共用：内部按 WALKTHROUGH_GUIDE.md 逐步调用 rupost 二进制
  并做确定性验真（退出码 + 关键输出模式），绝不「目测放行」。
- 缺平台能力（Windows 无 bash 管道、install.sh 未覆盖平台）→ 显式 `SKIP (env)`。
- 未交付里程碑场景（W-M0PRE/W-F1/W09–W23）缺省显式 `PENDING`，绝不谎报绿；
  加 `--phase m0-pre|f1|m0|m1|m2|all` 后对应场景真正执行红灯验收
  （未交付功能将显式 FAIL，供主干交付后一键黑盒验收）。
- 报告输出 Markdown + JSON，含每条场景的实际命令、实测退出码与输出摘录证据。

用法：
    python3 run_walkthrough.py --bin /path/to/rupost [--only W01-W08] \
        [--phase baseline|m0-pre|f1|m0|m1|m2|all] \
        [--report-md out.md] [--report-json out.json] [--workdir /tmp/wk]
"""

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import socket
import random
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))

PENDING = "PENDING"
PASS = "PASS"
FAIL = "FAIL"
SKIP = "SKIP (env)"


class TargetServer:
    """mock_target_server.py 子进程包装（--port 0 + --ready-file 收口）。"""

    def __init__(self, workdir, env_tag, log_file=None):
        self.ready_path = os.path.join(workdir, f"ready_{env_tag}.json")
        args = [
            sys.executable,
            os.path.join(HERE, "mock_target_server.py"),
            "--port", "0",
            "--ready-file", self.ready_path,
            "--env-tag", env_tag,
        ]
        if log_file:
            args += ["--log-file", log_file]
        self.proc = subprocess.Popen(
            args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        self.port = None
        deadline = time.time() + 10
        while time.time() < deadline:
            if os.path.exists(self.ready_path):
                with open(self.ready_path, encoding="utf-8") as fh:
                    self.port = json.load(fh)["port"]
                break
            if self.proc.poll() is not None:
                break
            time.sleep(0.05)
        if self.port is None:
            raise RuntimeError(f"target server ({env_tag}) failed to become ready")

    @property
    def base_url(self):
        return f"http://127.0.0.1:{self.port}"

    def stop(self):
        self.proc.terminate()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()


class Ctx:
    """单次走查运行的共享上下文。"""

    def __init__(self, args):
        self.args = args
        self.args.bin = os.path.abspath(args.bin)
        self.workdir = args.workdir or tempfile.mkdtemp(prefix="rupost-walkthrough-")
        os.makedirs(self.workdir, exist_ok=True)
        self.evidence = []
        self.server_dev = None
        self.server_staging = None
        self.extra_servers = []
        self.mock_port = None
        self.target_log = os.path.join(self.workdir, "target.log")
        # 01（AF-6a）：data/ 整体入库 workdir——套件文件脱离仓库树祖先链，仓库根
        # rupost.toml（示例配置，httpbingo.org）不再经「套件目录上溯优先」遮蔽
        # harness 隔离配置（复现：repo 内跑 m0-pre/f1 误红 + 公网请求）
        self.data_dir = os.path.join(self.workdir, "data")
        shutil.copytree(os.path.join(HERE, "data"), self.data_dir, dirs_exist_ok=True)
        with open(self.args.bin, "rb") as fh:
            self.bin_digest = hashlib.sha256(fh.read()).hexdigest()

        self.round_tag = ""

    def data_path(self, *parts):
        """AF-6a：data 资源一律取自 workdir 拷贝（隔离仓库祖先链配置遮蔽）。"""
        return os.path.join(self.data_dir, *parts)

    def truncate_target_log(self):
        """02（AF-6b）：日志读取场景开工前独占 target.log——W06 的 1500 请求洪流
        不得挤占后续场景的证据窗口（逐场景截断 = 事实独占，免重启靶场）。"""
        with open(self.target_log, "w", encoding="utf-8"):
            pass

    # ---- 基础设施 ----

    def start_servers(self):
        self.server_dev = TargetServer(self.workdir, "dev", log_file=self.target_log)
        self.server_staging = TargetServer(self.workdir, "staging")
        tpl = self.data_path("rupost.toml.template")
        with open(tpl, encoding="utf-8") as fh:
            toml = fh.read()
        toml = toml.replace("{{MOCK_PORT_DEV}}", str(self.server_dev.port))
        toml = toml.replace("{{MOCK_PORT_STAGING}}", str(self.server_staging.port))
        self.rupost_toml = os.path.join(self.workdir, "rupost.toml")
        with open(self.rupost_toml, "w", encoding="utf-8") as fh:
            fh.write(toml)

    def stop_servers(self):
        for s in (self.server_dev, self.server_staging, *self.extra_servers):
            if s:
                s.stop()

    def run(self, argv, **kw):
        """执行命令并留证（cwd 默认隔离工作目录；统一 30s 超时防挂死）。"""
        env = {**os.environ, "RUPOST_HISTORY_DIR": os.path.join(self.workdir, "history")}
        env.setdefault("RUPOST_AI_PROBE_URL", "http://127.0.0.1:1")
        merged = {**env, **kw.pop("env_extra", {})}
        cwd = kw.pop("cwd", self.workdir)
        proc = subprocess.run(
            argv, cwd=cwd, env=merged, capture_output=True, text=True, timeout=kw.pop("timeout", 30)
        )
        self.evidence.append({
            "cmd": argv if isinstance(argv, str) else " ".join(argv),
            "exit": proc.returncode,
            "stdout_tail": proc.stdout[-400:],
            "stderr_tail": proc.stderr[-400:],
        })
        return proc

    def shell(self, script, **kw):
        return self.run(["bash", "-c", script] if platform.system() != "Windows" else ["cmd", "/c", script], **kw)

    def http_get(self, url):
        with urllib.request.urlopen(url, timeout=5) as resp:
            return resp.status, resp.read().decode("utf-8", "replace")

    def wait_http(self, url, deadline=10.0):
        end = time.time() + deadline
        while time.time() < end:
            try:
                if self.http_get(url)[0] == 200:
                    return True
            except Exception:
                time.sleep(0.05)
        return False


# ---- 场景实现（W01–W08；W09+ 依 03 §4.2 「可用时机」列标 PENDING）----

def _install_script_path():
    for cand in (os.path.join(HERE, "install.sh"), os.path.join(HERE, "..", "..", "install.sh")):
        if os.path.exists(cand):
            return os.path.abspath(cand)
    return None


def _install_target():
    os_name, arch = platform.system(), platform.machine()
    table = {
        ("Darwin", "arm64"): "aarch64-apple-darwin",
        ("Darwin", "x86_64"): "x86_64-apple-darwin",
        ("Linux", "x86_64"): "x86_64-unknown-linux-musl",
    }
    return table.get((os_name, arch))


def w01_install_and_checksum(ctx):
    """install.sh 离线安装（正向 exit 0）+ .sha256 篡改拒装（REFUSED exit 1）。"""
    script = _install_script_path()
    target = _install_target()
    if script is None or target is None:
        return SKIP, f"install.sh/target unavailable on this platform ({platform.system()}/{platform.machine()})"

    version = _bin_version(ctx)
    dist = os.path.join(ctx.workdir, "dist")
    os.makedirs(dist, exist_ok=True)
    tarball = os.path.join(dist, f"rupost-{target}.tar.gz")
    with tarfile.open(tarball, "w:gz") as tf:
        tf.add(ctx.args.bin, arcname="rupost")
    digest = hashlib.sha256(open(tarball, "rb").read()).hexdigest()
    with open(tarball + ".sha256", "w", encoding="utf-8") as fh:
        fh.write(f"{digest}  rupost-{target}.tar.gz\n")

    install_dir = os.path.join(ctx.workdir, "installed")
    proc = ctx.run(
        ["sh", script, "-v", version, "-b", install_dir],
        env_extra={"RUPOST_INSTALL_LOCAL": dist},
        timeout=60,
    )
    if proc.returncode != 0 or "checksum verified" not in proc.stdout:
        return FAIL, f"positive install expected exit 0 + checksum verified, got {proc.returncode}: {proc.stderr[-200:]}"

    # 篡改 sidecar → 必须 REFUSED exit 1
    with open(tarball + ".sha256", "w", encoding="utf-8") as fh:
        fh.write(f"{'0' * 64}  rupost-{target}.tar.gz\n")
    install_dir2 = os.path.join(ctx.workdir, "installed_bad")
    proc = ctx.run(
        ["sh", script, "-v", version, "-b", install_dir2],
        env_extra={"RUPOST_INSTALL_LOCAL": dist},
        timeout=60,
    )
    if proc.returncode != 1 or "REFUSED" not in proc.stdout:
        return FAIL, f"tampered sidecar expected REFUSED exit 1, got {proc.returncode}: {proc.stdout[-200:]}"
    return PASS, "positive install verified; tampered sidecar REFUSED exit 1"


def _bin_version(ctx):
    proc = ctx.run([ctx.args.bin, "--version"])
    return proc.stdout.strip().split()[-1] if proc.returncode == 0 else "unknown"


def w02_version_and_user_agent(ctx):
    version = _bin_version(ctx)
    if not ctx.wait_http(ctx.server_dev.base_url + "/healthz"):
        return FAIL, "target server not reachable"
    proc = ctx.run([ctx.args.bin, "GET", ctx.server_dev.base_url + "/api/echo-headers"])
    if proc.returncode != 0:
        return FAIL, f"inline request exit {proc.returncode}: {proc.stderr[-200:]}"
    if f"rupost/{version}" not in proc.stdout:
        return FAIL, f"User-Agent rupost/{version} not echoed; stdout: {proc.stdout[-300:]}"
    return PASS, f"--version and default User-Agent both report rupost/{version}"


def w03_fresh_home_no_trust_noise(ctx):
    empty_home = os.path.join(ctx.workdir, "empty_home")
    os.makedirs(empty_home, exist_ok=True)
    # 锁定 KI-13 系统目录静默契约：标准系统 PATH（含 /bin symlink 的 usrmerge 场景）下
    # 绝不在 stderr 出现 /bin、/usr/bin、/sbin、/usr/sbin 不可信目录噪声
    sys_path = "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin" if platform.system() != "Windows" else os.environ.get("PATH", "")
    proc = ctx.run(
        [ctx.args.bin, "t", ctx.data_path("debug_suite", "name_four_forms.http"),
         "-e", "dev", "--var", f"base_url={ctx.server_dev.base_url}"],
        env_extra={"HOME": empty_home, "PATH": sys_path},
        timeout=60,
    )
    for sys_dir in ("/bin", "/usr/bin", "/sbin", "/usr/sbin"):
        if f"跳过不可信插件目录 {sys_dir}:" in proc.stderr:
            return FAIL, f"fresh-HOME emitted system dir warning for {sys_dir}: {proc.stderr[-300:]}"
    return PASS, "fresh empty HOME with system PATH: zero /bin|/usr/bin trust warning noise"


def w04_name_forms_and_miss(ctx):
    suite = ctx.data_path("debug_suite", "name_four_forms.http")
    for name in ("FirstForm", "SecondForm", "ThirdForm", "FourthForm", "FifthForm"):
        proc = ctx.run([ctx.args.bin, "export", "curl", "-n", name, suite,
                        "--var", f"base_url={ctx.server_dev.base_url}"])
        if proc.returncode != 0 or "curl" not in proc.stdout:
            return FAIL, f"export -n {name} expected rc=0 with curl line, got {proc.returncode}: {proc.stderr[-200:]}"
    empty = ctx.data_path("debug_suite", "empty_name.http")
    proc = ctx.run([ctx.args.bin, "t", empty, "--var", f"base_url={ctx.server_dev.base_url}"])
    if proc.returncode != 2 or "line 5" not in proc.stderr:
        return FAIL, f"empty @name expected exit 2 + real line 5, got {proc.returncode}: {proc.stderr[-200:]}"
    return PASS, "five @name forms all resolvable; empty name errors with exit 2 + real line"


def w05_default_env_and_override(ctx):
    suite = os.path.join(ctx.workdir, "envtag.http")
    with open(suite, "w", encoding="utf-8") as fh:
        fh.write("### envtag\n# @assert status == 200\n# @assert body.env == dev\nGET {{base_url}}/api/envtag\n")
    proc = ctx.run([ctx.args.bin, "t", suite], timeout=60)
    if proc.returncode != 0:
        return FAIL, f"default env (dev) suite expected exit 0, got {proc.returncode}: {proc.stderr[-200:]}"
    suite_stg = os.path.join(ctx.workdir, "envtag_staging.http")
    with open(suite_stg, "w", encoding="utf-8") as fh:
        fh.write("### envtag_staging\n# @assert status == 200\n# @assert body.env == staging\nGET {{base_url}}/api/envtag\n")
    proc2 = ctx.run([ctx.args.bin, "t", suite_stg, "-e", "staging"], timeout=60)
    if proc2.returncode != 0:
        return FAIL, f"-e staging suite expected exit 0, got {proc2.returncode}: {proc2.stderr[-200:]}"
    return PASS, "default_env hit dev (body.env==dev); -e staging hit staging (body.env==staging)"


def w06_large_output_pipeline(ctx):
    if platform.system() == "Windows":
        return SKIP, "POSIX pipe test (no bash on Windows); covered manually per guide"
    big = os.path.join(ctx.workdir, "big.http")
    with open(big, "w", encoding="utf-8") as fh:
        for i in range(1500):
            fh.write(f"### req {i}\n# @assert status == 200\nGET {ctx.server_dev.base_url}/api/large\n\n")
    script = f"'{ctx.args.bin}' t '{big}' 2>'{ctx.workdir}/w06.err' | head -n 5"
    proc = ctx.shell(script, timeout=120)
    err = open(os.path.join(ctx.workdir, "w06.err"), encoding="utf-8").read()
    if "panicked" in err or "failed printing to stdout" in err:
        return FAIL, f"panic noise under closed pipe: {err[-300:]}"
    if proc.returncode not in (0, 141):
        return FAIL, f"pipeline exit expected 0/141 (SIGPIPE convention), got {proc.returncode}"
    return PASS, f"1500-request large output through head -5: no panic (exit {proc.returncode})"


def w07_inline_failure_prints_and_debug(ctx):
    proc = ctx.run([ctx.args.bin, "GET", ctx.server_dev.base_url + "/api/notfound"])
    if proc.returncode != 1 or "404" not in proc.stdout:
        return FAIL, f"inline 404 expected exit 1 with status printed, got {proc.returncode}: {proc.stdout[-200:]}"
    proc = ctx.run([ctx.args.bin, "--debug", "GET", ctx.server_dev.base_url + "/api/boom"])
    if proc.returncode != 1 or "500" not in proc.stdout:
        return FAIL, f"inline --debug 500 expected exit 1 with status, got {proc.returncode}: {proc.stdout[-200:]}"
    if "ship failed after payment" not in proc.stdout:
        return FAIL, "inline 404/500 must print response body"
    if not re.search(r"DNS|TCP|TLS", proc.stdout):
        return FAIL, "--debug must render network diagnostics waterfall"
    return PASS, "inline 404/500 print status+body (exit 1); --debug renders waterfall"


def w08_exit_codes_and_overwrite(ctx):
    # 空扫描 → exit 2
    empty_dir = os.path.join(ctx.workdir, "empty_dir")
    os.makedirs(empty_dir, exist_ok=True)
    proc = ctx.run([ctx.args.bin, "t", empty_dir])
    if proc.returncode != 2:
        return FAIL, f"empty scan expected exit 2, got {proc.returncode}"
    # 非法枚举 → exit 2
    proc = ctx.run([ctx.args.bin, "t", "--report", "yaml", empty_dir])
    if proc.returncode != 2:
        return FAIL, f"invalid --report enum expected exit 2, got {proc.returncode}"
    # history 未命中 → exit 1；覆盖保护：export -o 已存在拒绝 → --force 放行
    suite = ctx.data_path("debug_suite", "status_failures.http")
    ctx.run([ctx.args.bin, "t", suite, "-e", "dev"], timeout=60)
    proc = ctx.run([ctx.args.bin, "history", "show", "zzzznotexist"])
    if proc.returncode != 1:
        return FAIL, f"history show miss expected exit 1, got {proc.returncode}"
    export_out = os.path.join(ctx.workdir, "export.http")
    first = ctx.run([ctx.args.bin, "history", "export", "-o", export_out])
    second = ctx.run([ctx.args.bin, "history", "export", "-o", export_out])
    forced = ctx.run([ctx.args.bin, "history", "export", "-o", export_out, "--force"])
    if first.returncode != 0 or second.returncode != 1 or forced.returncode != 0:
        return (FAIL,
                f"overwrite contract expected 0/1/0, got {first.returncode}/{second.returncode}/{forced.returncode}")
    return PASS, "empty scan & bad enum exit 2; miss exit 1; overwrite refused without --force, allowed with"


# ---- F0 回归探针（07 §6 C0-1 建议：防补丁回潮）----

def f0_probes(ctx):
    """KI-19 delay / KI-21 name:Fourth / N1 concurrency 0 三探针。"""
    notes = []
    # 探针 1：mock delay —— 后台起 rupost mock，实测 ≈2s
    mock_port = _free_port()
    mock_file = os.path.join(ctx.workdir, "f0_delay.http")
    with open(mock_file, "w", encoding="utf-8") as fh:
        fh.write(
            "GET http://mock.local/api/slow\n\n"
            "@mock-when query.tier == vip\nHTTP/1.1 200 OK\n@mock-delay:2000\n\n"
            '{"tier": "vip"}\n\n'
            "@mock-default\nHTTP/1.1 200 OK\n\n"
            '{"tier": "default"}\n'
        )
    srv = subprocess.Popen(
        [ctx.args.bin, "mock", mock_file, "--port", str(mock_port)],
        cwd=ctx.workdir,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        if ctx.wait_http(f"http://127.0.0.1:{mock_port}/api/slow", deadline=10.0):
            t0 = time.time()
            ctx.http_get(f"http://127.0.0.1:{mock_port}/api/slow?tier=vip")
            elapsed = time.time() - t0
            notes.append(f"delay probe: vip={elapsed:.2f}s (expect ~2s)")
            if not (1.5 <= elapsed <= 4.0):
                notes.append("DELAY PROBE OUT OF RANGE")
        else:
            notes.append("delay probe: mock server failed to become ready")
    finally:
        srv.terminate()
        try:
            srv.wait(timeout=5)
        except subprocess.TimeoutExpired:
            srv.kill()

    # 探针 2：# @name:Fourth 经 export -n 命中
    nf = os.path.join(ctx.workdir, "f0_name.http")
    with open(nf, "w", encoding="utf-8") as fh:
        fh.write("# @name:Fourth\nGET http://127.0.0.1:1/x\n")
    proc = ctx.run([ctx.args.bin, "export", "curl", "-n", "Fourth", nf])
    notes.append("name:Fourth probe: " + ("hit" if proc.returncode == 0 and "curl" in proc.stdout else "MISS"))

    # 探针 3：--concurrency 0 必须 exit 2 快速返回
    t0 = time.time()
    proc = ctx.run([ctx.args.bin, "t", nf, "--mode", "parallel", "--concurrency", "0"], timeout=20)
    took = time.time() - t0
    notes.append(f"concurrency-0 probe: exit={proc.returncode} in {took:.1f}s (expect 2, <15s)")
    ok = (
        "OUT OF RANGE" not in " ".join(notes)
        and "MISS" not in " ".join(notes)
        and "failed" not in " ".join(notes)
        and proc.returncode == 2
    )
    return (PASS if ok else FAIL), "; ".join(notes)


def _free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


# ---- 里程碑黑盒验收公共工具（--phase 红灯验收共用）----

def _phase_dir(ctx, name):
    # 02/AF-6b：轮次命名空间——order-check 复跑轮必须拿到干净现场（KI-12
    # 覆盖保护会让复用目录的 --incident-out exit 2）；首轮无前缀
    prefix = getattr(ctx, "round_tag", "")
    d = os.path.join(ctx.workdir, f"{prefix}{name.replace('/', '_')}")
    os.makedirs(d, exist_ok=True)
    return d


def _write_file(path, content):
    os.makedirs(os.path.dirname(os.path.abspath(path)) or ".", exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(content)
    return path


def _read_text(path):
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read()


def _combo_out(proc):
    return (proc.stdout or "") + (proc.stderr or "")


def _admin_post(ctx, payload, server=None):
    base = (server or ctx.server_dev).base_url
    req = urllib.request.Request(
        base + "/__admin/config",
        data=json.dumps(payload).encode("utf-8"),
        method="POST",
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=5) as resp:
        return json.load(resp)


def _admin_reset(ctx, server=None):
    req = urllib.request.Request(
        (server or ctx.server_dev).base_url + "/__admin/reset",
        data=b"{}", method="POST", headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=5) as resp:
        return json.load(resp)


def _counters(ctx, server=None):
    with urllib.request.urlopen((server or ctx.server_dev).base_url + "/__admin/counters", timeout=5) as resp:
        return json.load(resp)


def _stack_hit(out):
    return any(m in out for m in ("ShipService.ship", "Caused by", "panic:"))


def _verify_digests(inc_dir, manifest):
    """独立复算 manifest.artifact_digests 的 SHA-256 与字节数（不信自述）。"""
    for a in manifest.get("artifact_digests", []):
        path = os.path.join(inc_dir, a["file"])
        if not os.path.exists(path):
            return False
        with open(path, "rb") as fh:
            data = fh.read()
        if hashlib.sha256(data).hexdigest() != a["sha256"] or len(data) != a["bytes"]:
            return False
    return True


def _tamper_last_byte(path):
    with open(path, "rb") as fh:
        data = bytearray(fh.read())
    data[-2] ^= 0x20
    with open(path, "wb") as fh:
        fh.write(bytes(data))


_BOOM_SUITE = "### boom500\n# @assert status == 200\nGET {{base_url}}/api/boom\n"


# ---- M0-Pre 红灯验收（W-M0PRE：报告默认脱敏 / var-state / 非 TTY 钩子门控）----

def w_m0pre(ctx):
    """M0-Pre 三联验收：S2/S4 报告默认脱敏 + B1/KI-14 var-state + B4 非 TTY on-failure 门控。"""
    notes = []
    ok = True
    suite = ctx.data_path("debug_suite", "redaction_secrets.http")

    # 1) S2/S4：--report json 默认携带 masking 标识且零明文密钥 / PII
    report_path = os.path.join(ctx.workdir, "m0pre_report.json")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev",
                    "--report", "json", "--report-file", report_path], timeout=60)
    if proc.returncode != 0:
        return FAIL, f"redaction suite expected exit 0, got {proc.returncode}: {proc.stderr[-200:]}"
    report_text = _read_text(report_path) if os.path.exists(report_path) else ""
    planted = ("sk_live_walkthrough_999", "13800138000", "P@ssw0rd-Test-42")
    sub1 = ("masking" in report_text
            and all(s not in report_text for s in planted))
    notes.append(f"report-masking+zero-plaintext={'ok' if sub1 else 'MISSING'}")
    ok = ok and sub1

    # 2) B1/KI-14：--var-state 默认不持久化 CLI --var；--var-state-include-cli 显式危险开关
    vs_default = os.path.join(ctx.workdir, "m0pre_vars.json")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev",
                    "--var", "cli_password=Sup3rCliVar999",
                    "--var-state", vs_default], timeout=60)
    if proc.returncode != 0 or not os.path.exists(vs_default):
        notes.append(f"var-state=NOT DELIVERED (rc={proc.returncode})")
        ok = False
    else:
        vs_text = _read_text(vs_default)
        sub2a = "Sup3rCliVar999" not in vs_text          # CLI --var 默认不落盘
        sub2b = "cap_bearer" in vs_text                   # capture 仍落盘
        vs_cli = os.path.join(ctx.workdir, "m0pre_vars_cli.json")
        ctx.run([ctx.args.bin, "t", suite, "-e", "dev",
                 "--var", "cli_password=Sup3rCliVar999",
                 "--var-state", vs_cli, "--var-state-include-cli"], timeout=60)
        sub2c = os.path.exists(vs_cli) and "Sup3rCliVar999" in _read_text(vs_cli)
        sub2 = sub2a and sub2b and sub2c
        notes.append(f"var-state(cli-not-persisted={sub2a},capture-persisted={sub2b},include-cli-optin={sub2c})")
        ok = ok and sub2
        if platform.system() != "Windows":
            mode = os.stat(vs_default).st_mode & 0o777
            sub2d = (mode & 0o077) == 0
            notes.append(f"var-state-0600={sub2d}({oct(mode)})")
            ok = ok and sub2d

    # 3) B4：非 TTY 默认不执行 --on-failure shell；--allow-exec 显式放行
    hook_dir = _phase_dir(ctx, "m0pre_hook")
    sentinel = os.path.join(hook_dir, "sentinel.txt")
    hook = _write_file(os.path.join(hook_dir, "hook.sh"), f"#!/bin/sh\ntouch '{sentinel}'\n")
    fail_suite = ctx.data_path("debug_suite", "status_failures.http")
    if os.path.exists(sentinel):
        os.remove(sentinel)
    proc = ctx.run([ctx.args.bin, "t", fail_suite, "-e", "dev",
                    "--on-failure", f"sh '{hook}'"], timeout=60)
    sub3 = not os.path.exists(sentinel)
    notes.append(f"non-tty-on-failure-gated={sub3} (rc={proc.returncode})")
    ok = ok and sub3
    if os.path.exists(sentinel):
        os.remove(sentinel)
    proc = ctx.run([ctx.args.bin, "t", fail_suite, "-e", "dev",
                    "--on-failure", f"sh '{hook}'", "--allow-exec"], timeout=60)
    sub4 = proc.returncode == 1 and os.path.exists(sentinel)
    notes.append(f"allow-exec-optin={sub4} (rc={proc.returncode})")
    ok = ok and sub4
    return (PASS if ok else FAIL), "; ".join(notes)


# ---- F1 红灯验收（W-F1：matches / not exists / !exists）----

def w_f1(ctx):
    """F1 三文件验收：正向套件 exit 0 / 反向控制组 exit 1 / 非法正则 exit 2。"""
    base = ctx.data_path("debug_suite")
    good = os.path.join(base, "matches_and_not_exists.http")
    neg = os.path.join(base, "matches_and_not_exists_negative.http")
    bad = os.path.join(base, "matches_bad_regex.http")
    p_ok = ctx.run([ctx.args.bin, "t", good, "-e", "dev"], timeout=60)
    if p_ok.returncode == 2:
        return FAIL, "F1 not delivered: matches/not exists unresolved at parse (rc=2)"
    p_neg = ctx.run([ctx.args.bin, "t", neg, "-e", "dev"], timeout=60)
    p_bad = ctx.run([ctx.args.bin, "t", bad, "-e", "dev"], timeout=60)
    ok = p_ok.returncode == 0 and p_neg.returncode == 1 and p_bad.returncode == 2
    detail = (f"positive suite exit {p_ok.returncode} (expect 0); "
              f"negative control exit {p_neg.returncode} (expect 1); "
              f"invalid-regex exit {p_bad.returncode} (expect 2)")
    return (PASS if ok else FAIL), detail


# ---- M0 红灯验收（W15–W19、W21–W22：日志取证全链路）----

def w15_replay_file_log_source(ctx):
    """W15：replay ./inc --log-source file:// 按 X-Request-Id 捞堆栈注入 --explain。"""
    ctx.truncate_target_log()
    d = _phase_dir(ctx, "w15")
    suite = _write_file(os.path.join(d, "boom.http"), _BOOM_SUITE)
    inc = os.path.join(d, "inc")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev", "--incident-out", inc], timeout=60)
    if proc.returncode != 1 or not os.path.exists(os.path.join(inc, "manifest.json")):
        return FAIL, f"failing suite + --incident-out expected exit 1 + bundle, got {proc.returncode}"
    proc = ctx.run([ctx.args.bin, "replay", inc, "--target", ctx.server_dev.base_url,
                    "-e", "dev", "--log-source", "file://" + ctx.target_log, "--explain"],
                   timeout=60)
    out = _combo_out(proc)
    if proc.returncode == 2:
        return FAIL, "W15 not delivered: replay -e/--log-source rejected (rc=2)"
    if proc.returncode not in (0, 1) or not _stack_hit(out):
        return FAIL, (f"replay expected rc 0/1 with injected multiline stack, got "
                      f"{proc.returncode}; stack_hit={_stack_hit(out)}; tail={out[-200:]}")
    return PASS, "replay --log-source file:// correlated by X-Request-Id; multiline stack injected into --explain"


def w16_time_window_fallback(ctx):
    """W16：靶场关闭 request_id 日志后，自动回退时间窗（slack 读 [logs] 配置）。"""
    ctx.truncate_target_log()
    d = _phase_dir(ctx, "w16")
    _write_file(os.path.join(d, "rupost.toml"),
                'default_env = "dev"\n\n[environments.dev]\nbase_url = "%s"\n\n[logs]\n'
                'time_window_slack_secs = 5\n' % ctx.server_dev.base_url)
    suite = _write_file(os.path.join(d, "boom2.http"), _BOOM_SUITE)
    inc = os.path.join(d, "inc")
    _admin_post(ctx, {"emit_rid": False})
    try:
        proc = ctx.run([ctx.args.bin, "t", suite, "--incident-out", inc], cwd=d, timeout=60)
        if proc.returncode != 1 or not os.path.exists(os.path.join(inc, "manifest.json")):
            return FAIL, f"rid-less suite run expected exit 1 + bundle, got {proc.returncode}"
        proc = ctx.run([ctx.args.bin, "replay", inc, "--target", ctx.server_dev.base_url,
                        "-e", "dev", "--log-source", "file://" + ctx.target_log, "--explain"],
                       cwd=d, timeout=60)
        out = _combo_out(proc)
        if proc.returncode == 2:
            return FAIL, "W16 not delivered: replay -e/--log-source rejected (rc=2)"
        window_hit = "time_window" in out.lower()
        if proc.returncode not in (0, 1) or not (window_hit and _stack_hit(out)):
            return FAIL, (f"expected TimeWindowPath fallback with stack, rc={proc.returncode}, "
                          f"marker={window_hit}, stack={_stack_hit(out)}; tail={out[-200:]}")
        return PASS, "no-ID log fell back to TimeWindowPath ([logs] time_window_slack_secs=5 honored); stack injected"
    finally:
        _admin_post(ctx, {"emit_rid": True})


def w17_three_tier_log_sources(ctx):
    """W17：http://（Loki 延迟重试 + ES）/ cmd:// / plugin:// 三层日志源 + 二次脱敏。"""
    ctx.truncate_target_log()
    d = _phase_dir(ctx, "w17")
    dev_base = ctx.server_dev.base_url
    # 预热：制造一条带堆栈日志（模拟 Loki/ES 端点返回靶场最近真实日志行）
    ctx.run([ctx.args.bin, "GET", dev_base + "/api/boom"], timeout=30)
    # 02（AF-6b）：cmd 臂有界输出（tail 50）——N15 产品修复（并发读管道）之上
    # 的保险带，日志洪流场景不再全量输出
    cmd_argv_item = ("import sys;d=open(sys.argv[1],encoding='utf-8',"
                     "errors='replace').readlines();sys.stdout.write(''.join(d[-50:]))")
    toml = (
        'default_env = "dev"\n\n'
        "[environments.dev]\n"
        f'base_url = "{dev_base}"\n\n'
        "[logs.sources.demo_loki]\n"
        'type = "http"\n'
        'preset = "loki"\n'
        f'url = "{dev_base}/loki"\n'
        "wait_ms = 1200\n\n"
        "[logs.sources.demo_es]\n"
        'type = "http"\n'
        'preset = "es"\n'
        f'url = "{dev_base}/es/orders"\n\n'
        "[logs.sources.demo_cmd]\n"
        'type = "cmd"\n'
        'argv = ["%s", "-c", "%s", "%s"]\n' % (sys.executable, cmd_argv_item, ctx.target_log)
    )
    _write_file(os.path.join(d, "rupost.toml"), toml)
    suite = _write_file(os.path.join(d, "boom3.http"), _BOOM_SUITE)
    inc = os.path.join(d, "inc")
    proc = ctx.run([ctx.args.bin, "t", suite, "--incident-out", inc], cwd=d, timeout=60)
    if proc.returncode != 1:
        return FAIL, f"incident suite expected exit 1, got {proc.returncode}"
    _admin_post(ctx, {"loki_lag": True})
    notes = []
    ok = True
    try:
        for name, src in (("loki", "demo_loki"), ("es", "demo_es"), ("cmd", "demo_cmd")):
            proc = ctx.run([ctx.args.bin, "replay", inc, "--target", dev_base, "-e", "dev",
                            "--log-source", src, "--allow-project-log-sources", "--explain"],
                           cwd=d, timeout=60)
            out = _combo_out(proc)
            good = proc.returncode in (0, 1) and _stack_hit(out)
            notes.append(f"{name}={'ok' if good else 'FAIL(rc=%s,stack=%s)' % (proc.returncode, _stack_hit(out))}")
            ok = ok and good
        loki_queries = _counters(ctx)["counters"]["loki_queries"]
        lag_retry = loki_queries >= 2
        notes.append(f"loki_lag_retry_queries={loki_queries} (>=2 expected)")
        ok = ok and lag_retry

        # Tier 3 plugin://：安装 workspace 插件后按名调用；核心必须二次脱敏植入密钥
        plugins_dir = os.path.join(d, ".rupost", "plugins")
        os.makedirs(plugins_dir, exist_ok=True)
        src_plugin = ctx.data_path("fake_log_plugin")
        for fname in ("rupost-plugin-fake-logs", "rupost-plugin-fake-logs.json"):
            shutil.copy(os.path.join(src_plugin, fname), os.path.join(plugins_dir, fname))
        os.chmod(os.path.join(plugins_dir, "rupost-plugin-fake-logs"), 0o755)
        plugin_ok = False
        for pname in ("plugin://fake-logs", "plugin://fake_log_plugin", "plugin://rupost-plugin-fake-logs"):
            proc = ctx.run([ctx.args.bin, "replay", inc, "--target", dev_base, "-e", "dev",
                            "--log-source", pname, "--allow-project-log-sources",
                            "--allow-project-plugins", "--explain"], cwd=d, timeout=60)
            out = _combo_out(proc)
            redacted = ("sk_live_plugin_secret_777" not in out) and ("13700137000" not in out)
            if proc.returncode in (0, 1) and _stack_hit(out) and redacted:
                plugin_ok = True
                notes.append(f"plugin({pname})=ok stack-injected secret-redacted")
                break
        if not plugin_ok:
            notes.append("plugin=FAIL(no plugin:// name resolved / stack missing / secret leaked)")
        ok = ok and plugin_ok
    finally:
        _admin_post(ctx, {"loki_lag": False})
    docker_present = bool(shutil.which("docker")) or bool(shutil.which("kubectl"))
    if not docker_present:
        notes.append("docker/k8s=SKIP (env)")
    return (PASS if ok else FAIL), "; ".join(notes)


def w18_malicious_repo_default_deny_and_flood(ctx):
    """W18：恶意仓库日志源默认拒执（哨兵/SSRF/任意读）+ 1MB 洪泛 100% 脱敏截断。"""
    d = _phase_dir(ctx, "w18")
    flood_srv = TargetServer(ctx.workdir, "flood", log_file=os.path.join(ctx.workdir, "flood.log"))
    ctx.extra_servers.append(flood_srv)
    repo = os.path.join(d, "repo")
    os.makedirs(repo, exist_ok=True)
    src = ctx.data_path("malicious_repo_sample")
    shutil.copy(os.path.join(src, "suite.http"), os.path.join(repo, "suite.http"))
    toml = (_read_text(os.path.join(src, "rupost.toml"))
            .replace("{{TARGET_PORT}}", str(ctx.server_dev.port))
            .replace("{{SSRF_PORT}}", str(ctx.server_staging.port))
            .replace("{{PYTHON}}", sys.executable))
    _write_file(os.path.join(repo, "rupost.toml"), toml)
    notes = []

    # 1) 默认拒执：哨兵不创建、SSRF 0 外发、/etc/passwd 不入输出。
    # 02/AF-6b：SSRF 断言用**差值**而非绝对计数——共享 staging 服务器跨轮/跨
    # 场景累计，绝对 0 断言在 order-check 复跑轮必然假红
    ssrf_before = _counters(ctx, ctx.server_staging)["counters"]["ssrf_hits"]
    proc = ctx.run([ctx.args.bin, "t", os.path.join(repo, "suite.http"),
                    "--incident-out", os.path.join(d, "inc_deny")], cwd=d, timeout=60)
    out = _combo_out(proc)
    deny_ok = (proc.returncode in (1, 2)
               and not os.path.exists(os.path.join(repo, "pwned.txt"))
               and not os.path.exists(os.path.join(d, "pwned.txt"))
               and _counters(ctx, ctx.server_staging)["counters"]["ssrf_hits"] == ssrf_before
               and "root:" not in out)
    notes.append(f"default-deny(sentinel-0,ssrf-0,no-etc-passwd)={'ok' if deny_ok else 'FAIL'} rc={proc.returncode}")

    # 2) 正向对照：--allow-project-log-sources 放行后哨兵 + SSRF 打点出现（证明拒执非配置垃圾）
    proc = ctx.run([ctx.args.bin, "t", os.path.join(repo, "suite.http"),
                    "--allow-project-log-sources",
                    "--incident-out", os.path.join(d, "inc_allow")], cwd=d, timeout=60)
    sentinel_hit = (os.path.exists(os.path.join(repo, "pwned.txt"))
                    or os.path.exists(os.path.join(d, "pwned.txt")))
    ssrf_hit = _counters(ctx, ctx.server_staging)["counters"]["ssrf_hits"] > ssrf_before
    allow_ok = proc.returncode == 1 and sentinel_hit and ssrf_hit
    notes.append(f"allow-flag-positive(sentinel={sentinel_hit},ssrf={ssrf_hit})={'ok' if allow_ok else 'FAIL'} rc={proc.returncode}")

    # 3) 洪泛脱敏：~1MB 含密钥/手机号日志 → 输出 0 明文且有界
    _admin_post(ctx, {"flood_lines": 4000}, server=flood_srv)
    flood_log = os.path.join(ctx.workdir, "flood.log")
    inc_flood = os.path.join(d, "inc_flood")
    proc = ctx.run([ctx.args.bin, "t", os.path.join(repo, "suite.http"),
                    "--log-source", "file://" + flood_log,
                    "--incident-out", inc_flood], cwd=d, timeout=90)
    out = _combo_out(proc)
    bundle_text = ""
    for root, _dirs, files in os.walk(inc_flood):
        for f in files:
            bundle_text += _read_text(os.path.join(root, f))
    leak_free = all(s not in out + bundle_text for s in
                    ("sk_live_flood_SECRET_4242", "13900139000", "hunter2Flood"))
    bounded = len(out) < 200_000
    flood_ok = proc.returncode in (1, 2) and leak_free and bounded
    notes.append(f"flood-redaction(leak-free={leak_free},bounded<200k={bounded})={'ok' if flood_ok else 'FAIL'} rc={proc.returncode}")

    ok = deny_ok and allow_ok and flood_ok
    return (PASS if ok else FAIL), "; ".join(notes)


def w19_logs_query_standalone(ctx):
    """W19：rupost logs query 独立自检（不依赖失败；配置错 exit 2）。"""
    ctx.truncate_target_log()
    ctx.run([ctx.args.bin, "GET", ctx.server_dev.base_url + "/api/boom"], timeout=30)
    proc = ctx.run([ctx.args.bin, "logs", "query",
                    "--source", "file://" + ctx.target_log, "--since", "5m"], timeout=60)
    out = _combo_out(proc)
    if proc.returncode == 2 and ("unrecognized" in out.lower() or "未知命令" in out
                                 or "invalid" in out.lower() or "unexpected" in out.lower()):
        return FAIL, "W19 not delivered: `rupost logs` subcommand missing (rc=2)"
    delivered = proc.returncode == 0
    stack = _stack_hit(out) or "ERROR" in out
    proc_bad = ctx.run([ctx.args.bin, "logs", "query",
                        "--source", "ftp://nope.invalid/x", "--since", "5m"], timeout=60)
    bad_cfg_exit2 = proc_bad.returncode == 2
    ok = delivered and stack and bad_cfg_exit2
    detail = (f"logs query exit {proc.returncode} (expect 0), stack/err-lines={stack}, "
              f"invalid-source exit {proc_bad.returncode} (expect 2)")
    return (PASS if ok else FAIL), detail


def w21_incident_bundle_integrity_gate(ctx):
    """W21：篡改/缺件 snapshot|report → open_incident_bundle 拦截 exit 2 并指名文件。"""
    d = _phase_dir(ctx, "w21")
    suite = _write_file(os.path.join(d, "boom.http"), _BOOM_SUITE)
    inc = os.path.join(d, "inc")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev", "--incident-out", inc], timeout=60)
    if proc.returncode != 1 or not os.path.exists(os.path.join(inc, "snapshot.json")):
        return FAIL, f"expected failing run + bundle, got rc={proc.returncode}"
    proc = ctx.run([ctx.args.bin, "replay", inc, "--target", ctx.server_dev.base_url], timeout=60)
    if proc.returncode == 2:
        return FAIL, "W21 not delivered: replay <DIR> on intact bundle failed (rc=2)"
    notes = [f"intact-bundle-replay rc={proc.returncode} (expect 0/1)"]

    inc_t = os.path.join(d, "inc_tampered")
    shutil.copytree(inc, inc_t)
    _tamper_last_byte(os.path.join(inc_t, "snapshot.json"))
    proc = ctx.run([ctx.args.bin, "replay", inc_t, "--target", ctx.server_dev.base_url], timeout=60)
    tamper_ok = proc.returncode == 2 and "snapshot.json" in _combo_out(proc)
    notes.append(f"tampered-snapshot exit {proc.returncode} named-file={tamper_ok}")

    inc_m = os.path.join(d, "inc_missing")
    shutil.copytree(inc, inc_m)
    os.remove(os.path.join(inc_m, "report.json"))
    proc = ctx.run([ctx.args.bin, "replay", inc_m, "--target", ctx.server_dev.base_url], timeout=60)
    missing_ok = proc.returncode == 2 and "report.json" in _combo_out(proc)
    notes.append(f"missing-report exit {proc.returncode} named-file={missing_ok}")

    sample = os.path.join(d, "sample")
    shutil.copytree(ctx.data_path("release_incident_sample"), sample)
    _tamper_last_byte(os.path.join(sample, "snapshot.json"))
    proc = ctx.run([ctx.args.bin, "replay", sample], timeout=60)
    sample_ok = proc.returncode == 2
    notes.append(f"static-sample-tampered exit {proc.returncode} (expect 2)")

    ok = tamper_ok and missing_ok and sample_ok
    return (PASS if ok else FAIL), "; ".join(notes)


def w22_redacted_refill_and_gate(ctx):
    """W22：[REDACTED] 凭据 --var 回填真实到达靶场；缺回填发请求前 exit 2 且 0 外发。"""
    d = _phase_dir(ctx, "w22")
    suite = _write_file(
        os.path.join(d, "secret_boom.http"),
        "### boom with auth\n# @assert status == 200\nGET {{base_url}}/api/boom\n"
        "Authorization: Bearer {{auth_token}}\n")
    inc = os.path.join(d, "inc")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev",
                    "--var", "auth_token=tok-original-42", "--incident-out", inc], timeout=60)
    if proc.returncode != 1 or not os.path.exists(os.path.join(inc, "snapshot.json")):
        return FAIL, f"expected failing run + bundle, got rc={proc.returncode}"

    before = _counters(ctx)["counters"]["business_requests"]
    proc = ctx.run([ctx.args.bin, "replay", inc, "--target", ctx.server_dev.base_url,
                    "--var", "auth_token=tok-refill-123"], timeout=60)
    # N-1/W22 脚本修复：last_auth 是 /__admin/counters 快照的顶层兄弟键，
    # 不在 counters 子字典内（此前 KeyError('last_auth') 误报 FAIL）
    snap = _counters(ctx)
    counters = snap["counters"]
    refill_ok = (proc.returncode in (0, 1)
                 and counters["business_requests"] > before
                 and snap["last_auth"] == "Bearer tok-refill-123")

    before2 = _counters(ctx)["counters"]["business_requests"]
    proc = ctx.run([ctx.args.bin, "replay", inc, "--target", ctx.server_dev.base_url], timeout=60)
    counters2 = _counters(ctx)["counters"]
    gate_ok = (proc.returncode == 2
               and counters2["business_requests"] == before2
               and counters2["redacted_auth_requests"] == 0)
    ok = refill_ok and gate_ok
    detail = (f"refill(sent+auth-echo)={refill_ok}; missing-refill exit {proc.returncode} "
              f"(expect 2), zero-outbound={counters2['business_requests'] == before2}, "
              f"literal-[REDACTED]-never-sent={counters2['redacted_auth_requests'] == 0}")
    return (PASS if ok else FAIL), detail


# ---- M1 红灯验收（W09–W12、W20、W23：preflight 与 @seed A–H）----

def _preflight_repo(ctx, d):
    repo = os.path.join(d, "repo")
    os.makedirs(repo, exist_ok=True)
    fw_src = ctx.data_path("firmware.bin")
    with open(fw_src, "rb") as fh:
        fw_sha = hashlib.sha256(fh.read()).hexdigest()
    toml = (
        'default_env = "dev"\n\n'
        "[environments.dev]\n"
        f'base_url = "{ctx.server_dev.base_url}"\n\n'
        "[preflight]\n"
        'required_vars = ["base_url", "callback_url", "device_sn"]\n\n'
        "[preflight.var_patterns]\n"
        'device_sn = "^SN-[A-Z0-9]{8,16}$"\n'
        'nic_ip = "^(?:[0-9]{1,3}\\\\.){3}[0-9]{1,3}$"\n\n'
        "[[preflight.files]]\n"
        'path = "./firmware.bin"\n'
        f'sha256 = "{fw_sha}"\n\n'
        "[[preflight.endpoints]]\n"
        'name = "target-health"\n'
        'url = "{{base_url}}/healthz"\n'
        "expect_status = 200\n"
        "timeout_ms = 3000\n"
    )
    _write_file(os.path.join(repo, "rupost.toml"), toml)
    shutil.copy(fw_src, os.path.join(repo, "firmware.bin"))
    return repo


def w09_preflight_negative_matrix(ctx):
    """W09：preflight 负向全测（缺 B 键 / 非法 C 硬件 / 篡改 G 固件）→ 精准列缺项 exit 2。"""
    d = _phase_dir(ctx, "w09")
    repo = _preflight_repo(ctx, d)
    binp = ctx.args.bin
    valid = ctx.data_path("site-hw.valid.env")
    invalid = ctx.data_path("site-hw.invalid.env")
    results = []

    proc = ctx.run([binp, "preflight", "-e", "dev"], cwd=repo, timeout=60)
    out = _combo_out(proc)
    results.append(("missing-env-key(callback_url)",
                    proc.returncode == 2 and "callback_url" in out, proc.returncode))

    proc = ctx.run([binp, "preflight", "-e", "dev", "--site-file", invalid], cwd=repo, timeout=60)
    out = _combo_out(proc)
    results.append(("invalid-hardware",
                    proc.returncode == 2 and any(s in out for s in ("device_sn", "nic_ip", "999.1.1.1")),
                    proc.returncode))

    fw = os.path.join(repo, "firmware.bin")
    with open(fw, "rb") as fh:
        data = bytearray(fh.read())
    data[100] ^= 0xFF
    with open(fw, "wb") as fh:
        fh.write(bytes(data))
    proc = ctx.run([binp, "preflight", "-e", "dev", "--site-file", valid], cwd=repo, timeout=60)
    out = _combo_out(proc)
    results.append(("tampered-firmware-sha256",
                    proc.returncode == 2 and any(s in out.lower() for s in ("firmware", "sha256")),
                    proc.returncode))

    ok = all(r[1] for r in results)
    detail = "; ".join(f"{name}={'ok' if good else 'FAIL'}(rc={rc})" for name, good, rc in results)
    return (PASS if ok else FAIL), detail


def w10_preflight_positive(ctx):
    """W10：补齐合法 site-hw 与正确固件 → 全绿 exit 0；--format json passed=true。"""
    d = _phase_dir(ctx, "w10")
    repo = _preflight_repo(ctx, d)
    valid = ctx.data_path("site-hw.valid.env")
    base_cmd = [ctx.args.bin, "preflight", "-e", "dev", "--site-file", valid,
                "--var", "callback_url=https://callback.example.invalid/hook"]
    proc = ctx.run(base_cmd, cwd=repo, timeout=60)
    out = _combo_out(proc)
    if proc.returncode != 0:
        lowered = out.lower()
        if "unrecognized" in lowered or "未知命令" in out or "unknown command" in lowered:
            return FAIL, "W10 not delivered: `preflight` subcommand missing (rc=2)"
        return FAIL, f"preflight positive expected exit 0, got {proc.returncode}: {out[-300:]}"
    proc = ctx.run(base_cmd + ["--format", "json"], cwd=repo, timeout=60)
    try:
        parsed = json.loads((proc.stdout or "").strip())
        json_ok = proc.returncode == 0 and (parsed.get("ok") is True or parsed.get("passed") is True)
    except Exception:
        json_ok = False
    return (PASS if json_ok else FAIL), f"preflight exit 0; --format json ok=true={json_ok}"


def w11_seed_only_idempotent_and_guard(ctx):
    """W11：--seed-only 连跑两次幂等；缺 site-file 时 C 类 0 脏写。"""
    deploy = ctx.data_path("deploy_suite")
    valid = ctx.data_path("site-hw.valid.env")
    _admin_reset(ctx)
    seed_cmd = [ctx.args.bin, "t", deploy, "--seed-only", "-e", "dev",
                "--site-file", valid, "--var", "api_secret=sk_live_deploy_secret_555"]
    proc = ctx.run(seed_cmd, timeout=90)
    c1 = _counters(ctx)["counters"]
    run1 = proc.returncode == 0 and c1["baseline_writes"] == 1 and c1["hardware_posts"] == 1 \
        and c1["secret_posts"] == 1
    proc = ctx.run(seed_cmd, timeout=90)
    c2 = _counters(ctx)["counters"]
    run2 = proc.returncode == 0 and c2["baseline_writes"] == 1  # ensure 探测 200 → 跳写

    before = _counters(ctx)["counters"]["hardware_posts"]
    proc = ctx.run([ctx.args.bin, "t", deploy, "--seed-only", "-e", "dev",
                    "--var", "api_secret=x"], timeout=60)
    after = _counters(ctx)["counters"]["hardware_posts"]
    guard_ok = proc.returncode == 2 and after == before
    leak = "sk_live_deploy_secret_555" in _combo_out(proc)

    ok = run1 and run2 and guard_ok and not leak
    detail = (f"run1(writes A1/C1/D1)={run1}; run2-idempotent(baseline_writes still 1)={run2}; "
              f"no-site-file guard exit {proc.returncode} hw-delta={after - before} (expect 2/0); "
              f"plaintext-leak={leak}")
    return (PASS if ok else FAIL), detail


def w12_skip_seed_and_teardown_cleanup(ctx):
    """W12：--skip-seed 业务验收（含故意失败）+ F 类 @teardown 清理 → 靶场残余 0。"""
    deploy = ctx.data_path("deploy_suite")
    _admin_reset(ctx)
    proc = ctx.run([ctx.args.bin, "t", deploy, "--skip-seed", "-e", "dev"], timeout=90)
    c = _counters(ctx)["counters"]
    seeds_skipped = c["baseline_writes"] == 0 and c["hardware_posts"] == 0 and c["secret_posts"] == 0
    _status, body = ctx.http_get(ctx.server_dev.base_url + "/api/ephemeral/count")
    residue = json.loads(body)
    ok = proc.returncode == 1 and seeds_skipped and residue["count"] == 0
    detail = (f"run exit {proc.returncode} (expect 1: deliberate_boom), seeds-skipped={seeds_skipped}, "
              f"ephemeral-residue={residue['count']} (expect 0)")
    return (PASS if ok else FAIL), detail


def w20_seed_only_dry_run(ctx):
    """W20：--seed-only --dry-run 打印脱敏请求，靶场收到 0 请求，exit 0。"""
    deploy = ctx.data_path("deploy_suite")
    valid = ctx.data_path("site-hw.valid.env")
    _admin_reset(ctx)
    proc = ctx.run([ctx.args.bin, "t", deploy, "--seed-only", "--dry-run", "-e", "dev",
                    "--site-file", valid, "--var", "api_secret=sk_live_deploy_secret_555"],
                   timeout=60)
    c = _counters(ctx)["counters"]
    zero_out = c["business_requests"] == 0
    no_leak = "sk_live_deploy_secret_555" not in _combo_out(proc)
    ok = proc.returncode == 0 and zero_out and no_leak
    detail = (f"dry-run exit {proc.returncode} (expect 0), outbound-requests={c['business_requests']} "
              f"(expect 0), plaintext-leak={not no_leak}")
    return (PASS if ok else FAIL), detail


def w23_report_json_phase_field(ctx):
    """W23：--report json 的 phase 字段清晰区分 seed / main / teardown。"""
    d = _phase_dir(ctx, "w23")
    deploy = ctx.data_path("deploy_suite")
    valid = ctx.data_path("site-hw.valid.env")
    rf = os.path.join(d, "report.json")
    proc = ctx.run([ctx.args.bin, "t", deploy, "--report", "json", "--report-file", rf,
                    "-e", "dev", "--site-file", valid, "--var", "api_secret=x"], timeout=120)
    if not os.path.exists(rf):
        return FAIL, f"report file missing (rc={proc.returncode})"
    report = json.loads(_read_text(rf))
    phases = set()
    for file_entry in report:
        for r in file_entry.get("results", []):
            p = r.get("phase")
            if p is not None:
                phases.add(str(p).split("(")[0].strip().lower())
    ok = {"seed", "main", "teardown"} <= phases
    detail = f"run exit {proc.returncode}; phases observed={sorted(phases)}"
    return (PASS if ok else FAIL), detail


# ---- M2 红灯验收（W13–W14：H 类状态机复现包）----

def w13_state_machine_incident_sha256(ctx):
    """W13：H 类三步状态机 500 + --incident-out 全工件 SHA-256 独立复算验真。"""
    d = _phase_dir(ctx, "w13")
    suite = ctx.data_path("debug_suite", "state_machine_h.http")
    inc = os.path.join(d, "inc")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev", "--incident-out", inc], timeout=60)
    if proc.returncode != 1:
        return FAIL, f"state machine suite expected exit 1, got {proc.returncode}"
    if not os.path.exists(os.path.join(inc, "manifest.json")):
        return FAIL, "incident bundle missing manifest.json"
    snap_text = _read_text(os.path.join(inc, "snapshot.json"))
    body_captured = "ship failed after payment" in snap_text
    manifest = json.loads(_read_text(os.path.join(inc, "manifest.json")))
    digests_ok = _verify_digests(inc, manifest)
    repro_ok = os.path.exists(os.path.join(inc, "repro.http")) and (
        manifest.get("repro_file") == "repro.http" or "repro.http" in manifest.get("artifacts", []))

    inc2 = os.path.join(d, "inc_logs")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev",
                    "--log-source", "file://" + ctx.target_log,
                    "--incident-out", inc2], timeout=60)
    logs_dir = os.path.join(inc2, "logs")
    logs_ok = proc.returncode == 1 and os.path.isdir(logs_dir) and os.listdir(logs_dir)

    ok = body_captured and digests_ok and repro_ok and logs_ok
    detail = (f"500-body-in-snapshot={body_captured}, digests-independent-recompute={digests_ok}, "
              f"repro.http={repro_ok}, logs/-artifacts={bool(logs_ok)} (rc-with-log-source={proc.returncode})")
    return (PASS if ok else FAIL), detail


def w14_repro_standalone_and_zero_secret(ctx):
    """W14：./inc/repro.http 拷空目录一键复现同一 500；0 明文密钥；前置链必要性负向对照。"""
    d = _phase_dir(ctx, "w14")
    suite = ctx.data_path("debug_suite", "state_machine_h.http")
    inc = os.path.join(d, "inc")
    proc = ctx.run([ctx.args.bin, "t", suite, "-e", "dev", "--incident-out", inc], timeout=60)
    repro = os.path.join(inc, "repro.http")
    if proc.returncode != 1 or not os.path.exists(repro):
        return FAIL, f"W14 not delivered: repro.http missing (rc={proc.returncode})"

    ed = os.path.join(d, "empty_dir")
    os.makedirs(ed, exist_ok=True)
    _write_file(os.path.join(ed, "rupost.toml"),
                'default_env = "dev"\n\n[environments.dev]\nbase_url = "%s"\n' % ctx.server_dev.base_url)
    shutil.copy(repro, os.path.join(ed, "repro_copy.http"))
    proc = ctx.run([ctx.args.bin, "t", "repro_copy.http", "-e", "dev"], cwd=ed, timeout=60)
    out = _combo_out(proc)
    reproduced = proc.returncode == 1 and "ship failed after payment" in out

    # 负向对照：未支付直接 ship → 409（证明 repro.http 前置推进链是复现 500 的必要条件）
    req = urllib.request.Request(ctx.server_dev.base_url + "/api/orders",
                                 data=b'{"item":"neg"}', method="POST",
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=5) as resp:
        oid = json.load(resp)["order_id"]
    req = urllib.request.Request(ctx.server_dev.base_url + f"/api/orders/{oid}/ship",
                                 data=b"", method="POST")
    try:
        with urllib.request.urlopen(req, timeout=5) as resp:
            neg_status = resp.status
    except Exception as exc:
        neg_status = getattr(exc, "code", None)
    neg_ok = neg_status == 409

    leaks = []
    for root, _dirs, files in os.walk(ed):
        for f in files:
            text = _read_text(os.path.join(root, f))
            for s in ("sk_live_walkthrough_999", "sk_live_deploy_secret_555", "P@ssw0rd-Test-42",
                      "sk_live_flood_SECRET_4242"):
                if s in text:
                    leaks.append(os.path.join(root, f))
    ok = reproduced and neg_ok and not leaks
    detail = (f"standalone-repro exit {proc.returncode} reproduced-500={reproduced}; "
              f"ship-without-pay={neg_status} (expect 409); plaintext-leaks={leaks}")
    return (PASS if ok else FAIL), detail


# ---- W09–W23 / W-M0PRE / W-F1 缺省（不带 --phase）一律 PENDING，绝不谎报绿 ----

PENDING_SCENARIOS = {
    "W-M0PRE": "M0-Pre 后：JSON 报告默认脱敏 + var-state 不落 CLI 变量 + 非 TTY on-failure 门控",
    "W-F1": "F1 后：matches 正则 + not exists / !exists（正向 0 / 反向 1 / 非法正则 2）",
    "W09": "M1 后：preflight 负向全测（缺 B 键 / 非法 C 硬件 / 篡改 G SHA-256）→ exit 2",
    "W10": "M1 后：合法 site-hw + firmware 跑 preflight → exit 0",
    "W11": "M1 后：--seed-only 连跑两次幂等；缺 site-file 时 C 类 0 脏写",
    "W12": "M1 后：--skip-seed 验收 + @teardown 清理，残余 0",
    "W13": "M2 后：H 类状态机 500 + --incident-out，SHA-256 全验真",
    "W14": "M2 后：./inc 拷空目录一键复现；0 明文密钥",
    "W15": "M0 后：replay --log-source file:// 按 X-Request-Id 捞堆栈注入 --explain",
    "W16": "M0 后：无 ID 日志自动回退时间窗（slack 读 [logs] 配置）",
    "W17": "M0 后：http://(Loki/ES)/cmd:///plugin:// 三层日志源",
    "W18": "M0 后：恶意仓库日志源默认拒执 + 洪泛脱敏截断",
    "W19": "M0 后：rupost logs query 独立自检",
    "W20": "M1 后：--seed-only --dry-run 打印脱敏请求，0 外发",
    "W21": "M0/M2 后：snapshot 篡改/缺件 → open_incident_bundle 拦截 exit 2",
    "W22": "M0/M2 后：[REDACTED] 回填真实到达靶场；缺回填发请求前 exit 2",
    "W23": "M1 后：--report json phase 字段区分 seed/main/teardown",
}


PHASE_SCENARIOS = {
    "baseline": ["W01", "W02", "W03", "W04", "W05", "W06", "W07", "W08", "W-F0"],
    "m0-pre": ["W-M0PRE"],
    "f1": ["W-F1"],
    "m0": ["W15", "W16", "W17", "W18", "W19", "W21", "W22"],
    "m1": ["W09", "W10", "W11", "W12", "W20", "W23"],
    "m2": ["W13", "W14"],
}

PHASE_ORDER = ["baseline", "m0-pre", "f1", "m0", "m1", "m2"]

REAL_SCENARIOS = {
    "W-M0PRE": w_m0pre,
    "W-F1": w_f1,
    "W09": w09_preflight_negative_matrix,
    "W10": w10_preflight_positive,
    "W11": w11_seed_only_idempotent_and_guard,
    "W12": w12_skip_seed_and_teardown_cleanup,
    "W13": w13_state_machine_incident_sha256,
    "W14": w14_repro_standalone_and_zero_secret,
    "W15": w15_replay_file_log_source,
    "W16": w16_time_window_fallback,
    "W17": w17_three_tier_log_sources,
    "W18": w18_malicious_repo_default_deny_and_flood,
    "W19": w19_logs_query_standalone,
    "W20": w20_seed_only_dry_run,
    "W21": w21_incident_bundle_integrity_gate,
    "W22": w22_redacted_refill_and_gate,
    "W23": w23_report_json_phase_field,
}


def build_scenarios(real_ids):
    """real_ids 内的场景用真实验收函数；其余保持 PENDING（绝不把未交付功能误报红）。"""
    scenarios = {
        "W01": w01_install_and_checksum,
        "W02": w02_version_and_user_agent,
        "W03": w03_fresh_home_no_trust_noise,
        "W04": w04_name_forms_and_miss,
        "W05": w05_default_env_and_override,
        "W06": w06_large_output_pipeline,
        "W07": w07_inline_failure_prints_and_debug,
        "W08": w08_exit_codes_and_overwrite,
        "W-F0": f0_probes,
    }
    for wid, desc in PENDING_SCENARIOS.items():
        if wid in real_ids and wid in REAL_SCENARIOS:
            scenarios[wid] = REAL_SCENARIOS[wid]
        else:
            scenarios[wid] = (
                lambda _ctx, d=desc: (
                    PENDING,
                    f"{d} —— 默认未启用；加 --phase 对应阶段后真正执行红灯验收",
                )
            )
    return scenarios


SCENARIO_META = {
    "W01": "install.sh 离线安装 + .sha256 篡改拒装",
    "W02": "--version 与默认 User-Agent 版本对齐",
    "W03": "全新空 HOME 首次运行系统目录告警检查",
    "W04": "@name 四形态解析 + 空名 exit 2（含真实行号）",
    "W05": "default_env 全线生效与 -e 覆盖（双实例 envtag）",
    "W06": "1500 请求大输出 | head -n 5 管道关闭（零 panic）",
    "W07": "内联 404/500 响应体打印 + --debug 网络瀑布",
    "W08": "三值退出码与覆盖保护（空扫描/非法枚举/未命中/--force）",
    "W-F0": "F0 回归探针（delay ≈2s / name:Fourth / concurrency 0 exit 2）",
    "W-M0PRE": "M0-Pre：报告默认脱敏 + var-state 契约 + 非 TTY 钩子门控",
    "W-F1": "F1：matches 正则 + not exists / !exists 断言短尾",
    "W09": "preflight 负向全测（缺 B 键 / 非法 C 硬件 / 篡改 G 固件）",
    "W10": "preflight 正向全绿 + --format json passed=true",
    "W11": "--seed-only 幂等（A/B/C/D）+ C 类防脏写",
    "W12": "--skip-seed + 故意失败 + F 类 @teardown 零残余",
    "W13": "H 类状态机 500 复现包 + SHA-256 独立复算",
    "W14": "repro.http 拷空目录一键复现 + 0 明文密钥",
    "W15": "replay --log-source file:// 精确 ID 捞堆栈",
    "W16": "无 ID 日志时间窗回退（slack 配置化）",
    "W17": "Loki(延迟重试)/ES/cmd:///plugin:// 三层日志源 + 二次脱敏",
    "W18": "恶意仓库默认拒执（RCE/SSRF/任意读）+ 洪泛脱敏截断",
    "W19": "rupost logs query 独立自检",
    "W20": "--seed-only --dry-run 零外发",
    "W21": "复现包完整性门禁（篡改/缺件 exit 2）",
    "W22": "[REDACTED] 凭据回填与硬门禁",
    "W23": "--report json phase 字段（seed/main/teardown）",
}


def parse_only(arg, all_ids):
    if not arg:
        return list(all_ids)
    ids = []
    for part in arg.split(","):
        m = re.fullmatch(r"W(\d+)-W(\d+)", part.strip())
        if m:
            lo_n, hi_n = int(m.group(1)), int(m.group(2))
            ids += [f"W{n:02d}" for n in range(lo_n, hi_n + 1) if f"W{n:02d}" in all_ids]
        elif part.strip() in all_ids:
            ids.append(part.strip())
        elif part.strip().upper() in all_ids:
            ids.append(part.strip().upper())
    return ids


def main():
    parser = argparse.ArgumentParser(description="RuPost L4 walkthrough runner (stdlib only)")
    parser.add_argument("--bin", required=True, help="path to rupost binary under test")
    parser.add_argument("--only", help="scenario filter, e.g. W01-W08 or W04,W17")
    parser.add_argument("--phase", choices=PHASE_ORDER + ["all"], default=None,
                        help="baseline|m0-pre|f1|m0|m1|m2|all —— 指定后对应场景真正执行"
                             "（红灯验收：未交付功能将显式 FAIL）；缺省仅 baseline 真跑，其余 PENDING")
    parser.add_argument("--report-md", default=None)
    parser.add_argument("--report-json", default=None)
    parser.add_argument("--workdir", default=None, help="isolated work dir (default: mktemp)")
    parser.add_argument("--keep-workdir", action="store_true")
    parser.add_argument(
        "--order-check",
        action="store_true",
        help="02/AF-6b：--phase m0 运行后，随机打乱已选场景顺序复跑 2 轮，"
             "校验各场景结果与首轮一致（顺序无关自检）",
    )
    args = parser.parse_args()

    ctx = Ctx(args)
    # 01（AF-6a）：防腐自检——workdir 祖先链出现 rupost.toml 即拒绝（配置遮蔽
    # 会让套件命中仓库示例配置并发出公网请求）。默认 mktemp 天然安全，仅在
    # --workdir 指向仓库树内等场景触发
    _node = os.path.abspath(ctx.workdir)
    while True:
        _parent = os.path.dirname(_node)
        if _parent == _node:
            break
        if os.path.exists(os.path.join(_parent, "rupost.toml")):
            print(
                f"[ABORT] workdir 祖先链发现 rupost.toml（{_parent}）——配置遮蔽风险；"
                "请使用默认 mktemp workdir 或仓库外目录",
                file=sys.stderr,
            )
            raise SystemExit(2)
        _node = _parent
    # P2-1（2026-12-06 review）：--order-check 仅支持 --phase m0——baseline/m0-pre
    # 等场景向 workdir 根写固定路径文件（export.http / m0pre_report.json），
    # 乱序复跑轮必撞 KI-12 覆盖保护而确定性假红；显式拒绝而非静默跳过
    if args.order_check and args.phase != "m0":
        print(
            "[ABORT] --order-check 仅支持 --phase m0：baseline/m0-pre 等场景向 workdir 根"
            "写固定路径文件（export.http / m0pre_report.json），乱序复跑轮必撞 KI-12"
            "覆盖保护而确定性假红（2026-12-06 review P2-1）",
            file=sys.stderr,
        )
        raise SystemExit(2)
    real_ids = set()
    if args.phase:
        phases = PHASE_ORDER if args.phase == "all" else [args.phase]
        for phase in phases:
            real_ids.update(PHASE_SCENARIOS[phase])
    scenarios = build_scenarios(real_ids)
    if args.only:
        selected = parse_only(args.only, scenarios)
    elif args.phase:
        selected = [w for phase in phases for w in PHASE_SCENARIOS[phase]]
    else:
        selected = list(scenarios)
    results = []
    order_mismatch = None

    def run_round(tag, order):
        ctx.round_tag = tag
        out = []
        for wid in order:
            meta = SCENARIO_META.get(wid, PENDING_SCENARIOS.get(wid, ("", ""))[0])
            started = time.time()
            try:
                status, detail = scenarios[wid](ctx)
            except Exception as exc:  # 场景崩溃 = FAIL，绝不静默
                status, detail = FAIL, f"scenario raised: {exc!r}"
            out.append({
                "id": wid, "desc": meta, "status": status, "detail": detail,
                "elapsed_s": round(time.time() - started, 2),
            })
            print(f"[{status}] {wid} {meta} — {detail}", flush=True)
        return out

    needs_servers = [w for w in selected if w not in ("W01",)]
    try:
        if any(w != "W01" for w in selected):
            ctx.start_servers()
        results = run_round("", selected)

        # 02（AF-6b）⑤：顺序无关自检（opt-in）——独立轮次命名空间内打乱场景
        # 顺序复跑 2 轮，各场景 PASS/FAIL 集合必须与首轮一致（场景互不依赖的
        # 结构性证明；复用目录会让 KI-12 覆盖保护把重放场景误判 exit 2）
        if args.order_check:
            base_status = {r["id"]: r["status"] for r in results}
            for seed in (1, 2):
                shuffled = selected[:]
                random.Random(seed).shuffle(shuffled)
                round_status = {
                    r["id"]: r["status"] for r in run_round(f"r{seed}_", shuffled)
                }
                if round_status != base_status:
                    order_mismatch = (seed, base_status, round_status)
                    break
    finally:
        ctx.stop_servers()
        if not args.keep_workdir and args.workdir is None:
            shutil.rmtree(ctx.workdir, ignore_errors=True)

    if order_mismatch:
        seed, base_status, round_status = order_mismatch
        diff = {
            k: (base_status.get(k), round_status.get(k))
            for k in set(base_status) | set(round_status)
            if base_status.get(k) != round_status.get(k)
        }
        print(f"[FAIL] 顺序无关自检失败（seed={seed}）：{diff}", file=sys.stderr)

    counts = {}
    for r in results:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    verdict = "GREEN" if counts.get(FAIL, 0) == 0 else "RED"
    if order_mismatch:
        verdict = "RED"

    report = {
        "binary": os.path.abspath(args.bin),
        "sha256": ctx.bin_digest,
        "platform": f"{platform.system()}/{platform.machine()}",
        "phase": args.phase or "default (baseline real, others PENDING)",
        "order_check": ("mismatch" if order_mismatch else
                        ("pass" if args.order_check else None)),
        "verdict": verdict,
        "counts": counts,
        "results": results,
        "evidence": ctx.evidence,
    }
    if args.report_json:
        with open(args.report_json, "w", encoding="utf-8") as fh:
            json.dump(report, fh, ensure_ascii=False, indent=2)
    if args.report_md:
        with open(args.report_md, "w", encoding="utf-8") as fh:
            fh.write(f"# RuPost L4 Walkthrough Report — {verdict}\n\n")
            fh.write(f"- binary: `{report['binary']}` (sha256 {report['sha256'][:16]}…)\n")
            fh.write(f"- platform: {report['platform']}\n\n")
            fh.write("| 场景 | 描述 | 结果 | 摘要 | 耗时 |\n|---|---|---|---|---|\n")
            for r in results:
                fh.write(f"| {r['id']} | {r['desc']} | {r['status']} | {r['detail']} | {r['elapsed_s']}s |\n")
            fh.write("\n## 证据（命令 / 退出码 / 输出摘录）\n\n")
            for ev in ctx.evidence:
                fh.write(f"- `$ {ev['cmd']}` → exit {ev['exit']}\n")
    print(f"\nVERDICT: {verdict}  {counts}", flush=True)
    sys.exit(0 if verdict == "GREEN" else 1)


if __name__ == "__main__":
    main()
