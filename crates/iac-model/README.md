# iac-model — WBS 4.3

Pure positioned envelope and surface-schema validation, backed by one embedded core schema release and the pure core constraint engine. No runtime filesystem, environment, network, migration, pack loading or default-resource insertion occurs here.

`validate_project(&LoadedProject)` validates project-layer documents. `validate_documents(&[SourceDocument])` also accepts explicitly supplied `Layer::Pack` documents. A report returns usable resources only when diagnostics are empty. Envelope/schema errors are collected across documents; reference resolution runs only after schemas pass, avoiding spurious missing-target errors for invalid resources. `references::validate_selector_domain` is reusable by the later protocol layer.

The model validates envelope closure, exact version/kinds, names/descriptions, Project placement and duplicate definitions. `Resource.spec` retains surface control fields/operators for later packs/merge/rules; metadata.description is not a serialized resource field, while the original source AST is retained for diagnostics/tooling. Default pack fragments suppress only top-level required fields; supplied nested objects still require their own fields.

Surface conversion expands Domain strings/default paths, source-lexeme amounts, multi-key conditions in fixed order and scalar path.globs. Ordinary arrays retain core bounds/uniqueness. Append/prepend operands validate their item contracts but preserve authored deltas: final length and merge-dependent duplicate handling belong to 4.5; a temporary core validation view deduplicates set operands. Opaque Check.schema and Connector tool input/body JSON is never interpreted as operations or nested file references. Loader recognition was corrected for the same boundary.

Hints use bounded optimal-string-alignment distance with NFC/simple lowercase/hyphen normalization, specified threshold and tie-breaks. Tests compare against an independent full-matrix oracle for 16,129 pairs, and exercise a 64KiB unknown input. Spec validation reuses core patterns/Regex dialect, conditionals and cross-field rules, mapping failures back to original keys/values, operation elements and parent mappings.

Pack reference syntax and rules structure are validated here. Pack catalog/version/scope resolution is 4.4; rule target/phase/effect compilation and global rule identities are 4.6. Named references only inspect authored fields and supplied pack candidates. Core-created defaults are deliberately not resolved here. Domain overlap remains core-owned.

assets::build_metadata/explain expose the embedded release/IR version; tests compare all15 embedded schemas to core exports and check handshake-version compatibility. Actual FEP handshake/explain routing is 4.11. Future IR assembly/merge is not provided by this crate.

Run `node Implement/plugness-iac/tools/check.mjs` from the repository root. Build/run the model_fuzz example and tools/fuzz-model.ps1 (Windows) or tools/fuzz-model-linux.sh (Linux) for a 60second deterministic structured campaign; the scripts include campaign/memory supervision in addition to the independent5second input watchdog. Evidence: tracking/WBS-43-ACCEPTANCE.md and plugness-iac/evidence/model-*.
