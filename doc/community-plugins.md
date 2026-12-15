# 社区插件索引

> **现状（诚实）**：本表目前**仅收录官方样板**（`examples/plugins/`），尚无第三方社区插件。  
> SPI 广度已冻结：不新增协议字段 / 管线阶段（见 [ADR-004](adr/README.md#adr-004-stdio-ipc-插件-spi-与-rupost-ast-桥否决-wasm-与运行时脚本)）。  
> 作者指南：[插件与扩展](architecture/features/plugin_and_extensibility.md) §3（两种插件形态矩阵、命令插件五步、AST 桥）；AST 桥版本协调守则见 `architecture/executed_plans_digest.md` §2.3。

若你维护兼容现有 Stdio IPC v1.0 的插件并希望被索引，可开 PR 在下表加一行（不构成对 SPI 扩面的请求）。

| 插件 | 形态 | 一句话 | 链接 | 维护者 |
| :-- | :-- | :-- | :-- | :-- |
| cmd-hello（官方样板） | command | argv 直通与内核上下文注入最小示例 | `examples/plugins/` | rupost |
| echo-sign（官方样板） | hook | `@sign` 请求签名管线示例（Stdio IPC） | `examples/plugins/` | rupost |
