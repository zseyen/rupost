#!/usr/bin/env bash
# GitHub Action 脚本冒烟：本地 binary 安装、离线下载+SHA-256 校验、JSON 摘要、error 渲染、防 glob、失败复现包输出。
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN="${RUPOST_BIN:-$ROOT/target/release/rupost}"
if [ ! -x "$BIN" ]; then
  echo "missing rupost binary: $BIN" >&2
  exit 1
fi

WORKDIR=$(mktemp -d)
MOCK_PID=""
HTTP_PID=""
cleanup() {
  [ -n "$MOCK_PID" ] && kill "$MOCK_PID" 2>/dev/null && wait "$MOCK_PID" 2>/dev/null || true
  [ -n "$HTTP_PID" ] && kill "$HTTP_PID" 2>/dev/null && wait "$HTTP_PID" 2>/dev/null || true
  rm -rf "$WORKDIR"
}
trap cleanup EXIT

# 反假守护：action.yml 的上传步骤必须包含 always()，否则失败时会被 GitHub Actions 隐式跳过
grep -q "always() && steps.run.outputs.incident-dir != ''" "$ROOT/action.yml"
grep -q "steps.run.outputs.upload-incident == 'bundle'" "$ROOT/action.yml"
grep -q "steps.run.outputs.upload-incident == 'report'" "$ROOT/action.yml"

PORT="${RUPOST_ACTION_TEST_PORT:-19190}"
cat > "$WORKDIR/mock.json" << 'EOF'
[
  {
    "method": "GET",
    "path": "/health",
    "variants": [
      {
        "condition": null,
        "status": 200,
        "headers": { "Content-Type": "application/json" },
        "response_body": "{\"status\":\"ok\"}"
      }
    ]
  }
]
EOF

"$BIN" mock "$WORKDIR/mock.json" --port "$PORT" > "$WORKDIR/mock.log" 2>&1 &
MOCK_PID=$!
ready=0
for _ in $(seq 1 50); do
  if curl -fsS "http://127.0.0.1:${PORT}/health" >/dev/null 2>&1; then
    ready=1
    break
  fi
  sleep 0.1
done
[ "$ready" -eq 1 ] || { echo "mock server did not become ready on port $PORT" >&2; exit 1; }

cat > "$WORKDIR/pass.http" << EOF
### health
GET http://127.0.0.1:${PORT}/health

@assert status == 200
@assert body.status == "ok"
EOF

cat > "$WORKDIR/fail.http" << EOF
### health
GET http://127.0.0.1:${PORT}/health

@assert status == 201
EOF

cat > "$WORKDIR/echo_var.http" << EOF
### var check
GET http://127.0.0.1:${PORT}/health?p={{pattern}}

@assert status == 200
EOF

export GITHUB_ACTION_PATH="$ROOT"
export RUNNER_TEMP="$WORKDIR/runner-temp"
export GITHUB_PATH="$WORKDIR/github_path"
export GITHUB_OUTPUT="$WORKDIR/github_output"
export GITHUB_STEP_SUMMARY="$WORKDIR/summary.md"
mkdir -p "$RUNNER_TEMP"
: > "$GITHUB_PATH"
: > "$GITHUB_OUTPUT"
: > "$GITHUB_STEP_SUMMARY"

INPUT_BINARY="$BIN" bash "$ROOT/.github/rupost-action/install.sh"
grep -q "binary=" "$GITHUB_OUTPUT"

# 离线下载安装 + SHA-256 校验（成功 & 篡改拒绝）
os=$(uname -s)
arch=$(uname -m)
case "$os/$arch" in
  Linux/x86_64) target="x86_64-unknown-linux-musl"; archive="tar.gz"; bin_name="rupost" ;;
  Linux/aarch64|Linux/arm64) target="aarch64-unknown-linux-musl"; archive="tar.gz"; bin_name="rupost" ;;
  Darwin/arm64) target="aarch64-apple-darwin"; archive="tar.gz"; bin_name="rupost" ;;
  Darwin/x86_64) target="x86_64-apple-darwin"; archive="tar.gz"; bin_name="rupost" ;;
  MINGW*|MSYS*|CYGWIN*) target="x86_64-pc-windows-msvc"; archive="zip"; bin_name="rupost.exe" ;;
  *) echo "unsupported runner platform: $os/$arch" >&2; exit 2 ;;
esac

DIST_DIR="$WORKDIR/dist"
PKG_DIR="$WORKDIR/pkg"
mkdir -p "$DIST_DIR" "$PKG_DIR"
cp "$BIN" "$PKG_DIR/$bin_name"
asset="rupost-${target}.${archive}"
if [ "$archive" = "zip" ]; then
  python3 -c "import zipfile,sys; z=zipfile.ZipFile(sys.argv[1],'w'); z.write(sys.argv[2],sys.argv[3]); z.close()" \
    "$DIST_DIR/$asset" "$PKG_DIR/$bin_name" "$bin_name"
