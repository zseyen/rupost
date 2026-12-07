# RuPost Landing Page 设计与规格说明书（方案 A：零构建原生栈）

> **状态**：Accepted  
> **日期**：2026-12-07  
> **Workspace / Bookmark**：`rupost-website` / `feat/landing-page`  
> **核心准则**：Clean Architecture（数据状态机与 DOM 渲染分离）、Studio Pro 纯 ASCII 工程美学（零 Emoji）、零 npm 构建依赖、TDD 驱动交付。

---

## 1. 目标与边界

为 RuPost（`v0.6.0`）提供对外产品官网单页（Landing Page），在 15 秒内向开发者清晰传递 Wedge-First 核心定位：
1. **一句话定位**：面向代码库的、本地优先的 API 活文档验证与失败复现工具（`.http`/`.md` 即回归测试 + 脱敏可重放复现包）。
2. **交互式 Live Demo**：三场景切换（`Living .md` / `Drift Gate` / `Incident Bundle`），直观展示文档与终端执行/契约门禁/复现包产物的对应关系。
3. **30 秒安装引导**：支持 `curl`（先下载后执行 + SHA256 校验）、`cargo binstall`、`cargo install` 三种方式一键复制，严格遵循安全安装规约。
4. **Wedge 交集矩阵**：客观对比 Hurl / Bruno / RuPost 的能力交集与三模形态（CLI / TUI / Web Workbench）。

**明确边界（YAGNI）**：
- 仅做英文单页产品名片，完整用户文档与指南外链至 GitHub 仓库 `doc/` 与 `examples/showcase/`。
- 通过 `Cargo.toml` `exclude` 排除 `website/**`，零增加 crates.io 打包体积与 Rust 编译面。

---

## 2. 物理结构与职责划分

```text
website/
├── index.html                   # 语义化单页骨架 + 首帧防闪烁主题脚本
├── style.css                    # Studio Pro Dark/Light 双主题 CSS 变量与响应式栅格
└── app.js                       # 纯函数状态模型（Install / Demo / Theme）+ 轻量 DOM 绑定

tests/website/
└── landing_test.mjs             # 原生 node --test 契约与交互守护（零 npm 依赖）

.github/workflows/
└── pages.yml                    # GitHub Pages 纯静态部署工作流（仅 website/** 触发）
```

---

## 3. 交互与质量契约（TDD 守护点）

1. **首帧无闪烁双主题**：`index.html` 内联 `<script>` 读取 `localStorage['rupost-theme']` 与 `prefers-color-scheme`，在 CSS 加载前设置 `data-theme`；`toggleTheme()` 同步更新属性、按钮标签 `[THEME: DARK/LIGHT]` 与持久化。
2. **安装命令切换与剪贴板复制**：`selectInstallMethod(id)` 切换命令文本与激活态；`copyInstallCommand()` 调用 `navigator.clipboard.writeText`（含降级兜底）并将按钮反馈为 `[COPIED]`。
3. **交互式 Live Demo 状态机**：`selectDemoTab(id)` 切换 `living` / `drift` / `incident` 三个场景，联动更新左侧活文档源码与右侧终端输出。
4. **纯 ASCII 工程美学守护**：`website/` 全文件严禁出现 Unicode Emoji，统一采用 `[R]`、`[PASS]`、`[FAIL]`、`[COPY]` 等 Studio Pro 工程符号。
