# Strict YAML syntax — WBS 4.1

YAML frontend, edition 2024 / MSRV 1.85. Its crates (`iac-*`) live in [`crates/`](../crates/) and build in the root Cargo workspace; this folder keeps the packs, presets, corpus, tools and records. Its schemas are in [`spec/yaml/`](../spec/yaml/) and its scenarios in [`conformance/yaml/`](../conformance/yaml/). The syntax crate runtime dependencies are the local scanner-only yaml-rust2 derivative and arraydeque; its plugness-types dependency is test-only for the amount boundary. The loader crate has additional pure types, Unicode, hashing and platform dependencies.

Current implementation: `plugness-frontend-yaml` implements handshake, detect and whole-project compile, with `init`, `packs.list`, `packs.show`, `packs.eject`, `fmt`, `migrate`, `schema`, `explain`, and `export` advertised as optional capabilities. All file operations return plans; the core owns writes. Export validates and recompiles its virtual output before returning it. Migration currently supports the single shipped API version and rejects unsupported targets. See [the YAML user guide](../docs/user/yaml.md). The sections below retain historical implementation checkpoints; they are not current feature inventories.

Run the local checks from the repository root:

    node Implement/plugness-iac/tools/check.mjs
    cargo build --offline --locked --manifest-path Implement/Cargo.toml -p iac-syntax -p iac-loader -p iac-model -p iac-packs -p iac-merge -p iac-rules -p iac-tools -p iac-diagnostics -p iac-protocol --example syntax_fuzz
    pwsh -File Implement/plugness-iac/tools/fuzz.ps1 -Seconds 600

On Linux, run `sh Implement/plugness-iac/tools/fuzz-linux.sh 600`. Populate the locked Cargo cache before offline execution. The CI template in ci/syntax.yml runs 60-second change fuzz and 3,600-second nightly Linux fuzz; it is not installed as a hosted workflow.

`iac_syntax::parse(&[u8])` returns positioned AST documents and a lossless CST only on success. Failures return diagnostics and no usable tree. Positions use one-based Unicode-scalar columns and BOM-excluded UTF-8 byte offsets, with CR/LF/CRLF handling. Collection source order, scalar styles, comments, blank lines and trivia ownership are retained. This supplies formatting data; a formatter is a later component.

The scanner supports compact flow pairs and nested flow state through documented local corrections (vendor/yaml-rust2/PATCHES.md). Anchors, aliases, tags, merge keys and decoded duplicate keys produce positioned diagnostics. Recoverable errors preceding a fatal raw-byte/control/bidi error are retained. Limits cover file bytes, documents, collection nesting, AST nodes, decoded scalars, keys, collection items and shared fuel. The scanner receives an iterator that charges actual UTF-8 bytes; nodes charge the same sticky counter. CST work is precharged as bounded passes. Fuel is not a CPU instruction counter.

`surface_scalar::coerce` supplies the YF-SYN-10 scalar boundary: null/type mismatches reject with PLG-3106, finite numeric amounts retain their source text, and the core validates/normalizes the resulting amount string. The parser never converts decimal text through a binary float. Resource-field selection, the C3 schema pipeline and scenario-to-IR compilation remain later integration work.

Tests include 228 accepted and 177 rejected byte-distinct corpus files, exact rejection code/line/column assertions, boundary and boundary+1 cases, deep malformed collections, 10,000 random inputs up to 64 KiB, raw-error ordering, lossless CST/trivia checks and scalar/core conversion. tests/TRACE.yaml links all 17 syntax requirements to named tests; links are scoped evidence, not certification of later C3 or IR acceptance.

The deterministic mutation fuzz harness uses 410 seeds and an independent five-second parser watchdog. Windows tooling monitors working-set peaks every 100 ms and enforces campaign timeout; this is sampled memory supervision, not a Windows Job hard allocation cap. Linux tooling uses a 256 MiB address-space cap and external timeout. This campaign is not coverage-guided fuzzing. Final executed results are recorded in evidence/ and ../tracking/WBS-41-ACCEPTANCE.md.


