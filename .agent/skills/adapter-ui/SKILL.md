---
name: adapter-ui
description: "Adapter-layer UI constraints for optional CLI aesthetics, TUI, and Web workbench. Read when changing src/cli presentation, src/tui, or src/web — not for core runner/parser work."
---

# Adapter-layer UI（可选工作台）

`cli` / `tui` / `web` 是外层适配器（ADR-002），**不是**产品主楔子。新功能默认只进 CLI 核心链；改 UI 时只修正确性与既有约束，不扩面。

## 共通

- 无 Emoji；纯 ASCII / ANSI 工程美学。
- 适配器禁止承载领域规则；通过既有 lib 端口调用引擎。
- 保持与终端/浏览器主题的对比度可读，避免装饰性噪声。

## CLI 呈现

- 默认简洁成功输出；失败时自动展开必要细节（避免用户总加 `--verbose`）。
- 长任务可用非阻塞 spinner；颜色优先 HSL 协调，兼顾深/浅底。

## TUI（`src/tui/`）

- M-V-VM：Widget 只读投影 `AppState`；状态变更只经由事件 → Action。
- 自适应布局（比例 / `Constraint`）；极小尺寸降级，禁止硬编码宽高导致 panic。
- 键冲突：`Right/l` 先展开目录再切 Tab；`Left/h` 先折叠再切 Tab。
- I/O：启发式只读候选文件前 1024 字节；UTF-8 lossy；响应区截断（约 1000 行）并提示。
- 流式内容预折行缓存；Resize 时惰性失效。只读视图跳过 `is_dirty` 确认。
- 折叠目录时向心回弹光标，避免选中索引落在隐藏节点。
- 离屏验证：`ratatui::backend::TestBackend` 多分辨率冒烟 + 键序状态断言。

## Web（`src/web/`，可选）

- 定位：活文档浏览与源文件文本编辑协作面（ADR-014），非网页版 Postman。
- `/save` 等写路径必须过 AST 可执行门禁；只读模式禁止落盘写。
- 视觉与交互跟随仓库既有静态资源风格；不为「重设计」另起一套。
