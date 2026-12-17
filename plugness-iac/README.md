# `plugness-iac/` Assets and Tools

This directory holds the bundled packs, starter presets, syntax/error corpora, scenarios, and test/fuzz scripts for the `plugness-iac` YAML frontend.

- **Rust crates (`iac-*`)**: [`../crates/`](../crates/)
- **YAML schemas**: [`../spec/yaml/`](../spec/yaml/)
- **Conformance scenarios**: [`../conformance/yaml/`](../conformance/yaml/)
- **User guides**: [English](../docs/en/guide.md) | [한국어](../docs/ko/guide.md) | [简体中文](../docs/zh-CN/guide.md)
- **Repository overview**: [`../README.md`](../README.md)

## Contents

| Path | Description |
| --- | --- |
| `packs/` | Six version-pinned built-in packs (`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`) |
| `presets/` | Seven starter presets (`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`) |
| `corpus/` | Accepted and rejected Strict YAML syntax test inputs ([`corpus/syntax/README.md`](corpus/syntax/README.md)) |
| `scenarios/` | End-to-end YAML frontend scenarios |
| `tests/` | Requirement-to-test trace maps (`*-TRACE.yaml`) |
| `tools/` | Local verification scripts and deterministic mutation fuzz runners |
| `vendor/yaml-rust2/` | Vendored scanner-only YAML tokenizer with local strict-mode patches |

## Running Local Checks

From the repository root (after running `python assemble.py`):

```sh
node plugness-iac/tools/check.mjs
cargo test --release --locked --workspace --lib
```

Deterministic mutation fuzzing:

```powershell
# Windows
pwsh -File plugness-iac/tools/fuzz.ps1 -Seconds 600
```

```sh
# Linux
sh plugness-iac/tools/fuzz-linux.sh 600
```