else
  tar -czf "$DIST_DIR/$asset" -C "$PKG_DIR" "$bin_name"
fi
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "$DIST_DIR/$asset" | awk '{print $1 "  " "'"$asset"'"}' > "$DIST_DIR/$asset.sha256"
else
  shasum -a 256 "$DIST_DIR/$asset" | awk '{print $1 "  " "'"$asset"'"}' > "$DIST_DIR/$asset.sha256"
fi

DL_PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
python3 -m http.server "$DL_PORT" --bind 127.0.0.1 --directory "$DIST_DIR" > "$WORKDIR/http.log" 2>&1 &
HTTP_PID=$!
for _ in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:${DL_PORT}/${asset}.sha256" >/dev/null 2>&1; then
    break
  fi
  sleep 0.1
done

: > "$GITHUB_OUTPUT"
RUPOST_ACTION_DOWNLOAD_BASE="http://127.0.0.1:${DL_PORT}" \
INPUT_VERSION="" INPUT_BINARY="" \
  bash "$ROOT/.github/rupost-action/install.sh"
downloaded=$(sed -n 's/^binary=//p' "$GITHUB_OUTPUT" | tail -1)
"$downloaded" --version | grep -q "rupost "

# 篡改校验和必须被拒绝
echo "0000000000000000000000000000000000000000000000000000000000000000  ${asset}" > "$DIST_DIR/$asset.sha256"
set +e
bad_out=$(RUPOST_ACTION_DOWNLOAD_BASE="http://127.0.0.1:${DL_PORT}" \
  INPUT_VERSION="" INPUT_BINARY="" \
  bash "$ROOT/.github/rupost-action/install.sh" 2>&1)
bad_code=$?
set -e
[ "$bad_code" -ne 0 ]
echo "$bad_out" | grep -q "REFUSED: checksum mismatch"

# 格式非法校验和必须 exit 2 拒绝
echo "not-a-sha256  ${asset}" > "$DIST_DIR/$asset.sha256"
set +e
fmt_out=$(RUPOST_ACTION_DOWNLOAD_BASE="http://127.0.0.1:${DL_PORT}" \
  INPUT_VERSION="" INPUT_BINARY="" \
  bash "$ROOT/.github/rupost-action/install.sh" 2>&1)
fmt_code=$?
set -e
[ "$fmt_code" -eq 2 ]
echo "$fmt_out" | grep -q "invalid checksum format"

# 可选外网真实 Release 下载校验
if [ "${RUPOST_ACTION_TEST_ONLINE:-0}" = "1" ]; then
  : > "$GITHUB_OUTPUT"
  INPUT_VERSION="" INPUT_BINARY="" bash "$ROOT/.github/rupost-action/install.sh"
  downloaded=$(sed -n 's/^binary=//p' "$GITHUB_OUTPUT" | tail -1)
  "$downloaded" --version | grep -q "rupost "
fi

# 常规通过
: > "$GITHUB_OUTPUT"
: > "$GITHUB_STEP_SUMMARY"
INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=true \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
grep -q "exit-code=0" "$GITHUB_OUTPUT"
grep -q "Result: \*\*passed\*\*" "$GITHUB_STEP_SUMMARY"

# 防 glob：单行通配符参数不得被展开为当前目录文件名
: > "$GITHUB_OUTPUT"
: > "$GITHUB_STEP_SUMMARY"
INPUT_PATHS="$WORKDIR/echo_var.http" \
INPUT_VARS="pattern=*" \
INPUT_STRICT_VARS=true \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
grep -q "exit-code=0" "$GITHUB_OUTPUT"

# 失败复现包
: > "$GITHUB_OUTPUT"
: > "$GITHUB_STEP_SUMMARY"
set +e
INPUT_PATHS="$WORKDIR/fail.http" \
INPUT_STRICT_VARS=true \
INPUT_INCIDENT_OUT="$WORKDIR/incident" \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
fail_code=$?
set -e
[ "$fail_code" -eq 1 ]
grep -q "exit-code=1" "$GITHUB_OUTPUT"
grep -q "Result: \*\*failed\*\*" "$GITHUB_STEP_SUMMARY"
grep -q "incident-dir=$WORKDIR/incident" "$GITHUB_OUTPUT"
test -f "$WORKDIR/incident/repro.http"
grep -q "rupost t $WORKDIR/incident/repro.http" "$GITHUB_STEP_SUMMARY"
report_path=$(sed -n 's/^report-file=//p' "$GITHUB_OUTPUT" | tail -1)
test -n "$report_path"
test -f "$report_path"

