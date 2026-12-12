---
trigger: always_on
---

# Rust 智能体开发守则 (Rules)

1. **文档收敛纪律**：严禁在仓库内创建或维护 `checkpoint.md`、`doc/plans/` 等过程进度/台账文档；待办与排期统一走 GitHub Issues，用户可见变更仅同步 `CHANGELOG.md`（及受影响的 `README.md` / `doc/guides/`），不可逆架构裁决记入 `doc/adr/README.md`。
2. **架构与编码标准**：遵循 Clean Architecture 架构与 Rust 最佳实践，严格做到数据与渲染分离、领域模型充血，杜绝外层闭包解构内部字段。
3. **单一事实来源 (DRY SSOT)**：系统核心知识（HTTP 标准方法、RFC 3986 URL Scheme、POSIX 路径归一化、实时文档扩展名、UTF-8 字符截断）全库仅保留一个权威定义，严禁重复书写字面量。
4. **TDD 驱动重构 (Red-Green-Refactor)**：重构或增加功能前必须先写测试锁定行为契约；守护测试必须经受反转生产代码必然变红的验证，禁止假守护。
5. **跨平台路径与安全性**：写入可分享工件（如复现包 `manifest.json`）的路径必须经 `to_portable_relative_path(path, base_dir)` 剥离本机绝对路径前缀并归一化分隔符（注意 `normalize_posix_path` 仅转 `/` 不转相对路径）；严禁在沙箱之外使用未经校验的裸路径。
6. **JJ 原子化提交**：遵循原子化提交纪律，每次提交只包含当次变更，提交信息中的数字与行为变更必须通过实测验证。
7. **路径引入规范 (Clean Imports)**：禁止在函数体、结构体初始化或测试代码内直接书写冗长的全限定路径（如 `std::sync::Arc::new(...)`、`crate::web::store::LocalFsDocumentStore::new(...)`、`axum::http::header::COOKIE`）；必须统一在文件顶部或 `mod tests` 顶部通过 `use` 引入后使用短名称（仅保留消除同名符号冲突的极少数情况）。
8. **Code Review 与 KISS 组件化红线**：每次提交前对照 [development_standards.md §16](../../doc/dev/development_standards.md) 五维清单自检并跑通 `make gate-fast`；单文件非测试生产代码严禁突破 650 行棘轮（`architecture_fitness_test::production_file_lines_ratchet`，存量豁免只降不升），CLI dispatch 与 TUI handlers 分发函数保持薄路由（<= 100 行）。
9. **脱敏出口完整性与棘轮守卫**：改造脱敏/导出管线（如移除前置掩码以恢复 T2 溯源）时，必须同步闭环三类边界——敏感键嵌套 `Object`/`Array` 递归处理、JSON 非敏感键自由文本/厂商密钥/内嵌 URL 兜底、非结构化正文（纯文本/XML）策略脱敏；禁止新增 `Result<_, String>`（优先 `RupostError`）或 `HeaderValue::to_str().ok()`（一律 lossy 读回），函数参数 `> 5` 时收敛为语义上下文结构体而非堆砌 `#[allow(clippy::too_many_arguments)]`。
