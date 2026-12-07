# Contributing to RuPost

Thank you for contributing to RuPost!

## 1. License & Contribution Policy

This project is dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)).

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

- **Recommended (DCO)**: Please sign off your commits when possible (`git commit -s` / `Signed-off-by`) to certify you have the right to submit the code under this policy.

## 2. Before Submitting a PR

1. **Follow Clean Architecture & TDD**: Write or update tests for every behavior change (`cargo test --workspace` and `node --test tests/website/landing_test.mjs` for website changes).
2. **Formatting & Lints**:
   - `cargo fmt --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
3. **Plugins & Community Extensions**: If you are building an integration or domain-specific command, consider the decoupled Stdio IPC plugin path documented in [doc/community-plugins.md](doc/community-plugins.md).
