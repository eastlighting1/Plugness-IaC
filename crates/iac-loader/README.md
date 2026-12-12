# iac-loader — WBS 4.2

`load(root)` returns positioned documents, raw-byte SHA-256 inputs and the deterministic content-read order. `locate(start)` searches upward for the nearest exact plugness.yaml. `detect(root)` checks only that root and verifies a regular entry handle without reading/parsing its content.

Files are selected in four groups: entry, immediate kind-folder YAML files, nontransitive entry Project includes, immediate extension declarations. Each group is sorted by UTF-16 code units. Empty documents are skipped; explicit null/scalar roots fail. Selected paths are deduplicated, directory candidate sets are bounded by the project file limit, and include entries are validated before deduplication. Included directories ignore other extensions/subdirectories; kind folders reject them. No project-tree search occurs.

Portable path validation, NFC/full-casefold collision detection (including ancestor directories), and native filesystem containment are distinct checks. Links/junctions resolve component by component with 40-hop/cycle checks; linked parent segments are processed after preceding links. Windows containment uses CompareStringOrdinal, not Unicode lowercase. Linux uses case-sensitive components. File handles are checked before content reading; directory names are enumerated through verified directory handles. Unknown reparse points fail closed. Windows and Linux are supported; other platforms reject unsupported handle verification.

The four allowed field references expand through a shared bounded read cache. Text strips BOM and normalizes newlines; schema/pricing files must be single mappings. Data references are checked but not expanded or added to inputs. SecretRef and no-environment-interpolation checks use embedded core type annotations, including conditional fields. Full surface schema validation is still 4.3. Schema assets are compile-time data; no runtime schema files are opened.

`LoadError` retains primary position and ordered `related` diagnostics. Parser errors from discovered files are collected before reference expansion; an invalid entry cannot supply includes. `Context`/`SecureRoot` expose lower-level read primitives, while `load` restricts content reads to documented discovery/reference origins. Directory inspection uses metadata rather than opening ignored non-YAML files. No secret store/environment variable access occurs.

From the repository root:

    node Implement/plugness-iac/tools/check.mjs
    cargo build --offline --locked --manifest-path Implement/Cargo.toml -p iac-loader --example loader_fuzz
    pwsh -File Implement/plugness-iac/tools/fuzz-loader.ps1 -Seconds 60

Windows physical junction tests need a context that permits junction creation. Linux: `sh Implement/plugness-iac/tools/fuzz-loader-linux.sh 60`. The mutation harness calls the actual loader using 123 seeds and independent five-second watchdog. Linux caps address space at 256 MiB; Windows samples working-set peaks every100ms. These are deterministic mutation campaigns, not coverage-guided fuzzing. The CI template remains inactive under Implement.

Remaining integration: FEP detect wrapper (4.11), full C3 schema checks (4.3), pack dependency chains/bundled inputs (4.4), C7/expected-IR scenarios. Loader operations return data for those components; their acceptance is not claimed here. See tracking/WBS-42-ACCEPTANCE.md for executed evidence.
