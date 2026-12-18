# YAML Frontend User Guide

> Languages: **English** | [한국어](docs/ko/guide.md) | [简体中文](docs/zh-CN/guide.md)

This guide covers the bundled `plugness` core and `plugness-frontend-yaml` executable. Place them beside `frontends.lock` so the version, platform, and hash entries match the binaries on disk; the core verifies the hash before speaking FEP, and editing `frontends.lock` never approves an unverified binary.

Run all commands below from your project directory, or pass `--root <directory>`.

## Level 0: Select a Preset

Start with a preset to scaffold a ready-to-validate workspace, then lock bundled pack hashes and validate:

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

Seven presets are available: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent` (see [Bundled Packs & Presets](docs/en/packs-and-presets.md)). The first six generate two authored files within 20 lines; `multi-agent` uses a 40-line cap. The core owns `.plugness/packs.lock`, while the frontend returns file plans rather than writing directly.

`code-worker` grants a Workcell-scoped write boundary, while read-only presets restrict writes further. All packs enforce fail-closed deny defaults and keep web and network access disabled unless explicitly configured. If your configuration requires enforcement a host cannot provide, validation fails instead of silently weakening the requirement.

## Level 1: Add a Policy & Editor Schemas

Create `.plugness/policies/no-curl.yaml` to block `curl` invocations through `Bash`:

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

Attach `no-curl` to the Blueprint's ordered `spec.policy` list. Plain YAML lists replace earlier pack layers, so wrap your addition in `$prepend` or `$append` to preserve the policies supplied by your packs:

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

Policy rules are evaluated in declared order, so a later rule never overrides an earlier `deny`. Next, export editor schemas, check formatting, validate the merged result, and inspect any error code:

```sh
plugness schema export
plugness fmt --yes
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

- `schema export`: writes self-contained local editor schemas under `.plugness/schema/` with no remote `$ref`. Unknown fields fail with the file path, line and column, error code, and a repair hint when available.
- `fmt --check`: checks formatting in read-only mode; run `fmt --yes` to write reviewed formatting changes through the core with backup.
- `migrate`: returns a preview plan until you pass `--write --yes`.

## Level 2: Add Operating Resources

Author `Egress`, `Budget`, `Routes`, `Operations`, and `Watch` resources under `.plugness/<kind>/` using the exported kind schemas:

| Resource | What to Configure | Where Connected |
| --- | --- | --- |
| `Egress` | Allowed destinations, protocols, and enforcement level | `Blueprint.spec.egress` and required enforcement |
| `Budget` | Session/turn spending limits and pricing | `Blueprint.spec.budget` |
| `Routes` | Cross-domain route rules and intent mapping | `Project` domains and referenced route resources |
| `Operations` | Assignment, dispatch, and scaling policy | Project operating resources |
| `Watch` | Metrics, alarms, and OTLP export | Alarm `blueprint` references |

Validate after each addition—limits, cross-references, and host capability requirements are checked independently. Then plan, probe, apply, and check for drift:

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --dry-run
plugness apply --host codex --yes
plugness drift
```

Host probes and `doctor` distinguish declared settings from measured enforcement; a valid configuration alone does not prove runtime enforcement.

## Level 3: Connectors, Extensions & Backends

A `Connector` declares a named tool contract alongside its command, file, HTTP, or SQL settings. Keep credentials strictly as `secret://name` references—never inline secrets—and grant the resulting `<connector>.<tool>` explicitly in `Blueprint.spec.tools`.

Extension code lives under `plugness_ext/<name>/` with its descriptor, where the core verifies paths, hashes, and execution admission. Backend adapters must also pass contract and admission checks before activation. Schemas validate configuration shape, while runtime services enforce their own availability gates.

## Freeze, Compare & Convert

Freeze validated settings into an immutable golden image, compare snapshots, or convert to Ontology:

```sh
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`freeze` bundles the resolved IR, exact used pack contents, both lock records, and the host-manifest version into a content-addressed golden image. `golden verify` recompiles your current source and exits `0` when resources match or `10` on source drift.

`convert` writes expanded resources into an empty output directory and recompiles them with the destination frontend before reporting `roundtrip_verified`. Expanded output strips pack dependencies and merge shorthand while keeping origin comments; keep your original project until verification succeeds.

Running with `run --golden` loads the embedded configuration without reading authored source files. Host, Brief, and session admission still run at startup—passing an image check is not the same as completing a task session.

## Next Steps

- Parser restrictions, layer precedence, and `rules:` shorthand: [Strict YAML Syntax & Merge](docs/en/syntax-and-merge.md)
- Built-in pack and preset comparison: [Bundled Packs & Presets](docs/en/packs-and-presets.md)
