<h1 align="center">Plugness IaC</h1>

<p align="center">
  <strong>Strict YAML Declarative Frontend, JSON Schemas, Reusable Packs, and Presets for Plugness.</strong>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/releases"><img src="https://img.shields.io/github/v/release/eastlighting1/Plugness-IaC" alt="Release"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="rust-engine">
  <img src="https://img.shields.io/badge/protocol-FEP_JSON--RPC-0F766E" alt="FEP JSON-RPC">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="#why-plugness-iac">Why Plugness IaC</a> |
  <a href="#quickstart">Quickstart</a> |
  <a href="#packs-and-presets">Packs &amp; Presets</a> |
  <a href="#architecture">Architecture</a>
</p>

<p align="center">
  <strong>English</strong> | <a href="README.ko.md">한국어</a>
</p>

`Plugness IaC` is the strict YAML frontend (`plugness-frontend-yaml`) for [Plugness](https://github.com/eastlighting1/plugness). Unlike permissive YAML loaders that silently coerce types or expand hidden anchors, **Plugness IaC parses strict, positioned YAML with a lossless CST, merges layered packs with full origin provenance, compiles `rules:` shorthand and Brief templates, and emits Plugness's canonical IR over a read-only JSON-RPC protocol**.

## Quickstart

### Install

Prebuilt `plugness-frontend-yaml` binaries are bundled with the core CLI in the [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness/releases) Windows x64 archive, PyPI wheel, and npm package (hash-pinned via `frontends.lock`):

```bash
pip install plugness
```

or

```bash
npm install -g plugness
```

To build `plugness-frontend-yaml` from source, see [Building from Source](#building-from-source).

## 30-Second Quickstart

```bash
# Scaffold a project with the YAML frontend and a built-in preset
plugness init --frontend yaml --preset code-worker

# Pin pack hashes, validate against canonical IR, and check formatting
plugness pack lock
plugness validate
plugness fmt --check
```

Or author a minimal project directly:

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

## Start Here

- YAML frontend user guide (English): [`plugness-iac/USER-GUIDE.md`](plugness-iac/USER-GUIDE.md)
- Technical architecture & stage records: [`plugness-iac/README.md`](plugness-iac/README.md)
- YAML authoring guide (Korean): [`docs/user/yaml.md`](https://github.com/eastlighting1/plugness/blob/main/docs/user/yaml.md)
- Presets guide (Korean): [`docs/user/presets.md`](https://github.com/eastlighting1/plugness/blob/main/docs/user/presets.md)
- Surface JSON Schemas: [`spec/yaml/`](spec/yaml/)
- Conformance scenarios: [`conformance/yaml/`](conformance/yaml/)

## Why Plugness IaC

Plugness IaC enforces deterministic compilation from authored YAML to canonical IR (and back):

```mermaid
flowchart LR
    A["YAML project<br/>& bundled packs"] --> B["iac-syntax<br/>Strict AST & lossless CST"]
    B --> C["iac-loader<br/>Root-contained files"]
    C --> D["iac-model & iac-packs<br/>Envelope & pack resolution"]
    D --> E["iac-merge & iac-rules<br/>5-layer merge & shorthand"]
    E --> F["iac-protocol<br/>Read-only FEP JSON-RPC"]
    F --> G["Plugness Core<br/>Canonical IR"]
    G --> H["iac-tools<br/>Deterministic YAML export"]
```

- **Strict YAML subset.** Anchors, aliases, merge keys, arbitrary tags, and decoded duplicate keys are rejected with exact 1-based Unicode-scalar line/column positions.
- **Zero float drift.** Finite numeric amounts retain their exact decimal source text instead of passing through binary floating point.
- **Bounded parsing.** Shared fuel accounting and explicit caps govern file size (1 MiB/file, 16 MiB/project), nesting depth, AST nodes, keys, and collection items.
- **Lossless formatting & provenance.** The CST retains comments, blank lines, key order, and scalar styles; the merge engine tracks the exact file and layer origin of every merged value.
- **Core-owned disk writes.** `init`, `fmt`, `migrate`, `schema`, `packs.eject`, and `export` return file plans — `plugness-frontend-yaml` never writes to the user's workspace itself.

## CLI Workflows (via `plugness`)

```bash
# Export offline editor JSON Schemas to .plugness/schema/
plugness schema export

# Inspect rule shorthand expansion and effective IR
plugness explain --compile
plugness explain PLG-3104

# Inspect or eject bundled packs
plugness pack list
plugness pack show readonly
plugness pack eject readonly

# Format YAML in place (core handles backups & writes)
plugness fmt --yes

# Round-trip convert to Ontology frontend via canonical IR
plugness convert --to onto --out converted-onto
```

## Packs and Presets

| Name | Pack (`plugness:pack/<name>@1`) | Init Preset (`--preset`) | Purpose |
| --- | --- | --- | --- |
| `starter` | Yes | Yes | Minimal project baseline with deny-by-default posture |
| `readonly` | Yes | Yes | Read-only inspection agent with writes and shell disabled |
| `code-worker` | Yes | Yes | Scoped Workcell code-editing agent |
| `reviewer` | Yes | Yes | Read-focused code reviewer baseline |
| `net-closed` | Yes | Yes | Explicitly closed web and egress profile |
| `shield-basic` | Yes | Yes | Baseline input/output shield rules |
| `multi-agent` | — | Yes | Multi-agent delegation starter layout |

## FEP Capabilities

`plugness-frontend-yaml` implements the read-only Frontend Extension Protocol (FEP) over JSON-RPC:

| Method | Role |
| --- | --- |
| `handshake` / `detect` | Advertise capabilities and detect YAML projects (`plugness.yaml`) |
| `compile` | Load, validate, merge, expand `rules:`, and emit canonical IR + diagnostics |
| `export` | Project canonical IR into deterministic YAML file plans (re-verified before return) |
| `init` | Generate preset file plans for new projects |
| `packs.list` / `packs.show` / `packs.eject` | Inspect bundled packs or generate eject plans |
| `fmt` / `migrate` / `schema` / `explain` | Formatting plans, API-version checks, offline JSON Schemas, compile provenance |

## Architecture

Plugness IaC contributes nine Rust crates plus packs, presets, schemas, corpus files, and fuzzing harnesses in its own workspace:

```text
crates/
  iac-syntax/             ← Strict, positioned YAML parser, fuel accounting, lossless CST
  iac-loader/             ← Deterministic, root-contained project discovery & input hashing
  iac-model/              ← Envelope & surface schema validation, Brief template grammar
  iac-packs/              ← Bundled pack catalog, dependency resolver, lock checks, file plans
  iac-merge/              ← Pure 5-layer merge engine with origin provenance & --set overrides
  iac-rules/              ← Pure `rules:` shorthand compiler (merge stage 4c)
  iac-tools/              ← Pure Brief renderer, formatter, migration, and IR-to-YAML exporter
  iac-diagnostics/        ← Wire diagnostics with catalog codes, origins, and secret redaction
  iac-protocol/           ← Sequential read-only JSON-RPC server (`plugness-frontend-yaml`)

plugness-iac/
  packs/                  ← Six versioned YAML packs + `RELEASED.yaml`
  presets/                ← Seven init presets
  corpus/                 ← Accepted & rejected strict-YAML syntax test corpus
  tools/                  ← Workspace checker & supervised mutation fuzz runners
  vendor/yaml-rust2/      ← Patched scanner-only YAML derivative

spec/yaml/                ← 17 offline JSON Schemas (no remote `$ref`)
conformance/yaml/         ← Conformance vectors and end-to-end YAML scenarios
```

### Compilation Pipeline

```text
YAML files + --set overrides
    │
    ▼
iac-syntax (metered UTF-8 scanner -> AST + lossless CST)
    │
    ▼
iac-loader (root-contained discovery, `include`, `file://`, SHA-256 input manifest)
    │
    ▼
iac-model (envelope & surface validation) ◄── iac-packs (bundled pack resolution & lock)
    │
    ▼
iac-merge (5-layer merge + provenance) ──► iac-rules (stage 4c `rules:` expansion)
    │
    ▼
iac-protocol (IR assembly + iac-diagnostics redaction) ──► Canonical IR
```

### Crate Dependency Graph

```text
iac-protocol ──┬──► iac-diagnostics ──┐
               ├──► iac-rules ────────┤
               ├──► iac-tools ────────┼──► iac-merge ──► iac-packs ──► iac-model ──► iac-loader ──► iac-syntax
               └──────────────────────┘                                                                 │
                                                                                                        ▼
plugness-ir ◄── (shared with iac-model, iac-packs, iac-merge, iac-rules, iac-tools, iac-diagnostics)  yaml-rust2
```

## Repositories

| Repository | Role | Primary Artifacts |
| --- | --- | --- |
| [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) | Core runtime, CLI, IR, Python & Node bindings, docs, release packaging | `plugness`, PyPI `plugness`, npm `plugness`, Windows x64 bundle |
| [`eastlighting1/plugness-iac`](https://github.com/eastlighting1/plugness-iac) | Strict YAML declarative frontend, JSON schemas, packs & presets | `plugness-frontend-yaml` |
| [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto) | RDF/Turtle ontology frontend, vocabulary, SHACL shapes & audit queries | `plugness-frontend-onto`, `plugness-onto` |

## Building from Source

This repository owns its Cargo workspace and release version. `python assemble.py` prepares pinned build dependencies in `.sdk/`. Install with `uv add "plugness-core[iac]"`. Node.js: `npm i plugness-core plugness-iac`.

**Prerequisites:** Python 3.11+, Rust 1.85+ (edition 2024), Git.

Code changes run the library suite and wheel installation checks. Packaging-only changes run build and installation checks. Push and PR checks sample 32 formatter cases, 12 deterministic compilations and 12 two-process reproductions. Local defaults, nightly checks, manual runs and releases use 1,000, 200 and 200 cases respectively.

```bash
git clone https://github.com/eastlighting1/plugness-iac.git plugness-iac-build
cd plugness-iac-build
python assemble.py

# Build the YAML frontend binary
cargo build --release --locked -p iac-protocol --bin plugness-frontend-yaml

# Run all YAML frontend crate tests
cargo test --release --locked --workspace --lib
cargo test --release --locked -p iac-protocol --test m1_generated
```

## Non-goals

- **No permissive YAML features.** Anchors, aliases, merge keys, arbitrary tags, and duplicate keys are intentionally rejected to eliminate ambiguity in security policies.
- **No implicit environment interpolation or remote `$ref` / URL fetches.** All compilation inputs are local, hashed, and deterministic.
- **No direct disk mutations.** `plugness-frontend-yaml` is a read-only process; file writes belong strictly to the Plugness core.
- **No core default duplication.** Explicit core defaults remain owned by `plugness-ir` / `plugness-core`.

## Contributing

Contributions follow the guidelines in [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness):

- [Contributing Guide](https://github.com/eastlighting1/plugness/blob/main/CONTRIBUTING.md)
- [Security Policy](https://github.com/eastlighting1/plugness/blob/main/SECURITY.md)
- [Code of Conduct](https://github.com/eastlighting1/plugness/blob/main/CODE_OF_CONDUCT.md)

Core constraints for `plugness-iac`:

1. Keep `iac-syntax`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, and `iac-tools` pure (no filesystem or network I/O).
2. Preserve lossless CST fidelity and value-origin provenance across merges and `rules:` expansions.
3. Verify exported YAML by recompiling it to identical canonical IR before returning a plan.

## License

Dual-licensed under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option. See [LICENSE.md](LICENSE.md).
