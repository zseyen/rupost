#!/bin/bash
# ==============================================================================
# RuPost 进阶示例回归（非默认维护面，P1-7）
# 不替代 examples/run_all.sh；nightly / 发布门禁仍以金路径为准。
# 清单见 examples/ADVANCED.md
# ==============================================================================

set -e

trap 'echo -e "\n${YELLOW}[*] 正在释放后台仿真 Mock 服务进程...${NC}"; kill $LLM_MOCK_PID $SSE_MOCK_PID 2>/dev/null || true' EXIT

GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
CYAN='\033[0;36m'
NC='\033[0m'

EXAMPLE_PORT_BASE="${RUPOST_EXAMPLE_PORT_BASE:-8080}"
LLM_PORT=$((EXAMPLE_PORT_BASE))

echo -e "${BLUE}======================================================================${NC}"
echo -e "${BLUE}              RuPost 进阶示例 (examples/run_advanced.sh)              ${NC}"
echo -e "${BLUE}======================================================================${NC}"

echo -e "${CYAN}[*] 正在编译最新的发布版二进制 (rupost)...${NC}"
cargo build --release --bin rupost
RUPOST_BIN="./target/release/rupost"
if [ ! -f "$RUPOST_BIN" ]; then
    echo -e "${RED}[ERROR] 未能找到编译出的二进制文件！${NC}"
    exit 1
fi

PASSED=0
FAILED=0
TOTAL=0

wait_port_ready() {
    local port=$1 log=$2 pid=$3 retries=50
    while [ "$retries" -gt 0 ]; do
        if ! kill -0 "$pid" 2>/dev/null; then
            echo -e "${RED}[ERROR] Mock 启动即退出（端口 ${port}），日志：${NC}"
            cat "$log" 2>/dev/null || true
            exit 1
        fi
        if curl -s -m 2 -o /dev/null "http://127.0.0.1:${port}/"; then
            return 0
        fi
        sleep 0.2
        retries=$((retries - 1))
    done
    echo -e "${RED}[ERROR] Mock 端口 ${port} 未就绪，日志：${NC}"
    cat "$log" 2>/dev/null || true
    exit 1
}

run_case() {
    local case_name=$1
    local command_args=$2
    TOTAL=$((TOTAL + 1))
    echo -e "\n${CYAN}----------------------------------------------------------------------${NC}"
    echo -e "${YELLOW}[${TOTAL}] 进阶示例: ${case_name}${NC}"
    echo -e "${CYAN}执行命令: ${RUPOST_BIN} ${command_args}${NC}"
    if $RUPOST_BIN $command_args; then
        echo -e "${GREEN}[✓] PASS${NC}"
        PASSED=$((PASSED + 1))
    else
        echo -e "${RED}[✗] FAIL${NC}"
        FAILED=$((FAILED + 1))
    fi
}

echo -e "\n${BLUE}>>> 语法 / Markdown / 多请求${NC}"
run_case "Markdown断言 (assertions.md)" "test examples/assertions.md"
run_case "多请求链式 (multiple.http)" "test examples/multiple.http"
run_case "Markdown嵌套代码块 (nested-blocks.md)" "test examples/nested-blocks.md"

echo -e "\n${BLUE}>>> 业务流与 Cookie / CRUD / 鉴权${NC}"
run_case "Markdown完整测试文档 (api-testing.md)" "test examples/api-testing.md --env mock"
run_case "Cookie 会话 (cookie_demo.md)" "test examples/cookie_demo.md --env dev"
run_case "CRUD (crud-operations.http)" "test examples/crud-operations.http --env mock"
run_case "鉴权登录流 (auth-flow.http)" "test examples/auth-flow.http --env mock"

echo -e "\n${BLUE}>>> 复杂 DAG${NC}"
run_case "多叉 DAG (batch_complex/)" "test examples/batch_complex/ --env dev --mode parallel --concurrency 4"

echo -e "\n${BLUE}>>> LLM 双形态（本地 Mock）${NC}"
echo -e "${CYAN}[*] 启动 LLM Mock 端口 ${LLM_PORT}...${NC}"
$RUPOST_BIN mock examples/llm_and_sse/llm_demo.md --port "$LLM_PORT" > /tmp/llm_mock_advanced.log 2>&1 &
LLM_MOCK_PID=$!
wait_port_ready "$LLM_PORT" /tmp/llm_mock_advanced.log "$LLM_MOCK_PID"
run_case "LLM SSE (llm_demo.md)" "test examples/llm_and_sse/llm_demo.md --var base_url=http://127.0.0.1:${LLM_PORT}"
run_case "LLM HTTP (llm_demo.http)" "test examples/llm_and_sse/llm_demo.http --var base_url=http://127.0.0.1:${LLM_PORT}"
kill $LLM_MOCK_PID 2>/dev/null || true
wait $LLM_MOCK_PID 2>/dev/null || true
LLM_MOCK_PID=""

echo -e "\n${BLUE}======================================================================${NC}"
echo -e "总运行: ${TOTAL}  通过: ${GREEN}${PASSED}${NC}  失败: ${FAILED}"
if [ $FAILED -gt 0 ]; then
    echo -e "${RED}进阶示例存在失败${NC}"
    exit 1
fi
echo -e "${GREEN}进阶示例全部通过${NC}"
