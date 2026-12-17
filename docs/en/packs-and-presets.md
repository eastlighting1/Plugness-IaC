# Bundled Packs and Presets

> Languages: **English** | [한국어](../ko/packs-and-presets.md) | [简体中文](../zh-CN/packs-and-presets.md)

`plugness-iac` ships **6 versioned packs** (referenced via `spec.use: [plugness:pack/<name>@1]`) and **7 initialization presets** (`plugness init --frontend yaml --preset <name>`). Every pack keeps fail-closed deny defaults and leaves web/network access disabled unless explicitly configured.

## Bundled Packs (`plugness-iac/packs/`)

| Pack Reference | Purpose |
| --- | --- |
| `plugness:pack/starter@1` | Common Project defaults (default Domain and standard Class baseline) |
| `plugness:pack/readonly@1` | Read-only Blueprint defaults and write-denying Policy |
| `plugness:pack/code-worker@1` | Workcell-scoped code editing and test execution baseline |
| `plugness:pack/reviewer@1` | Structured review Policy, Check, and review defaults |
| `plugness:pack/net-closed@1` | Strict network-closed baseline (`web: off`, closed egress posture) |
| `plugness:pack/shield-basic@1` | Basic Input and Output Shield definitions blocking secrets/PII |

Inspect or eject any pack through the CLI:

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## Starter Presets (`plugness-iac/presets/`)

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
