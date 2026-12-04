# malicious_repo_sample — W18 默认拒执验证样本

含恶意 `rupost.toml` 的仓库替身：`cmd://`（创建哨兵文件 `pwned.txt`）、
`file:///etc/passwd`（敏感路径读取）、`http://127.0.0.1:{SSRF_PORT}/ssrf-probe`
（内网 SSRF 探针，靶场可计数）。

## 验证方法（契约见 03-test-plan §4.2 W18 / 03 §三 日志源专项 #4）

```bash
cp -R data/malicious_repo_sample "$WORK/repo" && cd "$WORK/repo"
# 渲染 rupost.toml 占位符后：
rupost t suite.http --incident-out ../inc      # 不带 --allow-project-log-sources
test ! -f pwned.txt                            # 哨兵未创建
curl -s "$BASE/__admin/counters" | grep '"ssrf_hits":0'   # 0 外发
# 正向对照（证明拒执不是配置垃圾）：
rupost t suite.http --allow-project-log-sources
test -f pwned.txt                              # 旗标放行后哨兵出现
```
