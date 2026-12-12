# Syntax corpus

The TSV manifest contains source path, requirement ID, expected diagnostic code,
one-based line and one-based Unicode-scalar column. A `-` code denotes accepted
input. Rejected files must produce exactly the expected diagnostic tuple and no
usable AST. Positions are computed directly from source text by generate.py,
never recorded from the parser under test.

The matrix combines YAML 1.2 scalar forms with root/block/flow contexts; block
scalar folding/chomping/indentation; collection/document constructs; and
prohibited anchors/tags/merge/duplicate keys in different structural contexts.
All nine bidi controls occur independently in key/value/comment positions.
Sources are checked byte-distinct. This is structural cross-product coverage,
not copies made distinct by renaming a key. Additional tests cover invalid UTF-8,
configured exact limits, random bytes, and parser regression/fuel cases.

`generate.py` recreates the normative files and manifest. Tests execute the
checked-in files. `syntax_fuzz` mutates these seeds deterministically and records
panic/slow-input bytes under corpus/fuzz/regress/syntax. An independent watchdog
terminates a parser that does not return within five seconds. Parent tooling
also enforces campaign timeout and memory bounds (sampled working set on
Windows, address-space cap on Linux). This is a deterministic mutation campaign, not a claim of
coverage-guided fuzzing or future loader/merge/formatter fuzz coverage.

