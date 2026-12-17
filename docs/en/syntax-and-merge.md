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

To prevent YAML bombs, hidden aliasing, and ambiguous decoding, the parser rejects anchors (`&`), aliases (`*`), merge keys (`<<`), and arbitrary custom tags (`!custom`) under `PLG-2xxx`. Duplicate mapping keys are rejected with the line number of the first definition (`PLG-2001`), and bidirectional (bidi) control characters or invalid UTF-8 sequences are disallowed anywhere in keys, values, or comments.

Numeric and filesystem boundaries are equally strict. Decimal amounts are preserved as exact source text and never routed through binary floating-point types. Input size and volume are capped at 1 MiB per file, 16 MiB across the entire project, at most 1,024 files, and 2,048 emitted IR resources. Symlinks or junctions that escape the project root are rejected outright, and `file://` references must remain inside the project root without environment-variable interpolation.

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

During folding, scalars from a later layer replace earlier values, while mappings merge recursively by key and fail on incompatible types (`PLG-5001`). Plain lists replace earlier layers outright; supported list fields also accept `$append` and `$prepend`, failing with `PLG-5002` if applied to a non-list. Finally, omitting `Project.spec.default_domain` derives the single declared Domain automatically; write `default_domain: null` to explicitly omit a default Domain (an authoring-only marker stripped before IR emission).

## 4. `rules:` Shorthand & Brief Templates

`rules:` shorthand validates and expands deterministically into tracked `Blueprint`, `Policy`, `Check`, `Brief`, `Shield`, and `Watch` resources before `--set` overrides and final IR validation; inspect the expanded output at any time with `plugness explain --compile`.

Brief templates rely on a closed template grammar with deterministic canonical rendering and zero template-side I/O. When formatting files, `plugness fmt` operates on a lossless CST to normalize key order, quoting, and indentation while preserving comments and blank lines.
