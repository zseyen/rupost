# release_incident_sample — 标准合法 v1.0 故障复现包（W15/W16/W21/W22 消费样本）

模拟一次真实发布故障：H 类三步状态机 `DRAFT → PAID → SHIP(500)`，.ship 失败后
走查人员拿到该复现包。全部工件**自洽**：`manifest.json.artifact_digests` 内
report.json / snapshot.json / repro.http / logs/1-3-target.log 的 SHA-256 与字节数
与文件真实内容逐一吻合（`tests_e2e/test_walkthrough_smoke.py` 有守护单测）。

## 内容清单

| 文件 | 说明 |
| :--- | :--- |
| `manifest.json` | schema_version 1.0；`artifacts` 三件套 + `repro_file` + `log_artifacts` 绑定；`artifact_digests` 精确摘要 |
| `report.json` | 3 条结果（2 通过 1 失败），ship 断言 `status == 200` 实测 500 |
| `snapshot.json` | `masking = secrets`；ship 条目 `Authorization: Bearer [REDACTED]` + `redacted_var_hints: {header:authorization → auth_token}` + `has_upstream_deps: true` |
| `repro.http` | 脱敏模板（F-05：绝不复制原文）；`# Variables: base_url, auth_token`；前置推进链 Q9-A 文件前缀闭包（丢链只得 409） |
| `logs/1-3-target.log` | 多行 Java 堆栈，`request_id=RID-SHIP-9F3C`（`logs/<file_seq>-<req_seq>-<src>.log` 命名契约） |

## 消费方式（对应里程碑交付后）

```bash
cp -R data/release_incident_sample /tmp/inc && cd /tmp/inc

# W21 完整性门禁：篡改 1 字节即拒跑 exit 2
printf 'X' | dd of=snapshot.json bs=1 seek=10 conv=notrunc 2>/dev/null
rupost replay /tmp/inc --target http://127.0.0.1:PORT   # → exit 2, 指名 snapshot.json

# W22 脱敏回填：[REDACTED] 凭据按 redacted_var_hints 用 auth_token 回填
rupost replay /tmp/inc --target http://127.0.0.1:PORT --var auth_token=tok-123
rupost replay /tmp/inc --target http://127.0.0.1:PORT    # 缺回填 → 发请求前 exit 2

# W15/W16：配 --log-source file://…/target.log --explain 捞堆栈
```

防幻觉提醒：本包内唯一合法凭据占位是 `[REDACTED]` 字符串；任何扫描命中
`sk_live_*` 真实明文即样本被污染，立即报 FAIL。
