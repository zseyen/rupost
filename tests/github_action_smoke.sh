#!/usr/bin/env bash
# GitHub Action 脚本冒烟：本地 binary 安装、JSON 摘要、失败复现包输出。
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN="${RUPOST_BIN:-$ROOT/target/release/rupost}"
if [ ! -x "$BIN" ]; then
  echo "missing rupost binary: $BIN" >&2
  exit 1
fi

WORKDIR=$(mktemp -d)
trap 'kill "$MOCK_PID" 2>/dev/null || true; rm -rf "$WORKDIR"' EXIT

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

# 校验 Release 下载安装路径（当前最新正式版即可，不依赖本 PR 尚未发版的 Action）
: > "$GITHUB_OUTPUT"
INPUT_VERSION="" INPUT_BINARY="" bash "$ROOT/.github/rupost-action/install.sh"
downloaded=$(sed -n 's/^binary=//p' "$GITHUB_OUTPUT" | tail -1)
"$downloaded" --version | grep -q "rupost "

: > "$GITHUB_OUTPUT"
INPUT_PATHS="$WORKDIR/pass.http" \
INPUT_STRICT_VARS=true \
INPUT_WORKING_DIRECTORY="$WORKDIR" \
RUPOST_BIN="$BIN" \
  bash "$ROOT/.github/rupost-action/run.sh"
grep -q "exit-code=0" "$GITHUB_OUTPUT"
grep -q "Result: \*\*passed\*\*" "$GITHUB_STEP_SUMMARY"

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

echo "[✓] github action smoke passed"
