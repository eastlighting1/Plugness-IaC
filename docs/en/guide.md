# YAML Frontend User Guide

> Languages: **English** | [한국어](../ko/guide.md) | [简体中文](../zh-CN/guide.md)

This guide uses the bundled `plugness` core and `plugness-frontend-yaml` executable verified by `frontends.lock`. Run commands from a project directory or pass `--root <directory>`.

## Level 0: Select a Preset

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

Seven presets are available: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent`. See [Bundled Packs & Presets](packs-and-presets.md) for what each includes. The core owns `.plugness/packs.lock`; the frontend returns file plans rather than writing directly.

## Level 1: Add a Policy & Editor Schemas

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

Attach `no-curl` to the Blueprint's ordered `spec.policy` list (use `$prepend` or `$append` to preserve pack policies). Policy order matters: a later rule never overrides an earlier `deny`.

```sh
plugness schema export
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

Running `schema export` writes self-contained local editor schemas under `.plugness/schema/` with no remote `$ref`. `fmt --check` validates formatting in read-only mode, while `fmt --yes` publishes reviewed formatting changes through the core with backup.

## Level 2: Operating Resources & `rules:` Shorthand

As a project grows beyond a single Blueprint and Policy, add operating resources in their matching `.plugness/<kind>/` folders and wire them into your Blueprints or Project. `Egress` defines allowed destinations, protocols, and enforcement levels and attaches through `Blueprint.spec.egress`, while `Budget` controls per-session and per-turn spending limits and pricing via `Blueprint.spec.budget`.

For multi-domain and daemon-managed deployments, `Routes` declares cross-domain routing rules and intent mapping referenced from `Project` domains, `Operations` governs assignment, dispatch, and scaling parameters across project operating resources, and `Watch` defines metrics, alarms, and opt-in OTLP export targeting alarm `blueprint` references.

Review changes with `plugness plan --host codex` (or `claude`), measure host enforcement with `doctor --probe`, preview with `apply --dry-run`, apply with `apply --yes`, and track unmanaged edits with `drift`.

## Level 3: Connectors, Freeze & Conversion

Declare Connector tools in `.plugness/connectors/` and grant them in `Blueprint.spec.tools` using their exact `<connector>.<tool>` names. Keep credentials strictly as `secret://name` references and never inline plaintext secrets.

Freeze and convert projects through canonical IR:

```sh
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify` exits `0` for equal resources and `10` for source drift. `convert` recompiles exported files with the destination frontend before reporting `roundtrip_verified`.
