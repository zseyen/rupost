# RuPost

English | [简体中文](README.zh-CN.md)

[![CI](https://github.com/zseyen/rupost/actions/workflows/ci.yml/badge.svg)](https://github.com/zseyen/rupost/actions/workflows/ci.yml)
[![nightly dogfood](https://github.com/zseyen/rupost/actions/workflows/nightly.yml/badge.svg)](https://github.com/zseyen/rupost/actions/workflows/nightly.yml)
[![GitHub Release](https://img.shields.io/github/v/release/zseyen/rupost.svg)](https://github.com/zseyen/rupost/releases)
[![MIT License](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

> **A local-first, repository-oriented tool for living API documentation checks and failure reproduction.** The deliverables are the **docs** and the **failure artifacts**, not another HTTP client.

RuPost treats documentation as tests and tests as documentation: `.http` / `.md` living docs are both human-readable API notes and executable regression. A failure is more than a red line of output; it is a redacted, replayable, attributable **incident bundle**. Single binary, local-first, and the core execution path has zero AI dependency (AI is optional authoring assistance, constrained by redaction and a deterministic baseline).

![RuPost CLI demo](https://raw.githubusercontent.com/zseyen/rupost/main/doc/assets/rupost-demo.gif)

**Two core capabilities** (see the live dogfood suite in [examples/showcase/](examples/showcase/) — RuPost tests real APIs with its own living docs, emits an incident bundle on failure, and nightly CI keeps running it):

1. **Living-doc acceptance**: `.md` docs are reviewed in a PR for both prose and assertions. `--contract-baseline` is a contract-drift gate that catches "implementation changed, docs did not".
2. **Transferable failures**: `--incident-out` writes a reproduction bundle in one step (manifest + redacted snapshot + failure report + executable redacted `repro.http` + `logs/`, with digest verification). `rupost replay` diffs against a baseline, and `rupost t <dir>/repro.http` re-runs the exported repro file.

> New here? Start with the **[5-minute quickstart](doc/guides/quickstart.md)** · **[post-deploy gate cold start](doc/guides/post_deploy_gate.md)**. Those guides are currently written in Chinese; this README covers the same install and workflow surface in English.

### 30-second cold start (`init smoke` + `!contains` gate)

```bash
# 1. Generate a minimal smoke-gate template (smoke_template.http + rupost.toml; existing files are never overwritten)
rupost init smoke

# 2. Run the post-deploy gate with == / !contains / !exists (--strict-vars refuses unresolved variables)
rupost t smoke_template.http --var base_url=https://api.example.com --strict-vars --no-history
```

The generated skeleton already includes four orthogonal baseline assertions: `status == 200` (contract), `body.status == "ok"`, `body.error !contains "fatal"` (a missing field is treated as `absent -> pass`), and `headers.x-debug-token !exists` (debug-header ban). For the **three-probe paired matrix + two consecutive failures hysteresis + CI workflow template**, see [examples/post_deploy_gate/](examples/post_deploy_gate/) and the [post-deploy gate guide](doc/guides/post_deploy_gate.md).

Main path: `rupost init smoke` → `rupost t …` → `--incident-out` on failure → `rupost replay` / `rupost t <dir>/repro.http`. TUI / Web / AI / Plugin are **optional workbenches or extensions**; see "Optional workbenches" below.

---

## 2. Five-minute quick start

### 1. Install

Official Releases, `install.sh`, and the Docker image all ship the `full` binary (TUI / Web / AI included). RuPost is **not yet published on crates.io**; install from GitHub Releases, the install script, Docker, or source.

**Option A: Linux / macOS binary install (recommended)** — `install.sh` downloads the matching [Releases](https://github.com/zseyen/rupost/releases) artifact and verifies it against the accompanying `.sha256` file; a mismatch refuses the install. The script covers `Linux/x86_64`, `Linux/aarch64`, `Darwin/arm64`, and `Darwin/x86_64`:

```bash
# Download first, then run: a failed curl makes the whole command exit non-zero (`sh <(curl …)` can swallow a download failure)
curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh && sh /tmp/rupost-install.sh
# Pin a version: sh /tmp/rupost-install.sh -v 0.6.4
# Offline / self-check: after downloading artifacts, RUPOST_INSTALL_LOCAL=/path/to/dist sh install.sh -v <ver>
```

**Option B: Windows binary install** — `install.sh` does not cover Windows. Download `rupost-x86_64-pc-windows-msvc.zip` and the matching `.sha256` from Releases, verify, then extract. Windows artifacts are currently experimental; known limits are listed in [SECURITY.md](SECURITY.md).

```powershell
# Replace 0.6.4 with the target version
$ver = "0.6.4"
$base = "https://github.com/zseyen/rupost/releases/download/v$ver"
Invoke-WebRequest "$base/rupost-x86_64-pc-windows-msvc.zip" -OutFile rupost.zip
Invoke-WebRequest "$base/rupost-x86_64-pc-windows-msvc.zip.sha256" -OutFile rupost.zip.sha256
$expected = ((Get-Content rupost.zip.sha256) -split "\s+")[0].ToLower()
$actual = (Get-FileHash rupost.zip -Algorithm SHA256).Hash.ToLower()
if ($expected -ne $actual) { throw "checksum mismatch" }
Expand-Archive rupost.zip -DestinationPath . -Force
.\rupost.exe --version
```

**Option C: Docker image** — the public image is `ghcr.io/zseyen/rupost`, tagged with the version (for example `0.6.4`) and `latest`. The image is based on Alpine, the entrypoint is `rupost`, and the working directory is `/workspace`. On Mac / Windows, run this Linux image through Docker Desktop.

```bash
docker pull ghcr.io/zseyen/rupost:0.6.4

# Check the version, or send a request without mounting local files
docker run --rm ghcr.io/zseyen/rupost:0.6.4 --version
docker run --rm ghcr.io/zseyen/rupost:0.6.4 GET https://httpbin.org/get

# Run local .http / .md files: mount the current directory at /workspace
docker run --rm -v "$PWD:/workspace" -w /workspace \
  ghcr.io/zseyen/rupost:0.6.4 t demo.http --no-history
```

To reach a service on the host: Docker Desktop generally supports `host.docker.internal`; on Linux, use `--network host` and request `http://127.0.0.1:<port>`, or add `--add-host=host.docker.internal:host-gateway`. Without a mount, the container cannot see test files on the host.

**Option D: Build from source** — install a Rust toolchain (`rustc` / `cargo`) and run from the repository root (Rust 1.89 or later):

```bash
# A default source build enables only cli-core (no TUI / Web / AI).
# To match official artifacts:
cargo install --path . --features full

# Or compile only the full release binary (target/release/rupost)
cargo build --release --features full
```

### 2. Send a request without creating a file

```bash
# curl / HTTPie-style ad-hoc requests
rupost GET https://httpbin.org/get
rupost POST https://httpbin.org/post name=alice role=admin

# In inline mode, global options such as --debug must come immediately after rupost
rupost --debug GET https://httpbin.org/get
```

### 3. Create or import your first test file

```bash
# Option A: generate init templates (config writes rupost.toml; smoke writes a .http + rupost.toml gate kit; neither overwrites existing files)
rupost init
rupost init smoke

# Option B: convert an existing curl command into an executable .http file
rupost import curl 'curl -X POST https://api.example.com/login -d "{\"user\":\"alice\"}"' -o login.http
```

**Existing `.http` files need no migration**: the core syntax (`###` request separators, request line / headers / body, `{{var}}` variables, `# @name`) is shared with VS Code REST Client / JetBrains HTTP Client — existing files can be run with `rupost t`. RuPost-specific features (`@assert` / `@capture` / `@websocket` and similar) live on their own lines, so both tools can still open the same file. REST Client response references (`{{response...}}`) are out of scope; the equivalent is `@capture` + `--var-state`.

You can also write a `.http` or `.md` file by hand (`demo.http`):

```http
### Fetch user info
# @name = GetUser
# @timeout = 3s
GET {{base_url}}/users/1
Authorization: Bearer {{token}}
X-Request-Id: {{$uuid}}

@assert status == 200
@assert body.name == "Alice"
@capture user_id from body.id
```

Markdown (`.md`) files are also executable when requests are placed in fenced `http` blocks:

````markdown
# User API docs

```http
GET {{base_url}}/users/1
@assert status == 200
```
````

### 4. Run tests and inspect results

```bash
# Run a single file (t is an alias for test)
rupost t demo.http

# Select an environment and persist captured @capture variables for later requests
rupost t demo.http -e dev --var-state

# Recursively scan and run a directory in parallel
rupost t examples/batch/ --mode parallel --concurrency 4
```

### 5. Write an incident bundle on failure and replay it

```bash
# Write a redacted incident bundle only on failure (manifest + snapshot + report + repro.http + logs/)
rupost t suite/ --incident-out ./incident-01

# Diff the snapshot baseline; re-run the exported repro.http to verify a fix
rupost replay incident-01/snapshot.json --target http://staging.example.com
rupost t incident-01/repro.http --strict-vars
```

---

## 3. Why RuPost (positioning)

The difference is a **regression engine**, not "yet another HTTP client": docs are tests, and a failure is an artifact. Positioning against common tools (labels based on each project's public docs as of 2026-12; corrections via Issues are welcome; the full 20-domain × 11-tool matrix is in [doc/competition/](doc/competition/)):

| Capability | curl / HTTPie | REST Client / JetBrains | Hurl | Bruno | TUI clients (Posting, etc.) | RuPost |
| :--- | :-: | :-: | :-: | :-: | :-: | :-: |
| `.http` format | ❌ | ✅ native | ❌ (`.hurl`) | ❌ (`.bru`) | ⚠️ partial import | ✅ native |
| Markdown as tests | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ **unique** |
| Declarative assertions (no JS) | ❌ | ⚠️ requires JS | ✅ richest predicates | ⚠️ requires JS | ❌ | ✅ `@assert` |
| Cross-file dependency DAG | ❌ | ❌ | ❌ linear | ❌ sequential | ❌ | ✅ **unique** |
| SSE / WebSocket / LLM stream assertions | ⚠️ raw stream | ❌ | ❌ | ⚠️ connect only | ❌ | ✅ script-level |
| Mock colocated with cases (`@mock-when`) | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ **unique** |
| Failure incident bundle (redacted replay + attribution) | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ **unique** |
| CI gate (tri-state exit codes + JUnit/JSON reports) | ⚠️ exit code only | ✅ | ✅ | ✅ | ❌ TUI-only | ✅ |
| Scripting escape hatch (JS / Python) | — | ✅ | ❌ | ✅ | ✅ (Posting plugins) | ❌ |

**Three acknowledged gaps**: (1) scripting escape hatch — complex cases have no programming extension yet; long-tail needs that the declarative DSL cannot cover are welcome as Issues; (2) protocol breadth — GraphQL / gRPC / HTTP/3 are explicitly out of scope (the goal is a verification engine, not a general client); (3) TUI polish — Posting is widely regarded as the leader; RuPost competes on **regressability** (TUI-only tools have no CI mode) and the snapshot restore / replay loop.

---

## 4. Core capabilities (the two wedges)

### 1. W1 · Living-doc acceptance

`.md` / `.http` living docs are both human-readable API notes and executable regression, reviewed together in a PR. `--contract-baseline` makes "implementation changed, docs did not" visible:

```bash
# First run records an assertion baseline (assertion text and pass/fail only; not response field structure). Commit it and review it in PRs.
rupost t api.http --contract-baseline baseline.json

# CI gate: --contract-strict fails on missing or newly failing assertions (exit 1); on red, the baseline is kept and does not absorb drift
rupost t api.http --contract-baseline baseline.json --contract-strict

# A non-strict rerun reports the four drift states on stderr (missing / newly failing / fixed / added) and writes the baseline back
rupost t api.http --contract-baseline baseline.json
```

See the live dogfood suite in [examples/showcase/](examples/showcase/): RuPost tests real public APIs with its own living docs, and `run_showcase.sh` reproduces the run — including a **deliberately drifted failure demo** (failure emits an incident bundle). Nightly CI keeps this self-check running.

### 2. W2 · Transferable failures

A failure is more than a red line of output; it is a redacted, replayable, attributable **incident bundle**:

```bash
# Write a bundle only on failure: manifest.json + report.json + snapshot.json + redacted executable repro.http + logs/ (digest verification; never overwrites an existing directory)
rupost t suite/ --incident-out ./incident-01 --explain

# Snapshot baseline diff: compare the snapshot baseline with responses from a target environment
rupost replay incident-01/snapshot.json --target http://staging.example.com

# Verify a fix: run the redacted executable cases inside the bundle (Cookie Jar and XSRF-TOKEN → X-CSRF-Token handling included)
rupost t incident-01/repro.http --strict-vars
```

Together with `--report json` machine-readable reports and stable tri-state exit codes (`0` all green / `1` assertion failure / `2` tooling or artifact error), a failure can move between people, local runs, and CI without loss. If the process is interrupted by `SIGINT` / `SIGTERM`, termination follows native OS signal semantics (shell convention `130` / `143`), and atomic writes ensure a half-written incident bundle or snapshot is never left behind. Optional `rupost ai triage` improves attribution only when an API key is configured; without a key it falls back to deterministic grouping.

GitHub Actions can call this repository's Composite Action (verifies the Release SHA-256, writes a Step Summary, and uploads `--incident-out` on failure):

```yaml
- uses: zseyen/rupost@main
  with:
    paths: api/
    strict-vars: "true"
    incident-out: incident
```

---

## 5. Supporting capabilities

The following capabilities are in maintenance (correctness fixes only, no new surface). Full semantics are in the [user guide](doc/guides/user_guide.md) and the topic guides:

- **Document tests and execution control**: `--only` / `path#fragment` to select a single request; `--with-deps` to run `@depends-on` prerequisites in topological order; `--var-state` to carry variables across runs; `--cookie-file` for cookie persistence; `--strict-vars` / `--strict-plugins` / `--no-history` for strict checks and no-trace runs; built-in assertion operators (`==` / `contains` / `!contains` / `exists` / `!exists` / `matches`, where `contains` / `!contains` match both string substrings and exact JSON array members, for example `@assert body.roles contains "admin"`) and dynamic macros such as `{{$uuid}}`.
- **Batch and concurrency**: `rupost t dir/ --mode parallel --concurrency 4` — DAG topological scheduling, parallel state clones, and fail-fast.
- **Network diagnostics and snapshots**: `rupost diagnose <url>` breaks down DNS / TCP / TLS / HTTP timing and certificate health; `--save-snapshot` records a snapshot.
- **Local mock**: `rupost mock config.json --port 9000` — trie path-parameter capture and multi-variant conditional responses.
- **Streaming protocols**: `@websocket` long-lived `SEND` / `EXPECT` scripts with automatic reconnect; SSE stream assertions and incremental LLM output capture (`@stream_to`).
- **Import/export and history**: bidirectional conversion with `curl` / `httpie` / `wget` (`import curl ... --templatize-host` to import and templatize the host; `export curl demo.http --redact` for redacted export); `history list/export` and `generate` to extract regression files from history.

### Optional workbenches and extensions (not the main wedge)

A default source build does not include the commands below. Use `cargo install --path . --features full`, or install the full binary from GitHub Releases / `install.sh` / the Docker image.

| Capability | Command | Notes |
| :--- | :--- | :--- |
| TUI (optional) | `rupost tui [file]` | In-terminal editing / latency waterfall / one-click mock; CLI help marks it optional |
| Web (optional) | `rupost web` | Browser living-doc workbench; the web API is internal, and DTOs have no cross-version compatibility promise |
| AI (optional) | `rupost ai …` | Authoring-time assistance (assert / resolve / bootstrap / triage); execution has zero AI dependency and falls back deterministically without a key |
| Plugin (optional) | `rupost plugin …` | Official samples are in the [community plugin index](doc/community-plugins.md); SPI breadth is frozen (ADR-004) |

---

## 6. Workspace config and credential safety

RuPost manages environments, path sandboxing, plugin default gates, and AI profiles through project-root `rupost.toml`, and stores personal secrets in `$HOME/.rupost/credentials.toml` (enforced `0600` permissions and symlink protection):

```toml
# rupost.toml (safe to commit; do not put a plaintext api_key here)
default_env = "dev"

[environments.dev]
base_url = "http://127.0.0.1:8080"

[paths]
history_file = ".rupost/history.jsonl"
logs_dir = ".rupost/logs"
snapshots_dir = "snapshots"

[plugins]
allow_missing_plugins = false
strict_plugins = false
strict_vars = false

[ai]
default_profile = "default"

[ai.profiles.default]
base_url = "https://api.openai.com/v1"
model = "gpt-4o-mini"
api_key_env = "OPENAI_API_KEY"
```

---

## 7. Documentation

Linked guides under `doc/guides/` are currently written in Chinese. This English README is the overview for international users and AI indexing.

| Topic | Docs |
| :--- | :--- |
| **Getting started** | [5-minute quickstart](doc/guides/quickstart.md) · [post-deploy gate cold start](doc/guides/post_deploy_gate.md) · [user guide](doc/guides/user_guide.md) |
| **Environments and batch** | [variables and environments](doc/guides/variables_and_environments.md) · [batch and concurrent testing](doc/guides/batch_testing.md) |
| **Debugging and mock** | [end-to-end debug guide](doc/guides/debug_guide.md) · [network diagnostics](doc/guides/network_diagnostics.md) · [local mock server](doc/guides/mock_server.md) |
| **Streaming protocols** | [WebSocket testing](doc/guides/websocket_testing.md) · [SSE and LLM streaming](doc/guides/sse_testing.md) · [LLM templates](doc/guides/llm_templates.md) |
| **Plugins and ecosystem** | [plugin and extensibility architecture](doc/architecture/features/plugin_and_extensibility.md) · [community plugin index](doc/community-plugins.md) |
| **Testing and dogfood** | [testing guide](doc/guides/testing_guide.md) · [test flag layers](doc/guides/cli_test_flags.md) · [GitHub Action](doc/guides/github_action.md) · [dogfood showcase](examples/showcase/) · [golden-path examples](examples/README.md) · [security policy](SECURITY.md) |
| **Project evolution** | [changelog](CHANGELOG.md) · [contributing](CONTRIBUTING.md) · [architecture decisions (ADR)](doc/adr/README.md) |
| **Machine-readable index** | [llms.txt](llms.txt) · [website](https://zseyen.github.io/rupost/) |

---

## 8. Limitations

- Windows builds are experimental.
- Assertions use a declarative syntax; there is no general JavaScript or Python scripting extension for assertions.
- GraphQL, gRPC, and HTTP/3 are not supported.
- REST Client response references (`{{response...}}`) are not supported; use `@capture` and `--var-state` instead.
- RuPost is not yet published on crates.io. Use GitHub Releases, `install.sh`, Docker, or a source build.

Test exit codes: `0` means all tests passed, `1` means a test failed, and `2` means a usage, tooling, or artifact error. `130` / `143` are interrupt conventions for `SIGINT` / `SIGTERM`; pass/fail still uses `0 / 1 / 2`.

In inline request mode, place global options directly after `rupost`, for example `rupost --debug GET https://httpbin.org/get`. Use `--strict-vars` in CI to stop requests that contain unresolved variables. Replaying a snapshot may also require redacted credentials through `--var`. Redacted values in `repro.http` are replaced by variables; the file header lists any values that must be supplied with `--var`, `.env`, or `rupost.toml`.

---

## 9. Tech stack and design principles

- **Stack**: Rust · Tokio · Clap · Reqwest (`rustls`) · Axum · Ratatui · Serde · Tracing
- **Design principles**:
  1. **First principles**: reason from scratch about the best solution for each feature.
  2. **Clean Architecture and extreme simplicity**: strict layering, Occam's razor, no extra entities without need.
