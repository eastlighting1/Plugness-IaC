# Frontend tool support — WBS 4.7

`brief::render` is a pure reference renderer for conformance and tool tests. It is not an FEP method and does not replace the core session renderer. It uses `iac-model::brief_template` for the closed grammar and accepts explicit required/optional declarations with JSON values. It performs no file reads, includes, evaluation or function calls from template text.

Variables, `if`, `each`, nested `this`, literal escapes and standalone section lines follow D1 section 7. Values are never rescanned or HTML-escaped. Output is normalized to LF with exactly one trailing LF. Required values are checked even when unused; absent optional interpolation is an error while absent optional sections are empty. Integer/boolean substitution is deterministic. The reference implementation limits canonical output to 8192 bytes and evaluation to one million steps so empty nested loops remain bounded; exceeding either limit returns PLG-8407.

`tests/brief_vectors.rs` reads 66 shared literal vectors from `Implement/conformance/core/brief/render`. Every vector has a template, values and exactly one byte-exact text or code/key-path error oracle; the manifest records declarations. These files can be consumed by a future core renderer test without a frontend dependency.

`examples/brief_fuzz.rs` is a deterministic twelve-family harness with a five-second independent watchdog and replay checks. Run the supervised Windows/Linux scripts under `tools/` after building. Final cross-platform and campaign evidence belongs in `Implement/tracking/WBS-47-ACCEPTANCE.md`; Windows stable/MSRV each pass 228 workspace tests, Linux passes 229, and both 60-second Brief campaigns pass.

