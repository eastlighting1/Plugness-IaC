# YAML Frontend User Guide

> Languages: **English** | [한국어](../ko/guide.md) | [简体中文](../zh-CN/guide.md)

This guide uses the bundled `plugness` core and `plugness-frontend-yaml` executable verified by `frontends.lock`. Run commands from a project directory or pass `--root <directory>`.

## Level 0 — Select a Preset

```powershell
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

Seven presets are available: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent`. See [Bundled Packs & Presets](packs-and-presets.md) for what each includes. The core owns `.plugness/packs.lock`; the frontend returns file plans rather than writing directly.

## Level 1 — Add a Policy & Editor Schemas

Create `.plugness/policies/no-curl.yaml`:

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

Attach `no-curl` to the Blueprint's ordered `spec.policy` list (use `$prepend` or `$append` to preserve pack policies). Policy order is significant—a later rule never overrides an earlier `deny`.

```powershell
plugness schema export
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

- `schema export` writes local editor schemas under `.plugness/schema/` (no remote `$ref`).
- `fmt --check` is read-only; `fmt --yes` writes reviewed formatting changes through the core with backup.

## Level 2 — Operating Resources & `rules:` Shorthand

Author `Egress`, `Budget`, `Routes`, `Operations`, and `Watch` resources in `.plugness/<kind>/`:

| Resource | What to Configure | Where Connected |
| --- | --- | --- |
| `Egress` | Allowed destinations, protocols, enforcement level | `Blueprint.spec.egress` |
| `Budget` | Session/turn spending limits and pricing | `Blueprint.spec.budget` |
| `Routes` | Cross-domain route rules and intent mapping | `Project` domains & route refs |
| `Operations` | Assignment, dispatch, and scaling parameters | Project operating resources |
| `Watch` | Metrics, alarms, and OTLP export | Alarm `blueprint` references |

Review `plugness plan --host codex` (or `claude`), measure host enforcement with `doctor --probe`, preview with `apply --dry-run`, apply with `apply --yes`, and track changes with `drift`.

## Level 3 — Connectors, Freeze & Conversion

- Declare Connector tools in `.plugness/connectors/` and grant them in `Blueprint.spec.tools` as `<connector>.<tool>`. Keep credentials as `secret://name` references—never inline secrets.
- Freeze and convert projects via canonical IR:

```powershell
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify` returns `0` for equal resources and `10` for source drift. `convert` recompiles exported files with the destination frontend before reporting `roundtrip_verified`.
