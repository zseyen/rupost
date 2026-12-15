## Summary

- 

Closes #

## Checklist

- [ ] 如涉及用户可见变更，已更新 `CHANGELOG.md` 的 `[Unreleased]` 段
- [ ] 如修改 CLI 参数、配置键或行为契约，已同步对应 `doc/guides/` 或 `README.md`
- [ ] 本地已通过 `cargo test --workspace` 与 `cargo clippy --workspace --all-targets --all-features -- -D warnings`；触及 TUI/Web/AI 时另跑 `make test-ui-ai`（发版用 `tests/release_preflight.sh`）