# 同 RUNNER_TEMP 第二次运行不得复用上一次报告
: > "$GITHUB_OUTPUT"
: > "$GITHUB_STEP_SUMMARY"
set +e
INPUT_PATHS="$WORKDIR/missing.http" \
INPUT_STRICT_VARS=true \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
missing_code=$?
set -e
[ "$missing_code" -eq 2 ]
grep -q "exit-code=2" "$GITHUB_OUTPUT"
second_report=$(sed -n 's/^report-file=//p' "$GITHUB_OUTPUT" | tail -1)
[ "$second_report" != "$report_path" ]
if [ -n "$second_report" ]; then
  ! grep -q "status == 201" "$second_report"
fi
! grep -q "status == 201" "$GITHUB_STEP_SUMMARY"

# True 视为开启；非法布尔值在发请求前 exit 2
: > "$GITHUB_OUTPUT"
INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=True \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
grep -q "exit-code=0" "$GITHUB_OUTPUT"

set +e
bad_bool=$(INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=yes \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh" 2>&1)
bad_bool_code=$?
set -e
[ "$bad_bool_code" -eq 2 ]
echo "$bad_bool" | grep -q "invalid boolean input strict-vars"

# upload-incident 大小写不敏感；非法值在发请求前 exit 2
: > "$GITHUB_OUTPUT"
INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=true \
INPUT_UPLOAD_INCIDENT=False \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
grep -q "upload-incident=false" "$GITHUB_OUTPUT"

: > "$GITHUB_OUTPUT"
INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=true \
INPUT_UPLOAD_INCIDENT=Report \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
grep -q "upload-incident=report" "$GITHUB_OUTPUT"

set +e
bad_upload=$(INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=true \
INPUT_UPLOAD_INCIDENT=yes \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh" 2>&1)
bad_upload_code=$?
set -e
[ "$bad_upload_code" -eq 2 ]
echo "$bad_upload" | grep -q "invalid upload-incident"

# 复现包输出回归：仅上传本次新建且内容安全的复现包
python3 - "$ROOT" "$BIN" "$WORKDIR" <<'PY'
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

root, binary, fixtures = map(Path, sys.argv[1:])

with tempfile.TemporaryDirectory(prefix="rupost-incident-action-") as tmp:
    base = Path(tmp).resolve()
    outside = base / "outside"
    outside.mkdir()
    (outside / "secret.txt").write_text("outside data", encoding="utf-8")

    def run(name, incident, setup=None, fake=None, success=False, expect=False, expected_code=None):
        case = base / name
        work = case / "work"
        runner = case / "runner"
        work.mkdir(parents=True)
        runner.mkdir()
        shutil.copy(fixtures / "fail.http", work / "fail.http")
        shutil.copy(fixtures / "pass.http", work / "pass.http")
        if setup:
            setup(work)
        value = incident(work) if callable(incident) else incident
        output = case / "output"
        summary = case / "summary"
        output.write_text("", encoding="utf-8")
        summary.write_text("", encoding="utf-8")
        env = dict(os.environ)
        for key in list(env):
            if key.startswith("INPUT_"):
                del env[key]
        env.update(
            GITHUB_ACTION_PATH=str(root),
            RUNNER_TEMP=str(runner),
            GITHUB_OUTPUT=str(output),
            GITHUB_STEP_SUMMARY=str(summary),
            INPUT_PATHS="pass.http" if success else "fail.http",
            INPUT_STRICT_VARS="true",
            INPUT_INCIDENT_OUT=value,
            INPUT_WORKING_DIRECTORY=str(work),
            RUPOST_BIN=str(binary),
        )
        if fake:
            wrapper = case / "fake-rupost"
            wrapper.write_text(
                f"#!{sys.executable}\n"
                "import os, shutil, sys\n"
                "from pathlib import Path\n"
                f"target = Path({value!r})\n"
                f"mode = {fake!r}\n"
                f"outside = {str(outside)!r}\n"
                f"source = Path({str(base / 'nested' / 'work' / 'artifacts' / 'incident')!r})\n"
                "if mode == 'none':\n"
                "    sys.exit(2)\n"
                "if mode == 'incomplete':\n"
                "    target.mkdir(parents=True)\n"
                "    (target / 'other.txt').write_text('other')\n"
                "    sys.exit(1)\n"
                "shutil.copytree(source, target)\n"
                "if mode == 'inner-file-link':\n"
                "    (target / 'report.json').unlink()\n"
                "    (target / 'report.json').symlink_to(Path(outside) / 'secret.txt')\n"
                "elif mode == 'inner-dir-link':\n"
                "    (target / 'logs').symlink_to(outside, target_is_directory=True)\n"
                "elif mode == 'extra-file':\n"
                "    (target / 'extra.txt').write_text('extra')\n"
                "elif mode == 'final-link':\n"
                "    shutil.rmtree(target)\n"
                "    target.symlink_to(source, target_is_directory=True)\n"
                "elif mode == 'parent-link':\n"
                "    shutil.rmtree(target.parent)\n"
                "    target.parent.symlink_to(source.parent, target_is_directory=True)\n"
                "sys.exit(1)\n",
                encoding="utf-8",
            )
            wrapper.chmod(0o755)
            env["RUPOST_BIN"] = str(wrapper)
        result = subprocess.run(
            ["bash", str(root / ".github/rupost-action/run.sh")],
            env=env, capture_output=True, text=True, timeout=30,
        )
        outputs = [line.split("=", 1)[1] for line in output.read_text(encoding="utf-8").splitlines()
                   if line.startswith("incident-dir=")]
        incident_dir = outputs[-1] if outputs else ""
        if expect:
            expected = Path(value) if os.path.isabs(value) else work / value
            assert incident_dir and Path(incident_dir).resolve() == expected.resolve(), (
                name, result.returncode, incident_dir, result.stdout, result.stderr)
            assert (expected / "repro.http").is_file(), name
            assert result.returncode == 1, (name, result.returncode, result.stderr)
        else:
            assert not incident_dir, (name, result.returncode, incident_dir, result.stdout, result.stderr)
            assert "### Incident bundle" not in summary.read_text(encoding="utf-8"), name
        if expected_code is not None:
            assert result.returncode == expected_code, (name, result.returncode, result.stdout, result.stderr)
        print(f"[✓] incident regression: {name}")

    def existing_dir(work):
        (work / "incident").mkdir()
        (work / "incident" / "keep.txt").write_text("keep", encoding="utf-8")

    def existing_file(work):
        (work / "incident").write_text("keep", encoding="utf-8")

    run("nested", "artifacts/incident", expect=True)
    run("absolute", lambda w: str(w / "incident"), expect=True)
    run("existing-dir", "incident", setup=existing_dir)
    run("existing-dir-green", "incident", setup=existing_dir, success=True)
    run("existing-file", "incident", setup=existing_file)
    run("existing-bundle", "incident",
        setup=lambda w: shutil.copytree(base / "nested/work/artifacts/incident", w / "incident"))
    run("symlink", "incident", setup=lambda w: (w / "incident").symlink_to(outside, target_is_directory=True))
    run("dangling-symlink", "incident",
        setup=lambda w: (w / "incident").symlink_to(outside / "missing", target_is_directory=True))
    run("parent-symlink", "linked/incident",
        setup=lambda w: (w / "linked").symlink_to(outside, target_is_directory=True))
    run("absolute-parent-symlink", lambda w: str(w / "linked/incident"),
        setup=lambda w: (w / "linked").symlink_to(outside, target_is_directory=True))
    run("traversal", "../../outside/escaped")
    run("green", "incident", success=True, expected_code=0)
    run("not-created", "incident", fake="none")
    run("incomplete", "incident", fake="incomplete")
    run("inner-file-link", "incident", fake="inner-file-link")
    run("inner-dir-link", "incident", fake="inner-dir-link")
    run("extra-file", "incident", fake="extra-file")
    run("created-symlink", "incident", fake="final-link")
    run("created-parent-symlink", "artifacts/incident", fake="parent-link")

    assert (base / "existing-dir/work/incident/keep.txt").read_text(encoding="utf-8") == "keep"
    assert (outside / "secret.txt").read_text(encoding="utf-8") == "outside data"

PY

# 请求级 error（无断言）必须渲染在 Step Summary 中
cat > "$WORKDIR/net_error.http" << 'EOF'
### unreachable
GET http://127.0.0.1:1/never-open

@assert status == 200
EOF
: > "$GITHUB_OUTPUT"
: > "$GITHUB_STEP_SUMMARY"
set +e
INPUT_PATHS="$WORKDIR/net_error.http" \
INPUT_STRICT_VARS=true \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
err_code=$?
set -e
[ "$err_code" -eq 1 ]
grep -q "  - error:" "$GITHUB_STEP_SUMMARY"

# 确认 run.sh 含防 glob 保护且实际不会展开 *（兼容 macOS bash 3.2，不用 process substitution source）
grep -q "set -f" "$ROOT/.github/rupost-action/run.sh"
split_def=$(sed -n '/^split_input()/,/^}/p' "$ROOT/.github/rupost-action/run.sh")
glob_check=$(bash -c "$split_def"'
  cd "'"$WORKDIR"'"
  split_input "pattern=*"
')
[ "$glob_check" = "pattern=*" ]
multiline_input=$'a=hello world\n  b=2  \n\n'
multiline_check=$(TEST_RAW="$multiline_input" bash -c "$split_def"'
  split_input "$TEST_RAW"
')
expected_multiline=$'a=hello world\nb=2'
[ "$multiline_check" = "$expected_multiline" ]

echo "[✓] github action smoke passed"