## Loader (WBS 4.2)

`crates/iac-loader` adds deterministic discovery/includes, handle-verified filesystem containment, reference expansion and input hashing. See its README and tracking/WBS-42-ACCEPTANCE.md for scope and results. The workspace checker now runs both syntax and loader suites. Historical tracking/iac-evidence/source-manifest.json describes the 4.1 checkpoint; the later loader snapshot is recorded separately.


## Envelope and surface schema (WBS 4.3)

`crates/iac-model` validates envelopes, schema-directed surface values, hints and explicit references using embedded core schemas and pure IR validators. It accepts Loader output and supplied pack documents. See its README and ../tracking/WBS-43-ACCEPTANCE.md. The checker runs all three crates and trace maps. Pack loading, final merge, rule compilation and FEP dispatch are provided by the protocol package. Current source hashes are in tracking/iac-evidence/model-source-manifest.json; earlier manifests retain their historical checkpoint meaning.

## Packs and presets (WBS 4.4)

`crates/iac-packs` embeds six version1 packs and seven init presets, validates seals/releases at build time, resolves ordered dependencies, checks locks, and returns list/show/eject/init plans. `prepare` retains source layers and pack inputs for the subsequent merge engine. Loader now reads the optional lock using its secure cache. See ../tracking/WBS-44-ACCEPTANCE.md; full IR compilation and FEP method routing are implemented in iac-protocol. The checker covers all four crates and trace maps. Historical source manifests remain checkpoint records; current pack-stage evidence uses the packs-* prefix.

## Merge engine (WBS 4.5)

`crates/iac-merge` folds prepared pack/project/Blueprint contributions, preserves value origins, applies ordered --set overrides, derives the single default Domain and checks the final resource schema/references. All seven presets and six pack probes now resolve through this stage. Explicit core defaults remain core-owned. The 4.6 compiler now supplies rules shorthand through stage4c; full FEP/IR assembly is implemented in iac-protocol. Current verification is recorded in ../tracking/WBS-45-ACCEPTANCE.md and tracking/iac-evidence/merge-*.

## Rules shorthand compiler (WBS 4.6)

`crates/iac-rules` implements deterministic rule validation and expansion into tracked Blueprint, Policy, Check, BriefTemplate, Shield and Watch effects. `Compiler` plugs into merge stage4c before run overrides and final validation. Generated resource collisions follow ordinary overlays; exact rule/item origins and explicit origins within opaque Check schemas survive normalization. Reference-only effects permit forward references to later generated resources. Loader checks context files while the compiler preserves URI text and performs no I/O. See the crate README and ../tracking/WBS-46-ACCEPTANCE.md. Windows stable/MSRV each pass 210 tests, Linux passes 211; both final 60-second fuzz campaigns pass. 4.7 now supplies template validation and reference rendering; diagnostic presentation and FEP/full IR assembly are implemented; actual runtime/host qualification remains a distinct verification scope.


## Brief templates (WBS 4.7)

The model validates closed template grammar, source positions, template/instance forms and effective instance values after merge. The iac-tools reference renderer implements canonical output without template I/O and is exercised by 66 shared literal vectors under Implement/conformance/core/brief/render. Thirteen scoped BRF links, supervised fuzz runners and inactive CI steps are included. Windows stable/MSRV each pass 228 tests and Linux passes 229; both-platform Brief/syntax 60-second fuzz passes. See ../tracking/WBS-47-ACCEPTANCE.md. Core runtime brief_file handling, full FEP/IR assembly and runtime renderer parity remain separate gates.



## Current entry points

Use ../docs/user/yaml.md for current authoring and ../docs/reference/cli-and-schema.md for the source-derived CLI reference. Historical stage test counts above describe their checkpoint only. The compiler preserves explicit no-default-domain semantics through the authoring-only `default_domain: null` marker; core IR never contains null for this field. Latest edits and deferred verification are listed in ../tracking/WBS-SOURCE-ONLY-FRONTENDS-DOCS.md.
