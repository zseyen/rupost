# v0.5.0 发布收尾清单（Release Followup, 2026-11-30）

> **状态**：`Archived`（2026-12-08 第四批文档治理：版本已演进至 `v0.6.1`，本清单核心结论已萃取至 [`executed_plans_digest.md` §11](../architecture/executed_plans_digest.md)，发布验证与中期巡检项已转入 [`2026-12-08-unexecuted-work-master-inventory.md`](./2026-12-08-unexecuted-work-master-inventory.md) CAT-3/CAT-4；本文件可按需删除，原文留 git 历史）
> **定位**：发布执行后的剩余工作唯一清单——每项附精确命令与阻塞原因，完成后勾销并移入 [progress_summary](progress_summary.md)。
> **发布态**：main `00c85ee1` 已推送；tag `v0.5.0` 已推送并触发 [Release 产物流水线](https://github.com/zseyen/rupost/actions/runs/46284555242)（success，五平台产物已上 [Release 页](https://github.com/zseyen/rupost/releases/tag/v0.5.0)）；CI main 最新跑全绿（含 Windows 修复 `623a57a2`）。
> **本轮实测暴露的 P3 台账三处失实**（均已修复或入清单）：①"每产物 .sha256"实际从未生成（taiki-e action 无 checksum 参数）；②install.sh"产物名双形态探测"漏掉 taiki-e 真实命名（`rupost-<target>.tar.gz` 无版本中缀）；③install.sh/README/config.yml 仓库引用硬编码 `zsyzzx/rupost`（实际 `zseyen/rupost`）——均已修正（`install.sh` 三冒烟通过）。

---

## 1. 立即待办（阻塞安装路径；需仓库写权限——本机 gh token 仅读，写操作 403/404）

### 1.1 补齐 v0.5.0 五份 .sha256 sidecar（最高优先：缺它 install.sh 一律 REFUSED，安装路径断裂）

在**有写权限的环境**执行（任选其一）：

```bash
# 路径 A：手工直传（本地已生成好 /tmp/rupost_dist/*.sha256，六条命令）
cd /tmp/rupost_dist   # 含五产物 + 对应 .sha256（shasum -a 256 生成）
gh release upload v0.5.0 --repo zseyen/rupost --clobber ./*.sha256

# 路径 B：删除重推 tag，让新增的 upload-checksums job 全自动生成（重建全部产物，~10min）
gh release delete v0.5.0 --repo zseyen/rupost --yes --cleanup-tag
git tag v0.5.0 00c85ee1 && git push origin v0.5.0   # release.yml + 新 checksums job 自动跑
```

### 1.2 在线端到端正向冒烟（依赖 1.1；本机透明代理截胡大文件 GET，需换网络/环境）

```bash
curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh \
  && RUPOST_INSTALL_DIR=/tmp/ru_e2e sh /tmp/rupost-install.sh -v 0.5.0
# 期望：checksum verified → installed → rupost 0.5.0，exit 0
```

已完成的验证（无需重跑）：正向安装链、篡改 REFUSED exit 1、sidecar 缺失 REFUSED exit 1（本地模式走同一代码路径）。

### 1.3 nightly.yml 首跑（`workflow_dispatch` 需 admin；否则今晚 UTC 21:00 cron 自动触发）

```bash
gh workflow run nightly.yml --repo zseyen/rupost   # 首跑留档：workspace 测试 + run_all TLS 探针 + showcase-dogfood
```

---

## 2. 本清单落盘后随手同步（文档批，随本提交完成 ✅）

- [x] progress_summary：发布执行批次行（含 P3 三处失实勘误）
- [x] checkpoint.md §1 态势与下一步入口刷新
- [x] gate-closure PRD 状态 → Done（strict/id/断言明细已随 v0.5.0 发布）

---

## 3. 中期登记（信号驱动/季度巡检承载，核心不排期）

| # | 项 | 触发条件 | 登记 |
| :--- | :--- | :--- | :--- |
| 1 | 四 helper SSOT 收口（lossy 收集函数） | 独立批次立项 | [future_backlog](future_backlog.md) 已登记 |
| 2 | JSON 报告 `contract_drift` 字段（走查 F2b） | 有 CI 消费者提需求 | gate-closure PRD P2 延后项 |
| 3 | 棘轮白名单逐点重审（`.to_str().ok()` 4 处等） | 季度登记簿巡检 | 巡检议程补一行 |
| 4 | C2 两项安全裁决（`--readonly` 禁插件 / 插件输出脱敏出口） | 季度登记簿巡检必答 | wedge 方案 §3 |
| 5 | **反悔条款时钟已启动**（发布日 2026-11-30）：3 个月内 showcase 无外部 issue/贡献者 → 复核 wedge 叙事 | ~2027-02-28 季度巡检 | wedge 方案 §5 |
| 6 | aarch64-linux target / Homebrew tap | 真实用户请求 ≥2 次 | P3 显式 deferred |
| 7 | install.sh 大文件 GET 在透明代理环境 52（HEAD 200 / gh 正常） | 多环境复现再议 retry/分块 | 环境哨兵同源，暂登记 |
