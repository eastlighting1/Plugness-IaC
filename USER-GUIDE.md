# YAML frontend user guide

> Languages: **English** ([docs/en/guide.md](docs/en/guide.md)) | [한국어](docs/ko/guide.md) | [简体中文](docs/zh-CN/guide.md)

This guide uses the bundled `plugness` core and `plugness-frontend-yaml` executable. Install them beside `frontends.lock`; its version/platform/hash entries must match the actual executables. The core performs discovery, verifies the executable, then calls FEP. Editing a lock hash is not a way to approve an unknown executable. All commands below run from a project directory; use `--root <directory>` when elsewhere.

## Level 0 — select a preset

```powershell
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

Available presets are `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent`. The first six use two authored files and at most twenty lines; `multi-agent` has its own forty-line limit. The core owns `.plugness/packs.lock`. A frontend returns file plans and does not publish them itself.

`code-worker` provides the Workcell write boundary; the read-only presets restrict writes further. Packs retain deny defaults and disabled web/network access unless an explicit supported configuration changes them. Model/tool names and available enforcement depend on the supported host inventory. A configuration that requires unavailable enforcement fails instead of weakening the requirement.

## Level 1 — add a Policy

Add `.plugness/policies/no-curl.yaml`:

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

Add `no-curl` to the Blueprint's ordered `spec.policy` list while preserving the policies supplied by its packs. `$prepend` and `$append` edit lists explicitly. Policy order is significant; a later rule does not undo an earlier deny decision. `validate` checks the merged configuration; the generated schema describes the accepted fields and merge annotations.

```powershell
plugness schema export
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

Editor schemas are written under `.plugness/schema/`. Unknown fields are errors, with the file, position, code and repair hint when available. `fmt --check` is read-only; run `fmt --yes` to publish the reviewed format changes. `migrate` returns a plan until `--write --yes` is supplied.

## Level 2 — add operating resources

Use the kind-specific schemas to author resources in `.plugness/egress/`, `.plugness/budgets/`, `.plugness/routes/`, `.plugness/operations/`, and `.plugness/watch/`.

| Resource | What to configure | Where it is connected |
| --- | --- | --- |
| Egress | Allowed destinations, protocols and enforcement level | Blueprint `spec.egress` and corresponding required enforcement |
| Budget | Session/turn spending limits and pricing | Blueprint `spec.budget` |
| Routes | Cross-domain route rules | Project domains and referenced route resources |
| Operations | Assignment, dispatch and operating policy | Project operating resources |
| Watch | Metrics/alarms for the selected Blueprint | Alarm `blueprint` references |

Validate after each addition. Limits, references and host capability requirements are separate checks. `plan --host codex` or `plan --host claude` shows host-file changes. `apply --host <host> --dry-run` previews; an explicitly requested `apply --yes` publishes after the same gates. Use `drift` to compare managed files with recorded state. Host probes and doctor output distinguish declaration from measurement; configuration validity alone does not prove runtime enforcement.

## Level 3 — connectors, extensions and backends

A Connector defines a named tool contract and its concrete command, file, HTTP or SQL configuration. Its credentials remain references, not inline secrets. A Blueprint names the resulting Connector tool explicitly. Extension code belongs to `plugness_ext/<name>/` with its descriptor; the core checks paths/hashes and execution admission. Backend adapters must pass their contract and admission checks before activation. Schemas describe configuration fields, while later milestone runtime services keep their own availability gates.

## Freeze, compare and convert

```powershell
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

Freeze embeds resolved IR, the actual used pack contents, both lock records and the host-manifest version into an immutable content-addressed image. Verify recompiles the current source; exit `0` means equal resources and `10` means drift. Conversion writes to an empty destination and recompiles it with the destination frontend before reporting `roundtrip_verified`. Expanded output contains no pack dependency or merge shorthand, and preserves origin comments. Keep the original project until that verification succeeds.

`run --golden` selects embedded configuration without reading the authored source; host/Brief/session admission remains a runtime prerequisite. A successful configuration image check is not a completed task session.
