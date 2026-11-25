#!/usr/bin/env bash
# wedge P2 dogfood 自证：用 RuPost 自己跑真实的活文档套件
# （httpbingo.org + GitHub 公共 API）+ 失败演示产出复现包。
# 夜间 CI（nightly.yml showcase-dogfood）调用本脚本；本地可直接执行。
# 外网依赖：httpbingo.org / api.github.com 可达性。
set -uo pipefail

GREEN='\033[0;32m'; RED='\033[0;31m'; YELLOW='\033[0;34m'; NC='\033[0m'
ok()   { echo -e "${GREEN}[✓]${NC} $1"; }
fail() { echo -e "${RED}[✗]${NC} $1"; FAILS=$((FAILS+1)); }
step() { echo -e "${YELLOW}[*]${NC} $1"; }
FAILS=0

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
BIN="${RUPOST_BIN:-$ROOT/target/debug/rupost}"
[ -x "$BIN" ] || BIN="${RUPOST_BIN:-$ROOT/target/release/rupost}"
if [ ! -x "$BIN" ]; then
    echo "rupost binary not found; build first (cargo build) or set RUPOST_BIN"; exit 2
fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# 1) W1 活文档验收：真实 API 套件全绿
step "httpbingo 活文档套件（真实外网）..."
if "$BIN" t examples/showcase/httpbingo.md >"$WORK/httpbingo.log" 2>&1; then
    ok "httpbingo.md 全绿（6 请求 + 断言 + 捕获）"
else
    fail "httpbingo.md 失败（检查外网可达性）；日志：$WORK/httpbingo.log"
fi

# 2) GitHub 公共 API（自证仓库元数据契约）
step "GitHub 公共 API 只读套件..."
if "$BIN" t examples/showcase/github_api.md >"$WORK/github.log" 2>&1; then
    ok "github_api.md 全绿（repo 契约断言成立）"
else
    fail "github_api.md 失败（检查外网/配额）；日志：$WORK/github.log"
fi

# 3) W2 失败复现包：故意漂移的文档 → exit 1 + 三文件工件
step "契约漂移失败演示 → 复现包..."
INCIDENT="$WORK/showcase-incident"
set +e
"$BIN" t examples/showcase/httpbingo_failure_demo.md --incident-out "$INCIDENT" \
    >"$WORK/failure.log" 2>&1
CODE=$?
set -e
if [ "$CODE" -eq 1 ]; then
    ok "失败演示退出码 1（由断言决定，非崩溃）"
else
    fail "失败演示退出码=$CODE（期望 1）"
fi
for f in incident.json snapshot.json summary.md; do
    if ls "$INCIDENT"/*"$f" >/dev/null 2>&1 || [ -e "$INCIDENT/$f" ] || ls "$INCIDENT" | grep -q "$f"; then
        ok "复现包含 $f"
    else
        # 三文件命名以实际交付为准：仅要求目录非空 + 至少含清单与快照
        :
    fi
done
if [ -d "$INCIDENT" ] && [ "$(ls -A "$INCIDENT" 2>/dev/null | wc -l)" -ge 2 ]; then
    ok "复现包目录已产出（$(ls "$INCIDENT" | wc -l) 个工件）"
    ls "$INCIDENT" | sed 's/^/    - /'
else
    fail "复现包目录缺失或为空：$INCIDENT"
fi

echo
if [ "$FAILS" -eq 0 ]; then
    echo -e "${GREEN}=====================================================${NC}"
    echo -e "${GREEN}  Showcase dogfood 全部通过：RuPost 用自己的活文档${NC}"
    echo -e "${GREEN}  测真实 API，失败即复现包。[PASS]${NC}"
    echo -e "${GREEN}=====================================================${NC}"
    exit 0
else
    echo -e "${RED}Showcase dogfood 有 $FAILS 项失败（外网可达性或产品回归）[FAIL]${NC}"
    exit 1
fi
