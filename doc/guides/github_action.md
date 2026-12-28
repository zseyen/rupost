# GitHub Action

RuPost 提供仓库根目录 Composite Action，把现有 CLI 契约接到 PR / 部署后门禁，不另建第二套执行逻辑。

## 最小用法

```yaml
jobs:
  api:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: zseyen/rupost@main
        with:
          paths: api/
          env: staging
          strict-vars: "true"
          incident-out: incident
```

Action 会：

1. 按 runner 架构下载对应 Release 产物，并用随附 `.sha256` 校验；校验失败即拒绝安装。
2. 执行 `rupost t <paths> --report json --report-file …`。
3. 把通过率、失败断言和退出码含义写入 `$GITHUB_STEP_SUMMARY`。
4. 若设置了 `incident-out` 且本次运行新建了复现包，上传为 Workflow Artifact，并在摘要中给出 `rupost t <dir>/repro.http`。运行前该路径必须不存在；路径中的符号链接、`..`，以及复现包内的符号链接或清单之外的文件都会导致 Action 拒绝上传。

本仓库 CI 自证时传入 `binary: target/release/rupost`，跳过下载。

## 输入

| 输入 | 对应 CLI | 默认 |
| :--- | :--- | :--- |
| `paths` | `rupost t <PATHS>` | 必填；空格分隔，路径含空格时改为一行一个 |
| `version` | 安装的 Release 版本 | 最新正式版 |
| `binary` | 已有二进制路径 | 空（走下载） |
| `env` | `--env` | 空 |
| `vars` | `--var KEY=VALUE` | 空；值含空格或通配符时建议一行一个 |
| `strict-vars` | `--strict-vars` | `true` |
| `fail-fast` | `--fail-fast` | `false` |
| `contract-baseline` | `--contract-baseline` | 空 |
| `contract-strict` | `--contract-strict` | `false` |
| `incident-out` | `--incident-out` | 空 |
| `artifact-name` | Artifact 名称 | 空（默认 `rupost-incident-<run_id>-<job>-<run_attempt>`） |
| `retention-days` | 上传工件保留天数 | `14` |
| `upload-incident` | `bundle` 上传整个复现包；`report` 只上传 `report.json`；`false` 关闭上传。大小写不敏感；无法识别的值在发请求前 exit 2 | `bundle` |
| `working-directory` | 运行目录 | `.` |
| `extra-args` | 追加原始参数 | 空 |

公开仓库请保持默认 `retention-days: 14`。若响应含敏感业务数据，将 `upload-incident` 设为 `report` 或 `false`。布尔输入只接受 `true` / `false`（大小写不敏感）；`True` 视为开启，`yes` 等无法识别的值会在发请求前以 exit 2 失败。

## 退出码

| 码 | 含义 | Action |
| :--- | :--- | :--- |
| `0` | 全部通过 | 成功 |
| `1` | 断言或请求失败 | 失败 |
| `2` | 配置 / 解析 / 工件错误 | 失败，摘要标明不是断言失败 |
| `130` / `143` | `SIGINT` / `SIGTERM` 中断 | 失败 |

业务成败仍只看 `0 / 1 / 2`。`130` / `143` 是 POSIX 中断惯例。
