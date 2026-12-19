# Bundled Packs and Presets

> Languages: **English** | [한국어](../ko/packs-and-presets.md) | [简体中文](../zh-CN/packs-and-presets.md)

`plugness-iac` ships **6 versioned packs** (referenced via `spec.use: [plugness:pack/<name>@1]`) and **13 initialization presets** (`plugness init --frontend yaml --preset <name>`). Every pack enforces fail-closed deny defaults and leaves web and network access disabled unless explicitly configured.

## Bundled Packs (`plugness-iac/packs/`)

Packs are reusable, version-pinned baselines that projects compose through `spec.use` without duplicating boilerplate:

- **Project baseline**
  - `plugness:pack/starter@1`: shared Project defaults including a default Domain and standard Class baseline.
- **Read-only inspection and review**
  - `plugness:pack/readonly@1`: read-only Blueprint defaults paired with a write-denying Policy.
  - `plugness:pack/reviewer@1`: structured review Policy, Output Check, and review defaults.
- **Code execution and runtime isolation**
  - `plugness:pack/code-worker@1`: Workcell-scoped code editing and test execution baseline.
  - `plugness:pack/net-closed@1`: strict network-closed posture (`web: off` with closed egress).
  - `plugness:pack/shield-basic@1`: baseline Input and Output Shield definitions that block secret and PII leakage.

Inspect, eject into editable local files, or lock any bundled pack through the CLI:

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## Starter Presets (`plugness-iac/presets/`)

While packs are composable layers, presets scaffold a complete, editable project directory wired to the matching packs and starter Blueprints:

| Preset | Generated Blueprint(s) | Typical Use Case |
| --- | --- | --- |
| `starter` | `assistant` | Minimal read-only assistant starting point |
| `readonly` | `explorer` | Repository exploration with write-denying Policy |
| `code-worker` | `coder` | Isolated Workcell code implementation worker |
| `reviewer` | `reviewer` | Code review with structured Check and Brief |
| `net-closed` | `offline-worker` | Air-gapped or network-disabled execution |
| `shield-basic` | `guarded-worker` | Input & Output Shield enabled by default |
| `multi-agent` | Multiple roles (`agents.yaml`) | Main-to-Sub-agent delegation and collaboration |
| `paper-writing` | `lead`, `researcher`, `writer`, `reviewer` | Full configuration of a paper-writing workflow |
| `market-research` | `lead`, `scout`, `writer` | Market and competitor research |
| `bug-fix` | `lead`, `implementer`, `reviewer` | Bug fixes with automatic tests and review |
| `data-analysis` | `lead`, `analyst`, `writer` | Data analysis reports from fixed queries |
| `translation` | `lead`, `translator`, `reviewer` | Document translation and review |
| `customer-support` | `product-support`, `order-support` | Customer support with approved replies |

All 13 presets are available in `plugness-onto` and compile to identical normalized IR snapshots across both frontends.
