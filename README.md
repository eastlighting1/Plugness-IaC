# Plugness IaC

[![Release](https://img.shields.io/github/v/release/eastlighting1/plugness)](https://github.com/eastlighting1/plugness/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE.md)
[![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](https://github.com/eastlighting1/plugness/blob/main/Cargo.toml)

Strict YAML declarative frontend, JSON schemas, reusable packs, and project presets for [Plugness](https://github.com/eastlighting1/plugness).

`plugness-iac` builds the `plugness-frontend-yaml` executable, which implements Plugness's read-only Frontend Extension Protocol (FEP) over JSON-RPC. It parses strict YAML project trees, resolves bundled packs and layered overrides, compiles `rules:` shorthand and Brief templates, and produces Plugness's canonical Intermediate Representation (IR) — as well as exporting canonical IR back into deterministic YAML.

## Highlights

- **Strict, Positioned YAML Parsing** — Rejects YAML anchors, aliases, merge keys, arbitrary tags, and duplicate keys with exact line/column diagnostics. Retains a lossless CST for formatting, enforces file/node/nesting/fuel limits, and preserves exact decimal text without binary float conversion.
- **Layered Merge with Provenance** — Deterministically folds pack, project, blueprint, and `--set` override layers while tracking value origins and supporting `$append`/`$prepend` on eligible lists.
- **`rules:` Shorthand & Brief Templates** — Expands concise declarative rules into tracked `Blueprint`, `Policy`, `Check`, `BriefTemplate`, `Shield`, and `Watch` resources.
- **Offline, Root-Contained Loading** — `file://` references resolve strictly within the project root with no network fetches and no implicit environment variable interpolation.
- **Core-Owned File Writes** — Authoring operations (`init`, `fmt`, `migrate`, `schema`, `packs.eject`, `export`) return file plans rather than mutating disk directly; the Plugness core validates paths, backs up files, and writes output.

## Repositories

`plugness-iac` is part of the three-repository Plugness workspace:

| Repository | Role | Primary Artifacts |
| --- | --- | --- |
| [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) | Core runtime, CLI, IR, Python & Node bindings, docs, release packaging | `plugness`, PyPI `plugness`, npm `plugness`, Windows x64 bundle |
| [`eastlighting1/plugness-iac`](https://github.com/eastlighting1/plugness-iac) | Strict YAML frontend, JSON schemas, reusable packs & presets | `plugness-frontend-yaml` |
| [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto) | RDF/Turtle ontology frontend, vocabulary, SHACL shapes & audit queries | `plugness-frontend-onto`, `plugness-onto` |

## Usage

Prebuilt `plugness-frontend-yaml` binaries are distributed together with the core runtime in the [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness/releases) Windows x64 bundle, PyPI wheel, and npm package (hash-pinned via `frontends.lock`).

### Quick Start

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
plugness fmt --check
plugness schema export
```

To convert a validated YAML project to the Ontology frontend via the shared IR:

```sh
plugness convert --to onto --out converted-onto
```

### Minimal Example

`plugness.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

`.plugness/blueprints/worker.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

`.plugness/policies/no-curl.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: no-curl
spec:
  rules:
    - id: block-curl
      tool: Bash
      match:
        argv: [curl, "**"]
      decide: deny
```

## Built-in Packs & Presets

- **Bundled Packs (`plugness:pack/<name>@1`)**: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`
- **Init Presets (`plugness init --preset <name>`)**: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`

## Building from Source

The Rust crates in this repository share a workspace `Cargo.toml` and `Cargo.lock` with [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) and [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto). Assemble the shared workspace in a **fresh disposable checkout** before building.

**Prerequisites:** Python 3.11+, Rust 1.85+ (edition 2024), Git.

```sh
git clone https://github.com/eastlighting1/plugness-iac.git plugness-iac-build
cd plugness-iac-build
python assemble.py
cargo build --release --locked -p iac-protocol --bin plugness-frontend-yaml
```

To run the YAML frontend crate tests in the assembled workspace:

```sh
cargo test --locked \
  -p iac-syntax -p iac-loader -p iac-model -p iac-packs \
  -p iac-merge -p iac-rules -p iac-tools -p iac-diagnostics -p iac-protocol
```

## Architecture & Repository Structure

| Path | Description |
| --- | --- |
| [`crates/`](crates/) | Nine Rust crates implementing the YAML frontend pipeline |
| [`plugness-iac/`](plugness-iac/) | Embedded packs (`packs/`), init presets (`presets/`), syntax corpus, fuzz/check tools, and vendored `yaml-rust2` scanner |
| [`spec/yaml/`](spec/yaml/) | JSON Schemas for YAML resource envelopes, surface syntax, and pack metadata |
| [`conformance/yaml/`](conformance/yaml/) | Conformance vectors and end-to-end YAML compilation scenarios |

### Crates

| Crate | Purpose |
| --- | --- |
| `iac-syntax` | Strict, positioned YAML parser, fuel/limit accounting, lossless CST, and scalar coercion |
| `iac-loader` | Deterministic, root-contained project discovery, `include` loading, and input hashing |
| `iac-model` | Positioned envelope and surface schema validation, Brief template grammar |
| `iac-packs` | Bundled pack catalog, dependency resolution, lock checking, and `init`/`eject` file plans |
| `iac-merge` | Five-layer merge orchestration with origin tracking and `--set` overrides |
| `iac-rules` | Pure `rules:` shorthand compiler attached to merge stage 4c |
| `iac-tools` | Pure reference utilities for Brief rendering, formatting, migration, and IR-to-YAML export |
| `iac-diagnostics` | Wire diagnostics with catalog codes, provenance, and secret redaction |
| `iac-protocol` | Read-only JSON-RPC FEP server and the `plugness-frontend-yaml` binary |

## Documentation

- [YAML Frontend User Guide (English)](plugness-iac/USER-GUIDE.md)
- [Technical Notes & Stage Architecture](plugness-iac/README.md)
- [YAML Authoring Guide (Korean)](https://github.com/eastlighting1/plugness/blob/main/docs/user/yaml.md)
- [Presets Guide (Korean)](https://github.com/eastlighting1/plugness/blob/main/docs/user/presets.md)
- [CLI & Schema Reference](https://github.com/eastlighting1/plugness/blob/main/docs/reference/cli-and-schema.md)

## Contributing & Security

Issues, pull requests, and security reports follow the project-wide guidelines in [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness):

- [Contributing Guide](https://github.com/eastlighting1/plugness/blob/main/CONTRIBUTING.md)
- [Security Policy](https://github.com/eastlighting1/plugness/blob/main/SECURITY.md)
- [Code of Conduct](https://github.com/eastlighting1/plugness/blob/main/CODE_OF_CONDUCT.md)

## License

Dual-licensed under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option. See [LICENSE.md](LICENSE.md) for details.
