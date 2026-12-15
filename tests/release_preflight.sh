#!/bin/bash
set -e

# 发版前置自动检查（2026-12-07 复盘沉淀，standards §15 / future_backlog L 节）
# 用途：打 tag 前跑一遍，把「版本锚点漂移」类人工遗漏机械化。
# 手工项（无法本地自动化）在末尾打印清单，逐项人工确认。

GREEN='\033[0;32m'
RED='\033[0;31m'
NC='\033[0m'
BLUE='\033[0;34m'
YELLOW='\033[0;33m'

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

fail() { echo -e "${RED}[FAIL] $1${NC}"; exit 1; }
ok() { echo -e "${GREEN}[PASS] $1${NC}"; }
warn() { echo -e "${YELLOW}[MANUAL] $1${NC}"; }

echo -e "${BLUE}[*] RuPost 发版前置检查${NC}"

# 1. 版本锚点：Cargo.toml vs CHANGELOG（bump 时三处必须同批：Cargo/CHANGELOG/e2e 版本锚点）
CARGO_VER=$(grep -m1 '^version' Cargo.toml | sed 's/version = "\(.*\)"/\1/')
if grep -q "^\## \[${CARGO_VER}\]" CHANGELOG.md || grep -q "^## \[${CARGO_VER}\]" CHANGELOG.md; then
    ok "CHANGELOG 已有 [${CARGO_VER}] 发布段"
else
    echo -e "${YELLOW}[WARN] CHANGELOG 尚无 [${CARGO_VER}] 发布段（当前为 [Unreleased]？发版前必须把 Unreleased 落为 [${CARGO_VER}] 并注明日期）${NC}"
fi

# 2. 版本字面量残留扫描：仓内硬编码旧版本锚点（排除 CHANGELOG 与 Cargo.lock）
OLD_ANCHORS=$(grep -rn "RUPOST_EXPECT_VERSION\|RUPOST_EXPECT" tests/ tests_e2e/ examples/ 2>/dev/null | grep -v "CARGO_PKG_VERSION" | grep "$CARGO_VER" | wc -l | tr -d ' ')
if [ "$OLD_ANCHORS" -gt 0 ]; then
    echo -e "${YELLOW}[MANUAL] tests/examples 中存在 ${OLD_ANCHORS} 处硬编码 ${CARGO_VER} 版本锚点——bump 后需同步更新（grep RUPOST_EXPECT_VERSION 复核）${NC}"
else
    ok "仓内无硬编码版本锚点（bump 安全）"
fi

# 3. 工作副本干净（带未提交变更打 tag = 发布物与提交不一致）
if [ -n "$(jj st 2>/dev/null | grep -m1 'Working copy changes')" ]; then
    fail "工作副本有未提交变更——先 jj describe 封存再发版"
fi
ok "工作副本干净"

# 4. 三门禁
echo -e "${BLUE}[*] cargo fmt --check${NC}"
cargo fmt --check || fail "fmt 漂移"
ok "fmt 零漂移"

echo -e "${BLUE}[*] cargo clippy --all-features（-D warnings）${NC}"
# 与 CI Clippy job 同口径：可选 tui/web/ai 测试二进制仅在 feature 开启时编译
cargo clippy --workspace --all-targets --all-features -- -D warnings || fail "clippy 告警"
ok "clippy 零告警"

echo -e "${BLUE}[*] cargo test --workspace（PR 核心门禁）${NC}"
cargo test --workspace || fail "核心回归红"
ok "核心回归绿"

echo -e "${BLUE}[*] 可选 UI/AI 套件（--features full）${NC}"
# P1-10：tui_web_suite / ai_suite / web_session_reuse_test 不进默认 cargo test
cargo test --features full \
    --test tui_web_suite \
    --test ai_suite \
    --test web_session_reuse_test || fail "可选 UI/AI 套件红"
ok "可选 UI/AI 套件绿"

echo -e "${BLUE}[*] examples/run_all.sh（真实端到端，含唯一 TLS 探针）${NC}"
bash examples/run_all.sh || fail "examples 回归红"
ok "examples 19 套全绿"

# 5. 手工确认清单（无法本地自动化，逐项打勾后才允许 push tag）
echo ""
echo -e "${YELLOW}=== 手工确认清单（逐项打勾后才可打 tag / push）===${NC}"
warn "① release workflow 将产出 musl 全平台资产？核对 release.yml 矩阵（历史事故：musl 未上传，外部只能拿 debug artifact）"
warn "② musl 包到手后复验 N2/N13–N16 关键行为与 xfail 翻绿状态（debug↔release↔musl 日志级别差异已证实存在）"
warn "③ macOS/Windows 官方包执行过至少一次冒烟（历史至今仅 sha256/file 校验）"
warn "④ CHANGELOG 行为变更（exit 码/截断/JSON 形态）是否都已显著注记 patch 判据"
warn "⑤ install.sh 远程分支与离线分支同源对账（KI-16 事故先例：仅测离线分支即放行）"
warn "⑥ 发版后在 Release 包上重跑 tests_e2e/walkthrough 基线（W01–W08 必须全绿）"

echo -e "${GREEN}[*] 发版前置自动检查全部通过${NC}"
