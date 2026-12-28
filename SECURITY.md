# Security Policy

> 现状准绳：本文是 [开发规范中的信任边界纪律](doc/dev/development_standards.md) 与
> [development_standards §13 信任边界纪律](doc/dev/development_standards.md) 的对外窗口，措辞与内部裁决一致。

## 支持版本 (Supported Versions)

| Version | Supported |
|---------|-----------|
| 0.6.x   | ✅ |
| < 0.6.0 | ❌ |

## 威胁模型（Threat Model — 显式边界）

RuPost 的安全设计对齐以下模型；**边界外的部署形态不在支持范围**：

- ✅ **本地单用户**：工具运行在开发者本机，处理其有权访问的代码库与网络。
- ✅ **浏览器网页攻击者**：Web 工作台（`rupost web`）默认仅绑定 `127.0.0.1`，
  防线 = Host 白名单（RFC 9110 Default-Deny，防 CSRF/DNS rebinding）+
  `PathSandbox`（防路径穿越）+ readonly 门禁 + 请求体上限。
- ✅ **恶意仓库克隆**：项目级插件默认隔离（`allow_project_plugins` 三通道显式开启 +
  manifest 目录信任校验 `is_trusted_dir` + TOFU 首次指纹确认）。
- ❌ **多用户 / 远程部署**（共享服务器对外服务、多人共用实例）**明确超出威胁模型**。
  如需此形态请开 issue 讨论，不要直接部署。
- ❌ **插件子进程的凭据读取**：hook 插件的 stdin 携带全量请求态（含凭据）是
  功能契约——**首次 spawn 会有告警提示**（见 `doc/architecture/features/plugin_and_extensibility.md` §3.3），
  请只启用你信任的插件。

## 数据面纪律

- 历史 `history.jsonl` 与快照落盘 `0600`；复现包强制脱敏（masking=secrets）+ digest 验真。
- CI / 共享环境请使用 `--no-history`（防凭据明文落盘）。
- 导出/生成默认脱敏或模板化凭据（`export --redact` / `generate` 模板化 `{{var}}`）。

## 已知限制

- Windows 产物为 **experimental**（代码库含 88 处 unix 平台门控；部分插件/权限特性不可用）。
- Linux aarch64 自 v0.6.1 起提供 `aarch64-unknown-linux-musl` 产物（例如 v0.6.3 的 `rupost-aarch64-unknown-linux-musl.tar.gz`）。

## 报告漏洞 (Reporting a Vulnerability)

请使用 **GitHub Security Advisory**（仓库 Security 标签页 → "Report a vulnerability"），
**不要**开公开 issue。我们会在 7 天内确认，修复随下一个补丁版本发布并记入 CHANGELOG。
