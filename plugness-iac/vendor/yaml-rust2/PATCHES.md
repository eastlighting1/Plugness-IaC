# Scanner-only local derivative

Source: yaml-rust2 0.13.2 from the locked Cargo registry cache, upstream
https://github.com/Ethiraric/yaml-rust2. Original MIT and Apache-2.0 license texts
are retained. Only scanner.rs and char_traits.rs are used; no high-level YAML
loader/emitter, encoding conversion or mapping hash implementation is included.

The local fork exists to correct nested implicit flow-mapping state discovered
by the restricted-parser conformance tests. Changes must be described here and
covered by iac-syntax regression tests; upstream version updates require review.
Input-byte and produced-node fuel is provided by the caller's shared budget,
not a counter reconstructed from emitted token positions.

## Local scanner corrections

- Flow collection entry saves parent explicit/implicit mapping flags and sequence
  kind. Collection exit closes only that collection's implicit pair, then restores
  its parent. A comma resets explicit pair state only inside a sequence. This fixes
  `[a: b, c: [d, {e: f}]]`, where upstream emitted the outer implicit map end at
  the inner sequence comma and lost the actual parent state.
- Synthetic implicit flow-mapping starts use the first key marker, rather than the
  scanner position after its colon, so AST/CST positions identify the source key.
- Collection starts are not buffered as possible simple keys: restricted YAML
  permits scalar keys only. The reader now sees opening tokens immediately and
  rejects logical depth 25 before arbitrary nested lookahead can reach the
  scanner's u8 flow-depth ceiling. Explicit/implicit collection keys still fail
  with PLG-2005. The reader also translates that scanner ceiling to PLG-2006 as
  a defensive fallback.

Regression coverage: iac-syntax tests `yf_syn_03_compact_flow_pairs_and_nested_collections`
and `yf_syn_15_depth_is_rejected_before_unbounded_recursion`; the complete accepted
and rejected corpus is rerun against this derivative.
`is_valid_literal_block_scalar`, an unused emitter-only helper, is omitted.
Block scalars retain the |/> indicator marker instead of shadowing it with the content marker. Fuzz iteration 1481186 exposed a UTF-8 CST slice panic from the upstream marker; saved-input and indicator-position regressions cover it.
Implicit block-mapping starts now use the first simple-key marker, not the colon marker. This preserves collection origins and preorder CST source ordering; yf_syn_12_block_mapping_begins_at_first_key_not_colon covers nested mappings.
