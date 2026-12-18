<h1 align="center">Plugness IaC</h1>

<p align="center">
  <strong>Strict YAML configuration for Plugness with reusable packs, presets, and layered overrides.</strong>
</p>

<p align="center">
  <a href="https://pypi.org/project/plugness-iac/"><img src="https://img.shields.io/pypi/v/plugness-iac" alt="PyPI version"></a>
  <a href="https://www.npmjs.com/package/plugness-iac"><img src="https://img.shields.io/npm/v/plugness-iac" alt="npm version"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="Alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="Rust">
  <img src="https://img.shields.io/badge/focus-Strict_YAML-0F766E" alt="Strict YAML">
  <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/actions/workflows/release.yml"><img src="https://github.com/eastlighting1/Plugness-IaC/actions/workflows/release.yml/badge.svg" alt="Test and release"></a>
</p>

<p align="center">
  <a href="#what-it-provides">What It Provides</a> |
  <a href="#quick-start">Quick Start</a> |
  <a href="#documentation">Documentation</a> |
  <a href="#fep-capabilities--repository-assets">FEP Capabilities &amp; Repository Assets</a> |
  <a href="#build--test">Build &amp; Test</a>
</p>

<p align="center">
  <strong>English</strong> · <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md">한국어</a> · <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md">简体中文</a>
</p>

`plugness-iac` is the Terraform-style Strict YAML configuration frontend for Plugness (`plugness-frontend-yaml`). It reads project-local YAML resources, resolves bundled packs and layered overlays, expands `rules:` shorthand and Brief templates, and emits the canonical Intermediate Representation (IR) consumed by the `plugness` core.

```mermaid
flowchart LR
  Y["YAML Files"] --> P["Strict Parser"]
  P --> M["Pack & Merge"]
  M --> R["Rules Expansion"]
  R --> IR["Canonical IR"]
```

Both frontends compile to the same 15 resource kinds and identical snapshot IDs, so projects can convert between `plugness-iac` and `plugness-onto` without losing meaning.

## What It Provides

Strict YAML gives teams a deterministic, auditable configuration boundary with no hidden behavior:

- **Strict parser safety**: rejects anchors, aliases, merge keys, custom tags, duplicate keys, bidirectional control characters, and symlinks or junctions escaping the project root, alongside hard limits on file size, node count, nesting depth, and parser fuel.
- **Deterministic layered merge**: folds bundled packs, project defaults, Blueprint overrides, explicit `$append`/`$prepend` list edits, and `--set` CLI flags in a fixed order while tracking per-field source provenance.
- **Authoring and validation tooling**: ships 6 versioned packs, 7 starter presets, `rules:` shorthand expansion, a comment-preserving CST formatter (`fmt`), local editor JSON Schema export (`schema`), and round-trip IR export (`export`).

## Quick Start

Prebuilt packages require **Windows x64** with **Python 3.11+** or **Node.js 20+**. Install the package that matches your workflow:

| Workflow | Python | Node.js |
| --- | --- | --- |
| YAML + JSON IR | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| YAML + Turtle + JSON IR (for conversion) | `uv add plugness` | `npm i plugness` |

For project-local installs, prefix the commands below with `uv run` or `npx`:

```sh
# 1. Initialize a YAML project from a preset and lock packs
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate

# 2. Export local editor schemas and check formatting
plugness schema export
plugness fmt --yes
plugness fmt --check

# 3. Freeze into a content-addressed golden image or convert to Ontology
plugness freeze
plugness convert --to onto --out ontology-copy
```

## Documentation

Start with the user guide for hands-on authoring, then inspect the syntax and baseline references as needed:

- [User Guide (Levels 0–3)](docs/en/guide.md): preset initialization, policies, operating resources, connectors, and round-trip conversion.
- [Strict YAML Syntax & Merge](docs/en/syntax-and-merge.md): parser restrictions, file discovery, layer precedence, and `rules:` shorthand.
- [Bundled Packs & Presets](docs/en/packs-and-presets.md): overview of the 6 versioned packs and 7 starter presets.
- [Syntax Corpus README](plugness-iac/corpus/syntax/README.md): valid and invalid YAML syntax test cases.

## FEP Capabilities & Repository Assets

`plugness-iac` speaks the Frontend Execution Protocol (FEP) with the `plugness` core. File-mutating FEP methods return file plans only; the core enforces path containment, backups, and confirmation prompts before writing to disk.

- **FEP methods**
  - Required: `handshake`, `detect`, `compile`
  - Optional authoring and inspection: `init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, `export`
- **Bundled assets**
  - `plugness-iac/packs/`: 6 versioned baseline packs
  - `plugness-iac/presets/`: 7 starter init presets
  - `spec/yaml/`: YAML authoring JSON Schemas
  - `plugness-iac/corpus/`: syntax and invalid-input corpora
  - `conformance/yaml/`: shared conformance scenarios
- **Frontend crates (`crates/`)**
  - `iac-syntax`, `iac-loader`, `iac-model`: strict YAML parsing, file discovery, and AST/model types
  - `iac-packs`, `iac-merge`, `iac-rules`: pack resolution, layered merge, and `rules:` shorthand expansion
  - `iac-tools`, `iac-diagnostics`, `iac-protocol`: formatter/schema/export tools, diagnostics, and FEP transport

## Build & Test

Build and test from the root Cargo workspace using Rust 1.85+ (edition 2024):

```sh
python assemble.py
cargo test --release --locked --workspace --lib
```

Run deterministic mutation fuzzing:

```powershell
# Windows
pwsh -File plugness-iac/tools/fuzz.ps1 -Seconds 600
```

```sh
# Linux
sh plugness-iac/tools/fuzz-linux.sh 600
```
