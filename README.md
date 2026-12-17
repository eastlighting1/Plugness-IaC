# Plugness YAML Frontend (`plugness-iac`)

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

`plugness-iac` is the Terraform-style Strict YAML configuration frontend for Plugness (`plugness-frontend-yaml`). It reads project-local YAML resources, resolves bundled packs and layered overlays, expands `rules:` shorthand and Brief templates, and emits the canonical Intermediate Representation (IR) consumed by the `plugness` core.

```mermaid
flowchart LR
  Y["YAML Files"] --> P["Strict Parser"]
  P --> M["Pack & Merge"]
  M --> R["Rules Expansion"]
  R --> IR["Canonical IR"]
```

## What It Provides

Strict YAML gives teams a deterministic, auditable configuration boundary. Anchors (`&`), aliases (`*`), merge keys (`<<`), custom tags, duplicate keys, bidi control characters, and symlinks or junctions escaping the project root are all rejected up front, alongside hard limits on file size, node count, nesting depth, and parser fuel.

Configuration layers merge in a fixed order—bundled packs (`use:`), project defaults, Blueprint overrides, explicit `$append`/`$prepend` list edits, and `--set` CLI flags—while tracking per-field source provenance. The frontend ships 6 versioned packs, 7 starter presets, `rules:` shorthand expansion, a comment-preserving CST formatter (`fmt`), local editor JSON Schema export (`schema`), and round-trip IR export (`export`).

Both frontends compile to the same 15 resource kinds and identical snapshot IDs, so projects can convert between `plugness-iac` and `plugness-onto` without losing meaning.

## Quick Start

Requires Windows x64 with Python 3.11+ or Node.js 20+. Choose one installation method:

`uv add "plugness-core[iac]"` · `npm i plugness-core plugness-iac`

To convert projects to Turtle, install both frontends with `uv add plugness` or `npm i plugness`. For project-local installs, prefix commands with `uv run` or `npx`.

```sh
# Initialize a YAML project from a preset
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate

# Export editor schemas and check formatting
plugness schema export
plugness fmt --yes
plugness fmt --check

# Freeze into a content-addressed golden image or convert to Ontology
plugness freeze
plugness convert --to onto --out ontology-copy
```

## Documentation

Start with the [User Guide (Levels 0–3)](docs/en/guide.md) ([한국어](docs/ko/guide.md) | [简体中文](docs/zh-CN/guide.md)) to walk through preset initialization, policies, operating resources, and round-trip conversion. For parser restrictions and layer precedence, read [Strict YAML Syntax & Merge](docs/en/syntax-and-merge.md) ([한국어](docs/ko/syntax-and-merge.md) | [简体中文](docs/zh-CN/syntax-and-merge.md)). To compare built-in baselines, see [Bundled Packs & Presets](docs/en/packs-and-presets.md) ([한국어](docs/ko/packs-and-presets.md) | [简体中文](docs/zh-CN/packs-and-presets.md)).

Additional reference: [Syntax Corpus README](plugness-iac/corpus/syntax/README.md).

## FEP Capabilities & Assets

`plugness-iac` implements the required Frontend Execution Protocol (FEP) methods (`handshake`, `detect`, and `compile`) together with optional authoring and inspection methods (`init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, and `export`). File-mutating FEP methods return file plans only; the `plugness` core enforces path containment, backups, and confirmation prompts before writing to disk.

Bundled assets include 6 packs (`plugness-iac/packs/`), 7 init presets (`plugness-iac/presets/`), YAML authoring schemas (`spec/yaml/`), syntax and invalid corpora (`plugness-iac/corpus/`), and shared conformance scenarios (`conformance/yaml/`).

## Build & Test

The frontend crates (`iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol`) live in `crates/` and build from the root Cargo workspace (Rust 1.85+, edition 2024):

```sh
python assemble.py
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
