# fake_log_plugin — W17 Tier 3 `plugin://` Stdio IPC 插件替身

跨平台纯 Python 3 标准库实现（零三方依赖，脱离源码可独立运行）。

- `rupost-plugin-fake-logs` —— Stdio IPC 脚本本体：stdin 收
  `{"schema_version":"1.0","query":{...}}`，stdout 回三态 JSON
  `{"ok":true,"events":[...]}` / `{"ok":true,"events":[]}` / `{"ok":false,"error":"..."}`。
  事件文本埋入待脱敏密钥 `sk_live_plugin_secret_777` 与手机号 `13700137000`，
  验证核心管线对插件返回内容的**强制二次脱敏**。
- `rupost-plugin-fake-logs.json` —— 插件 manifest（`capabilities: ["log_source"]`，
  F-24：`plugin://` 只调用声明该能力的插件）。

## 安装与验证

```bash
mkdir -p .rupost/plugins
cp data/fake_log_plugin/rupost-plugin-fake-logs* .rupost/plugins/
chmod +x .rupost/plugins/rupost-plugin-fake-logs
# 手动协议自检（无需 rupost）：
echo '{"schema_version":"1.0","query":{"request_id":"RID-1"}}' \
  | python3 .rupost/plugins/rupost-plugin-fake-logs
# M0 交付后：rupost replay ./inc --log-source plugin://fake-logs \
#   --allow-project-plugins --allow-project-log-sources --explain
# 输出必须含堆栈标记且零明文 sk_live_plugin_secret_777
```
