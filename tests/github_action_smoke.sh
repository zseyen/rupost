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
