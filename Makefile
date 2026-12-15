# RuPost 本地开发门禁
#
# 用法：`make help` 查看目标清单。开发规范见 doc/dev/development_standards.md；
# 待办与排期统一走 GitHub Issues，本文件仅服务本地 DX，Windows CI 路径不依赖它。

.PHONY: help gate gate-nextest gate-fast gate-all examples features build coverage test-web test-ui-ai

help: ## 目标清单（注释即文档）
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  \033[36mmake %-12s\033[0m %s\n", $$1, $$2}'

gate: ## 完整门禁：fmt --check → clippy -D warnings → cargo test 核心（fail-fast）
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings
	cargo test --workspace

gate-nextest: ## 并行核心门禁（比 cargo test 快 3-5 倍，需安装 cargo-nextest）
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings
	cargo nextest run --profile default

gate-fast: ## 编辑中间态快速自检：仅 fmt + clippy
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings

gate-all: ## gate + UI/AI 可选套件 + 两个 L3 脚本（发版前必跑）
	$(MAKE) gate
	$(MAKE) test-ui-ai
	./tests/verify_features.sh
	./examples/run_all.sh

test-ui-ai: ## 可选 TUI/Web/AI 集成套件（需 --features full；见 CONTRIBUTING §2.1）
	cargo test --features full \
		--test tui_web_suite \
		--test ai_suite \
		--test web_session_reuse_test

examples: ## 单独跑 examples 全量冒烟（tests/verify_features.sh 的外网部分）
	./examples/run_all.sh

features: ## 单独跑功能特性校验脚本
	./tests/verify_features.sh


build: ## cargo build（自动规避 CommandLineTools SDK 的 .tbd 损坏，见注释）
	@# SDKROOT 坑升格为代码：CommandLineTools 自带的 SDK 缺 .tbd 会导致链接失败
	@# （progress_summary 2026-10 记录的环境问题）。检测到默认 SDK 位于
	@# CommandLineTools 时，自动改用完整 Xcode 的 MacOSX SDK；其余环境原样。
	@if [ "$$(uname)" = "Darwin" ]; then \
		defsdk=$$(xcrun --show-sdk-path 2>/dev/null); \
		case "$$defsdk" in \
			*CommandLineTools*) \
				xcodesdk=$$(xcode-select -p 2>/dev/null)/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk; \
				if [ -d "$$xcodesdk" ]; then \
					echo "==> 默认 SDK 位于 CommandLineTools（.tbd 损坏），改用: $$xcodesdk"; \
					SDKROOT="$$xcodesdk" cargo build; \
				else \
					echo "==> 检测到 CommandLineTools SDK 且未安装完整 Xcode，按原样构建"; \
					cargo build; \
				fi ;; \
			*) cargo build ;; \
		esac; \
	else \
		cargo build; \
	fi

coverage: ## 覆盖率汇总（cargo-llvm-cov，本地可选；维持不进 CI 门禁的裁决）
	@if command -v cargo-llvm-cov >/dev/null 2>&1; then \
		cargo llvm-cov --workspace --summary-only; \
	else \
		echo "cargo-llvm-cov 未安装。一键安装:"; \
		echo "  cargo install cargo-llvm-cov"; \
		echo "详见 doc/guides/testing_guide.md §4 覆盖率"; \
		exit 1; \
	fi

test-web: ## 跑 Web 前端无依赖原生单元测试（node --test）
	@if command -v node >/dev/null 2>&1; then \
		node --test tests/web/app_test.mjs; \
	else \
		echo "node 未安装，跳过 Web 前端测试"; \
	fi


