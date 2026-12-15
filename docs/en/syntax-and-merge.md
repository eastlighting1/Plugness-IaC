# Strict YAML Syntax, Merge Rules & `rules:` Shorthand

> Languages: **English** | [한국어](../ko/syntax-and-merge.md) | [简体中文](../zh-CN/syntax-and-merge.md)

`plugness-iac` intentionally restricts YAML 1.2 to a deterministic, auditable subset so configuration files cannot hide behavior behind implicit tags, anchors, or filesystem escapes.

## 1. Strict YAML Restrictions & Limits

| Rule | Behavior |
| --- | --- |
| Anchors (`&`), Aliases (`*`), Merge Keys (`<<`) | **Rejected** (`PLG-2xxx`) — prevents YAML bombs and hidden aliasing |
| Arbitrary YAML Tags (`!custom`) | **Rejected** |
| Duplicate Mapping Keys | **Rejected** with first-definition line (`PLG-2001`) |
| Bidi Control Characters & Invalid UTF-8 | **Rejected** in keys, values, and comments |
| Decimal Amounts | Preserved as exact source text; never parsed through binary floats |
| Size & Count Limits | 1 MiB per file, 16 MiB total project input, max 1,024 files, max 2,048 IR resources |
| Filesystem Containment | Symlinks/junctions escaping project root are rejected; `file://` references stay inside root without env interpolation |

## 2. File Discovery & `include`

1. Entry file: `plugness.yaml` (`kind: Project`).
2. Kind directories: immediate `.yaml` files in the 13 `.plugness/<kind>/` folders (`blueprints`, `briefs`, `policies`, `shields`, `checks`, `connectors`, `egress`, `knowledge`, `caches`, `budgets`, `routes`, `operations`, `watch`). Subdirectories inside kind folders are rejected (`PLG-1007`).
3. Explicit includes: `Project.spec.include` loads listed files or immediate `.yaml` files in listed directories (non-transitive). Use `include` for `Extension` files or custom team directories.

## 3. Layered Merge Semantics

Contributions fold deterministically from lowest to highest precedence:
1. Bundled packs (`spec.use`, in declared order)
2. Project defaults
3. Resource-specific declarations (e.g., `Blueprint`)
4. `rules:` shorthand expansion
5. CLI `--set` overrides (disallowed in `--golden` execution)

Merge operators:
- **Scalars**: later layer replaces earlier layer.
- **Mappings**: recursive key merge; type mismatches fail (`PLG-5001`).
- **Lists**: plain lists replace earlier layers; supported list fields accept `$append` and `$prepend` (`PLG-5002` if applied to a non-list).
- **`default_domain`**: omitting `Project.spec.default_domain` derives the single declared Domain. Write `default_domain: null` to explicitly omit a default Domain (authoring-only marker stripped before IR emission).

## 4. `rules:` Shorthand & Brief Templates

- `rules:` shorthand validates and expands deterministically into tracked `Blueprint`, `Policy`, `Check`, `Brief`, `Shield`, and `Watch` resources before `--set` overrides and final IR validation. Inspect expanded output with `plugness explain --compile`.
- Brief templates use a closed template grammar with deterministic canonical rendering and no template-side I/O.
- `plugness fmt` uses a lossless CST to normalize key order, quoting, and indentation while preserving comments and blank lines.
