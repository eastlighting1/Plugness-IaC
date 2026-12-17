# Bundled Packs and Presets

> Languages: **English** | [한국어](../ko/packs-and-presets.md) | [简体中文](../zh-CN/packs-and-presets.md)

`plugness-iac` ships **6 versioned packs** (referenced via `spec.use: [plugness:pack/<name>@1]`) and **7 initialization presets** (`plugness init --frontend yaml --preset <name>`). Every pack enforces fail-closed deny defaults and leaves web and network access disabled unless explicitly configured.

## Bundled Packs (`plugness-iac/packs/`)

Packs provide reusable, version-pinned baselines that projects compose through `spec.use` without duplicating boilerplate. At the project level, `plugness:pack/starter@1` supplies shared Project defaults including a default Domain and standard Class baseline. For read-only inspection and structured reviews, `plugness:pack/readonly@1` establishes read-only Blueprint defaults alongside a write-denying Policy, while `plugness:pack/reviewer@1` adds a structured review Policy, Output Check, and review defaults.

For active code modification and stricter runtime isolation, `plugness:pack/code-worker@1` configures a Workcell-scoped code editing and test execution baseline, and `plugness:pack/net-closed@1` enforces a strict network-closed posture (`web: off` with closed egress). Finally, `plugness:pack/shield-basic@1` layers in baseline Input and Output Shield definitions that block secret and PII leakage.

Inspect, eject, or lock any bundled pack through the CLI:

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## Starter Presets (`plugness-iac/presets/`)

While packs are composable layers, presets scaffold a complete, editable project directory wired to the appropriate packs and starter Blueprints. Each preset initializes a ready-to-validate workspace tailored to a distinct role:

| Preset | Generated Blueprint(s) | Typical Use Case |
| --- | --- | --- |
| `starter` | `assistant` | Minimal read-only assistant starting point |
| `readonly` | `explorer` | Repository exploration with write-denying Policy |
| `code-worker` | `coder` | Isolated Workcell code implementation worker |
| `reviewer` | `reviewer` | Code review with structured Check and Brief |
| `net-closed` | `offline-worker` | Air-gapped / network-disabled execution |
| `shield-basic` | `guarded-worker` | Input & Output Shield enabled by default |
| `multi-agent` | Multiple roles (`agents.yaml`) | Main-to-Sub-agent delegation and collaboration |

All seven presets are mirrored in `plugness-onto` and compile to identical normalized IR snapshots across both frontends.
