---
name: jj-workflow
description: "You MUST use this before any jj (Juju VCS) operation in the rupost repo - commit, squash, rebase, split, bookmark, or log inspection. Encodes the non-interactive shell traps, revset semantics, and atomic-commit patterns proven in this repo."
---

# jj Workflow（rupost 仓库 VCS 操作手册）

## Overview

本仓用 jj（git colocation）做原子提交。本文沉淀 2026-12-07 批修中实测踩到的环境坑与操作模式——每一条都对应一次真实失败返工。非交互 shell（Agent/CI）环境**必读**。

## 非交互环境铁律（违者操作整体回滚）

| 坑 | 规约 | 事故 |
| :--- | :--- | :--- |
| Pager 阻塞 | 所有 `jj` 检视/提交命令统一加 `--no-pager`（如 `jj --no-pager log ...`） | 2026-12-13 非交互 shell 下 `jj log` 触发默认 pager 卡在 `Press RETURN to continue` 永久挂起 |
| 描述编辑器 | 所有会写描述的命令**必须带 `-m`**：`jj describe -m "..."`、`jj squash --from X --into Y -m "..."`、`jj split -m "..."` | 2026-12-07 squash 未带 `-m`，默认编辑器 nano 在非交互 shell 下 exit 1，**整个操作回滚** |
| 分支命令 | 用 `jj bookmark set <名> -r <revset>` | jj ≥0.45 把 `branch` 改名 `bookmark`，旧子命令直接报 unrecognized |
| squash/split 范围 | `jj squash -r` 只接受**单个** revision；多提交合并用 `--from <revset> --into <rev> -m`；拆分用 `jj split -m "..." <文件集>`（文件集形态非交互安全） | `jj squash -r 'a::b'` 多版本直接报错 |

## Revset 语义（高频误用点）

- `jj log` 默认按**提交时间**排序——本仓历史里时间序 ≠ 拓扑序（rebase/amend 会保留原时间）。**判断拓扑一律用范围图**：`jj log -r 'main::@'`（自带图）。
- `X::Y` = 「X 的后代 ∩ Y 的祖先」**不是**「从 X 到 Y 的全链」；链上中间提交不在其中时结果只有两端（2026-12-07 曾因此把 4 个提交误判为 2 个，squash 后需返工补刀）。
- 检查父链用 `jj log -r <change_id> --no-graph -T 'parents'` 或直接看 `main::@` 图，不要用裸 log 顺序脑补。

## 原子提交模式（AGENTS.md 流程的操作化）

```bash
# 1. 收尾一笔：描述当前工作副本 → 开新空副本继续下批
jj describe -m "fix(<域>): <一句话>（N<编号>/<批次>）" && jj new

# 2. 多批变更混在一个工作副本时：按文件集拆分（非交互）
jj split -m "第一笔的描述" <文件1> <文件2>   # 选中文件留在第一笔，其余进子提交（成为新 @）

# 3. 把 @ 并入父提交（amend 语义）
jj squash

# 4. rebase 单提交链到主干（子提交自动跟随）
jj rebase -r <change_id> -d main

# 5. 快进本地 main（不 push！）
jj bookmark set main -r <change_id>
```

- 拆分时**共享文件**（CHANGELOG/台账）只能整文件进一侧——多批修复共享同一 CHANGELOG 时，要么按批次顺序逐批描述后再 `jj new`，要么最后统一拆分并接受共享文件归属其中一笔。
- change_id（如 `syuonqtx`）跨 rebase 稳定，rebase/squash 后仍可用；commit_id 会变。

## 禁止事项

- **未经用户明确确认禁止 `jj git push`**（含隐式推送形态）。
- 禁止 rebase/abandon 他人工作区（`jj workspace list` 先看有哪些并行工作区，如 `rupost-m1`）。
- 禁止不带 revset 的裸 `jj log` 当拓扑依据（见上）。

## 开工前检查（10 秒）

```bash
jj --no-pager st                      # 工作副本有哪些变更
jj --no-pager log -r 'main::@'        # 本地领先 main 的真实拓扑
jj --no-pager workspace list          # 并行工作区
```
