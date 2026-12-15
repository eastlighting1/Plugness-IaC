# Plugness YAML Frontend (`plugness-iac`)

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

**`plugness-iac`** is the Terraform-style Strict YAML configuration frontend for Plugness (`plugness-frontend-yaml`). It parses project-local YAML resources, resolves bundled packs and layered overlays, expands `rules:` shorthand and Brief templates, and emits the shared canonical Intermediate Representation (IR) consumed by the `plugness` core.

## Key Capabilities

- **Strict YAML security boundary**: Rejects anchors (`&`), aliases (`*`), merge keys (`<<`), arbitrary tags, duplicate keys, bidi control characters, and symlink/junction escapes outside the project root. Enforces file-size, node, nesting, and fuel limits.
- **Deterministic layered merge**: Composes bundled packs (`use:`), project defaults, Blueprint overrides, explicit `$append`/`$prepend` list operators, and `--set` CLI overrides while preserving per-field source provenance.
- **Authoring ergonomics**: Includes 6 versioned packs, 7 starter presets, `rules:` shorthand expansion, lossless CST formatting (`fmt`), editor JSON Schema export (`schema`), and verified IR round-trip conversion (`export`).
- **Full IR parity with Ontology**: Compiles to the same 15 resource kinds and identical snapshot IDs as `plugness-onto`.

## Quick Start

Windows x64 · Python 3.11+ or Node.js 20+. Choose one installation method.

`uv add "plugness-core[iac]"` · `npm i plugness-core plugness-iac`

For conversion to Turtle, install both frontends with `uv add plugness` or `npm i plugness`.

Use `uv run plugness` or `npx plugness` for project-local installs.

```powershell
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

| Document | English | 한국어 | 简体中文 |
| --- | --- | --- | --- |
| User Guide (Levels 0–3) | [guide.md](docs/en/guide.md) | [guide.md](docs/ko/guide.md) | [guide.md](docs/zh-CN/guide.md) |
| Strict YAML Syntax & Merge | [syntax-and-merge.md](docs/en/syntax-and-merge.md) | [syntax-and-merge.md](docs/ko/syntax-and-merge.md) | [syntax-and-merge.md](docs/zh-CN/syntax-and-merge.md) |
| Bundled Packs & Presets | [packs-and-presets.md](docs/en/packs-and-presets.md) | [packs-and-presets.md](docs/ko/packs-and-presets.md) | [packs-and-presets.md](docs/zh-CN/packs-and-presets.md) |

Legacy entry points: [USER-GUIDE.md](USER-GUIDE.md) · [corpus/syntax/README.md](plugness-iac/corpus/syntax/README.md).

## FEP Capabilities & Assets

- **Required FEP methods**: `handshake`, `detect`, `compile`
- **Optional FEP methods**: `init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, `export`
- **Core owns file writes**: All file-mutating FEP methods return file plans; the `plugness` core enforces path containment, backups, and confirmations.
- **Assets**: 6 bundled packs (`plugness-iac/packs/`), 7 init presets (`plugness-iac/presets/`), YAML authoring schemas (`spec/yaml/`), syntax & invalid corpora (`plugness-iac/corpus/`), and shared conformance scenarios (`conformance/yaml/`).

## Build & Test

The frontend crates (`iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol`) live in `crates/` and build from the root Cargo workspace (Rust 1.85+ / edition 2024):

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
