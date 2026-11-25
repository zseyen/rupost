# Showcase：契约漂移与失败复现包演示（W2 自证）

> 本文档**故意包含一个会失败的断言**——演示 RuPost 的第二支柱：
> **失败是可移交的工件**。运行下方命令后，退出码为 1（由失败断言决定），
> 并在 `--incident-out` 目录产出三文件复现包（脱敏快照 + 失败摘要 + digest 验真）。
>
> ```bash
> rupost test examples/showcase/httpbingo_failure_demo.md \
>   --incident-out ./showcase-incident
> ```

## 契约漂移的样貌

真实团队里这是最常见的失败：实现悄悄改了行为（这里模拟"端点返回 200"这一
契约被违反），文档断言先红，复现包把现场带给你——而不是让你盯着一句
"测试挂了"猜。

```http
@name drift-demo
GET https://httpbingo.org/get
@assert status == 418
```

## 对照组（绿）

同文档内的正常断言仍然独立成立——失败不扩散。

```http
@name control-green
GET https://httpbingo.org/get
@assert status == 200
```
