# M1 shared scenarios

VERSION pins the YAML-side corpus at version 1. The first three Annex F scenarios have literal YAML sources, reviewed raw `{kind,name,spec}` snapshots and empty expected diagnostics. Source origins are checked separately because they are provenance, not configuration equality. `iac-rules/tests/m1_conformance.rs` checks full snapshots and independently authored Annex F semantics after core normalization. The snapshot candidate generator is explicit developer tooling, never run by tests.

`tools/check-m1-conformance.mjs [frontend-binary]` executes the real JSON-RPC binary, compares all three snapshots, then compiles 200 two-Blueprint projects twice with different selectors. It records canonical resource hashes for Windows/Linux comparison. Host execution and ontology parity are later milestone gates.

Safety denial fixtures remain in `scenarios/{readonly-write-denied,net-closed-web-on-rejected,shield-basic-secret-blocked}` and are executed through the actual core PolicySet, ceiling and Shield primitives by `iac-packs/tests/content.rs`.
