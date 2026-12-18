# YAML Frontend User Guide

> Languages: **English** | [한국어](../ko/guide.md) | [简体中文](../zh-CN/guide.md)

This guide uses the bundled `plugness` core and `plugness-frontend-yaml` executable verified by `frontends.lock`. Run all commands from your project directory, or pass `--root <directory>`.

## Level 0: Select a Preset

Initialize a workspace from a preset, lock bundled pack hashes, and validate:

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

Seven presets are available: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent` (see [Bundled Packs & Presets](packs-and-presets.md)). The core owns `.plugness/packs.lock`, while the frontend returns file plans rather than writing directly.

## Level 1: Add a Policy & Editor Schemas

Create `.plugness/policies/no-curl.yaml` to block `curl` commands through `Bash`:

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: no-curl}
spec:
  rules:
    - id: block-curl
      tool: Bash
      match: {argv: [curl, "**"]}
      decide: deny
      reason: Network access is not part of this task.
```

Attach `no-curl` to the Blueprint's ordered `spec.policy` list. Plain YAML lists replace earlier pack layers, so wrap additions in `$prepend` or `$append` to preserve pack policies:

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

Policy rules run in declared order, so a later rule never overrides an earlier `deny`. Next, export editor schemas, check formatting, validate, and inspect diagnostics:

```sh
plugness schema export
plugness fmt --yes
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

`schema export` writes self-contained local editor schemas under `.plugness/schema/` with no remote `$ref`. `fmt --check` validates formatting in read-only mode, while `fmt --yes` applies reviewed formatting changes through the core with backup.

## Level 2: Operating Resources & Host Verification

As a project grows beyond a single Blueprint and Policy, add operating resources under `.plugness/<kind>/` and connect them to your Blueprints or Project:

| Resource | What to Configure | Where Connected |
| --- | --- | --- |
| `Egress` | Allowed destinations, protocols, and enforcement level | `Blueprint.spec.egress` |
| `Budget` | Session and turn spending limits and pricing | `Blueprint.spec.budget` |
| `Routes` | Cross-domain routing rules and intent mapping | `Project` domains |
| `Operations` | Assignment, dispatch, and scaling policy | Project operating resources |
| `Watch` | Metrics, alarms, and opt-in OTLP export | Alarm `blueprint` references |

Review host-file changes, measure real host enforcement, apply updates, and check for unmanaged drift:

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --dry-run
plugness apply --host codex --yes
plugness drift
```

## Level 3: Connectors, Freeze & Conversion

Declare Connector tools in `.plugness/connectors/` and grant them in `Blueprint.spec.tools` using their exact `<connector>.<tool>` names. Keep credentials strictly as `secret://name` references and never inline plaintext secrets.

Freeze validated settings into an immutable golden image or convert to Ontology through canonical IR:

```sh
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify` exits `0` for equal resources and `10` for source drift. `convert` recompiles exported files with the destination frontend before reporting `roundtrip_verified`.

## Next Steps

- Parser restrictions, merge precedence, and `rules:` shorthand: [Strict YAML Syntax & Merge](syntax-and-merge.md)
- Built-in packs and presets: [Bundled Packs & Presets](packs-and-presets.md)
