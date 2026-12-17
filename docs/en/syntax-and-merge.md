# Strict YAML Syntax, Merge Rules & `rules:` Shorthand

> Languages: **English** | [한국어](../ko/syntax-and-merge.md) | [简体中文](../zh-CN/syntax-and-merge.md)

`plugness-iac` restricts YAML 1.2 to a deterministic, auditable subset so configuration files cannot hide behavior behind implicit tags, anchors, or filesystem escapes.

```mermaid
flowchart LR
  D["Discover Files"] --> P["Strict YAML Parser"]
  P --> M["Pack & Layer Merge"]
  M --> R["rules: Expansion"]
  R --> S["CLI --set Overrides"]
  S --> IR["Canonical IR"]
```

## 1. Strict YAML Restrictions & Limits

To prevent YAML bombs, hidden aliasing, and ambiguous decoding, the parser enforces strict syntax, numeric, and filesystem boundaries:

- **Rejected YAML constructs**
  - Anchors (`&`), aliases (`*`), merge keys (`<<`), and arbitrary custom tags (`!custom`) fail under `PLG-2xxx`.
  - Duplicate mapping keys fail with `PLG-2001`, pointing to the line number of the first definition.
  - Bidirectional control characters and invalid UTF-8 sequences are rejected anywhere in keys, values, or comments.
- **Numeric and filesystem boundaries**
  - Decimal amounts are preserved as exact source text and never routed through binary floating-point types.
  - Input limits cap projects at 1 MiB per file, 16 MiB total input, 1,024 files, and 2,048 emitted IR resources.
  - Symlinks or junctions escaping the project root are rejected, and `file://` references must stay inside the project root without environment-variable interpolation.

## 2. File Discovery & `include`

`plugness-iac` discovers project files in three fixed locations:

- **Entry file**: `plugness.yaml` (`kind: Project`) at the project root.
- **Kind directories**: immediate `.yaml` files inside the 13 `.plugness/<kind>/` folders. Subdirectories inside kind folders fail with `PLG-1007`.
  - Core and policy: `blueprints`, `briefs`, `policies`, `shields`, `checks`
  - External and data: `connectors`, `egress`, `knowledge`, `caches`
  - Operations: `budgets`, `routes`, `operations`, `watch`
- **Explicit includes**: `Project.spec.include` loads listed files or immediate `.yaml` files in listed directories non-transitively. Use `include` for `Extension` files or custom team directories.

## 3. Layered Merge Semantics

Contributions fold deterministically from lowest to highest precedence:

1. Bundled packs (`spec.use`, in declared order)
2. Project defaults
3. Resource-specific declarations (for example, `Blueprint`)
4. `rules:` shorthand expansion
5. CLI `--set` overrides (disallowed in `--golden` execution)

During folding, each value type follows one fixed rule:

- **Scalars**: a later layer replaces earlier values.
- **Mappings**: keys merge recursively; incompatible types fail with `PLG-5001`.
- **Lists**: plain lists replace earlier layers outright. When you want to keep inherited pack items instead of replacing them, wrap additions in `$append` or `$prepend` (applying them to a non-list fails with `PLG-5002`):

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

Omitting `Project.spec.default_domain` derives the single declared Domain automatically. Write `default_domain: null` to explicitly omit a default Domain—this authoring-only marker is stripped before IR emission.

## 4. `rules:` Shorthand & Brief Templates

`rules:` shorthand validates and expands deterministically into tracked `Blueprint`, `Policy`, `Check`, `Brief`, `Shield`, and `Watch` resources before `--set` overrides and final IR validation. Inspect the expanded output at any time with `plugness explain --compile`.

Brief templates use a closed template grammar with deterministic canonical rendering and zero template-side I/O. When formatting files, `plugness fmt` operates on a lossless CST to normalize key order, quoting, and indentation while preserving comments and blank lines.
