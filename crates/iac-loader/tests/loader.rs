use iac_loader::{detect, load, locate};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/loader-tests");
        fs::create_dir_all(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let root = root.join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fn entry(&self, include: &str) {
        self.write("plugness.yaml", format!("apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {{name: test}}\nspec: {{include: {include}}}\n"));
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn resource(kind: &str) -> String {
    format!("apiVersion: plugness/v1alpha1\nkind: {kind}\nmetadata: {{name: test}}\nspec: {{}}\n")
}
fn error(project: &Project) -> String {
    match load(&project.0) {
        Ok(_) => panic!("project unexpectedly loaded"),
        Err(e) => e.code.into(),
    }
}

#[test]
fn yf_ldr_01_locate_uses_nearest_exact_entry_name() {
    let project = Project::new();
    project.entry("[]");
    project.write("nested/plugness.yml", b"ignored");
    fs::create_dir_all(project.0.join("nested/deep")).unwrap();
    assert_eq!(locate(&project.0.join("nested/deep")).unwrap(), project.0);
    project.write("nested/plugness.yaml", b"not parsed by locate");
    assert_eq!(
        locate(&project.0.join("nested/deep")).unwrap(),
        project.0.join("nested")
    );
}

#[test]
fn yf_ldr_02_detect_does_not_search_upward_or_parse() {
    let project = Project::new();
    assert_eq!(detect(&project.0), None);
    project.write("plugness.yml", b"kind: Project");
    assert_eq!(detect(&project.0), None);
    project.write("plugness.yaml", b"[malformed");
    assert_eq!(detect(&project.0), Some("plugness.yaml"));
    fs::create_dir(project.0.join("child")).unwrap();
    assert_eq!(detect(&project.0.join("child")), None);
}

#[test]
fn yf_ldr_03_07_groups_are_global_utf16_sorted_and_documents_keep_order() {
    let project = Project::new();
    project.entry("[z-extra.yaml, a-extra/]");
    project.write(".plugness/policies/z.yaml", resource("Policy"));
    project.write(".plugness/blueprints/z.yaml", resource("Blueprint"));
    project.write(".plugness/policies/\u{e000}.yaml", resource("Policy"));
    project.write(".plugness/policies/\u{10000}.yaml", resource("Policy"));
    project.write("z-extra.yaml", resource("Check"));
    project.write("a-extra/b.yaml", resource("Check"));
    project.write(
        "a-extra/a.yaml",
        format!("{}---\n{}", resource("Check"), resource("Brief")),
    );
    project.write("plugness_ext/z-ext/extension.yaml", resource("Extension"));
    project.write("plugness_ext/a-ext/extension.yaml", resource("Extension"));
    let loaded = load(&project.0).unwrap();
    assert_eq!(
        loaded.read_order,
        [
            "plugness.yaml",
            ".plugness/blueprints/z.yaml",
            ".plugness/policies/z.yaml",
            ".plugness/policies/\u{10000}.yaml",
            ".plugness/policies/\u{e000}.yaml",
            "a-extra/a.yaml",
            "a-extra/b.yaml",
            "z-extra.yaml",
            "plugness_ext/a-ext/extension.yaml",
            "plugness_ext/z-ext/extension.yaml"
        ]
    );
    let documents: Vec<_> = loaded
        .documents
        .iter()
        .filter(|d| d.path == "a-extra/a.yaml")
        .map(|d| d.document_index)
        .collect();
    assert_eq!(documents, [1, 2]);
}

#[test]
fn yf_ldr_03_rejects_other_extensions_and_nested_kind_directories() {
    for path in [
        ".plugness/policies/a.yml",
        ".plugness/policies/a.json",
        ".plugness/policies/nested/a.yaml",
    ] {
        let project = Project::new();
        project.entry("[]");
        project.write(path, resource("Policy"));
        assert_eq!(error(&project), "PLG-1007", "{path}");
    }
}

#[test]
fn yf_ldr_04_extensions_are_immediate_valid_named_declarations_only() {
    let project = Project::new();
    project.entry("[]");
    project.write("plugness_ext/code-only/src/main.rs", b"not yaml");
    project.write(
        "plugness_ext/declared/extension.yaml",
        resource("Extension"),
    );
    let loaded = load(&project.0).unwrap();
    assert_eq!(
        loaded.read_order,
        ["plugness.yaml", "plugness_ext/declared/extension.yaml"]
    );
    fs::create_dir(project.0.join("plugness_ext/Bad Name")).unwrap();
    assert_eq!(error(&project), "PLG-1007");
}

#[test]
fn yf_ldr_05_include_is_nontransitive_deduplicated_and_missing_is_explicit() {
    let project = Project::new();
    project.entry("[extra.yaml, extra.yaml, .plugness/policies/a.yaml]");
    project.write(".plugness/policies/a.yaml", resource("Policy"));
    project.write(
        "extra.yaml",
        "kind: Project\nspec: {include: [missing.yaml]}\n",
    );
    assert_eq!(
        load(&project.0).unwrap().read_order,
        ["plugness.yaml", ".plugness/policies/a.yaml", "extra.yaml"]
    );
    project.entry("[missing.yaml]");
    assert_eq!(error(&project), "PLG-1301");
    project.entry("['*.yaml']");
    assert_eq!(error(&project), "PLG-1007");
}

#[test]
fn yf_ldr_05_include_entry_limit_is_exact() {
    let project = Project::new();
    project.write("extra.yaml", resource("Check"));
    project.entry(&format!("[{}]", vec!["extra.yaml"; 1024].join(",")));
    assert_eq!(load(&project.0).unwrap().inputs.len(), 2);
    project.entry(&format!("[{}]", vec!["extra.yaml"; 1025].join(",")));
    assert_eq!(error(&project), "PLG-2006");
}

#[test]
fn yf_ldr_06_unreferenced_tree_is_never_opened() {
    let project = Project::new();
    project.entry("[]");
    project.write("notes/broken.yaml", b"\xff\0[broken");
    project.write("notes/secret.txt", vec![0u8; 1_048_577]);
    let loaded = load(&project.0).unwrap();
    assert_eq!(loaded.read_order, ["plugness.yaml"]);
    assert_eq!(loaded.inputs.len(), 1);
}

#[test]
fn yf_ldr_08_empty_documents_skip_but_explicit_null_and_scalar_reject() {
    let project = Project::new();
    project.write(
        "plugness.yaml",
        format!(
            "---\n# empty\n---\n{}---\n# trailing\n",
            resource("Project")
        ),
    );
    let loaded = load(&project.0).unwrap();
    assert_eq!(loaded.documents.len(), 1);
    assert_eq!(loaded.documents[0].document_index, 2);
    for value in ["null", "~", "5", "[]", "''"] {
        project.write("plugness.yaml", format!("---\n{value}\n"));
        assert_eq!(error(&project), "PLG-2008", "{value}");
    }
}

#[test]
fn yf_ldr_12_unicode_nfc_and_full_casefold_collisions_are_portable() {
    for pair in [("é.yaml", "e\u{301}.yaml"), ("straße.yaml", "strasse.yaml")] {
        let project = Project::new();
        project.entry(&format!("['{}','{}']", pair.0, pair.1));
        project.write(pair.0, resource("Check"));
        project.write(pair.1, resource("Check"));
        assert_eq!(error(&project), "PLG-1007", "{pair:?}");
    }
}

#[test]
fn yf_ldr_12_ancestor_path_collisions_reject_even_distinct_leaf_names() {
    for (first, second) in [("é/a.yaml", "e\u{301}/b.yaml"), ("A/a.yaml", "a/b.yaml")] {
        let project = Project::new();
        project.entry(&format!("['{first}', '{second}']"));
        project.write(first, resource("Check"));
        project.write(second, resource("Check"));
        assert_eq!(error(&project), "PLG-1007");
    }
}

#[test]
fn yf_ldr_03_missing_include_load_phase_precedes_kind_syntax() {
    let project = Project::new();
    project.entry("[missing.yaml]");
    project.write(".plugness/policies/broken.yaml", b"[broken");
    assert_eq!(error(&project), "PLG-1301");
}

#[test]
fn yf_ldr_07_syntax_errors_collect_across_files_in_read_order() {
    let project = Project::new();
    project.entry("[]");
    project.write(
        ".plugness/policies/a.yaml",
        b"a: &x 1\nb: *x\nc: *x\nd: [\n",
    );
    project.write(".plugness/policies/b.yaml", b"a: &x 1\nb: *x\nc: *x\n");
    let error = load(&project.0).unwrap_err();
    let errors: Vec<_> = std::iter::once(&error)
        .chain(error.related.iter())
        .collect();
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        [
            "PLG-2002", "PLG-2002", "PLG-2002", "PLG-2005", "PLG-2002", "PLG-2002", "PLG-2002"
        ]
    );
    assert!(
        errors[..4]
            .iter()
            .all(|e| e.path == ".plugness/policies/a.yaml")
    );
    assert!(
        errors[4..]
            .iter()
            .all(|e| e.path == ".plugness/policies/b.yaml")
    );
    assert_eq!(errors[0].position.as_ref().unwrap().line, 1);
    assert_eq!(errors[1].position.as_ref().unwrap().line, 2);
    assert_eq!(errors[2].position.as_ref().unwrap().line, 3);
}

#[test]
fn yf_ldr_07_invalid_entry_still_collects_kind_file_diagnostics() {
    let project = Project::new();
    project.write("plugness.yaml", b"[broken");
    project.write(".plugness/checks/a.yaml", b"a: *missing");
    let error = load(&project.0).unwrap_err();
    assert_eq!(
        (error.code, error.path.as_str()),
        ("PLG-2005", "plugness.yaml")
    );
    assert_eq!(error.related.len(), 1);
    assert_eq!(
        (error.related[0].code, error.related[0].path.as_str()),
        ("PLG-2002", ".plugness/checks/a.yaml")
    );
}

#[test]
fn yf_ldr_16_file_and_project_bytes_exact_and_plus_one() {
    let project = Project::new();
    let max = 1_048_576;
    let entry = "kind: Project\nspec: {include: [extra/]}\n#";
    let mut bytes = entry.as_bytes().to_vec();
    bytes.resize(max, b'x');
    project.write("plugness.yaml", &bytes);
    let mut extra = b"{}\n#".to_vec();
    extra.resize(max, b'x');
    for n in 0..15 {
        project.write(&format!("extra/{n:02}.yaml"), &extra);
    }
    assert_eq!(load(&project.0).unwrap().inputs.len(), 16);
    project.write("extra/15.yaml", b"x: 1");
    assert_eq!(error(&project), "PLG-1005");
    fs::remove_file(project.0.join("extra/15.yaml")).unwrap();
    bytes.push(b'x');
    project.write("plugness.yaml", bytes);
    assert_eq!(error(&project), "PLG-1005");
}

#[test]
fn yf_ldr_16_file_count_exact_and_plus_one() {
    let project = Project::new();
    project.entry("[extra/]");
    for n in 0..1023 {
        project.write(&format!("extra/{n:04}.yaml"), b"{}");
    }
    assert_eq!(load(&project.0).unwrap().inputs.len(), 1024);
    project.write("extra/1023.yaml", b"{}");
    assert_eq!(error(&project), "PLG-1005");
}

#[test]
fn yf_ldr_19_inputs_are_raw_sha256_unique_and_utf16_sorted() {
    let project = Project::new();
    project.entry("[empty.yaml, empty.yaml]");
    project.write("empty.yaml", b"");
    let loaded = load(&project.0).unwrap();
    assert_eq!(loaded.inputs.len(), 2);
    assert_eq!(loaded.inputs[0].path, "empty.yaml");
    assert_eq!(
        loaded.inputs[0].sha256,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(loaded.inputs[1].path, "plugness.yaml");
}

#[test]
fn yf_ldr_19_expanded_file_hashes_raw_bytes_and_data_reference_is_excluded() {
    let project = Project::new();
    project.write("plugness.yaml", "kind: Project\nspec:\n  include: [blueprint.yaml]\n  rules:\n    - apply:\n        context:\n          references: [file://data.bin]\n");
    project.write(
        "blueprint.yaml",
        "kind: Blueprint\nspec: {instructions: file://docs/body.md}\n",
    );
    project.write("docs/body.md", b"\xef\xbb\xbfone\r\ntwo\r");
    project.write("data.bin", [0xff, 0x00]);
    let loaded = load(&project.0).unwrap();
    assert_eq!(
        loaded
            .inputs
            .iter()
            .map(|i| i.path.as_str())
            .collect::<Vec<_>>(),
        ["blueprint.yaml", "docs/body.md", "plugness.yaml"]
    );
    assert_eq!(
        loaded.inputs[1].sha256,
        "482446d76301e4b0478f33ecd5a1bf3dae7b3cb03ca581498f248c1c9d162065"
    );
    assert!(!loaded.read_order.iter().any(|p| p == "data.bin"));
    let blueprint = loaded
        .documents
        .iter()
        .find(|d| d.path == "blueprint.yaml")
        .unwrap();
    fn field<'a>(node: &'a iac_syntax::Node, name: &str) -> &'a iac_syntax::Node {
        let iac_syntax::Value::Mapping(entries) = &node.value else {
            panic!()
        };
        entries
            .iter()
            .find_map(|(k, v)| {
                matches!(&k.value, iac_syntax::Value::Scalar(s) if s.text == name).then_some(v)
            })
            .unwrap()
    }
    let iac_syntax::Value::Scalar(text) =
        &field(field(&blueprint.node, "spec"), "instructions").value
    else {
        panic!()
    };
    assert_eq!(text.text, "one\ntwo\n");
}

#[test]
fn yf_dgn_02_07_all_missing_includes_precede_syntax_diagnostics() {
    let p = Project::new();
    p.write(
        "plugness.yaml",
        "kind: Project\nspec:\n  include:\n    - missing-a.yaml\n    - missing-b.yaml\n",
    );
    p.write(".plugness/policies/broken.yaml", "[broken");
    let error = load(&p.0).unwrap_err();
    let all = std::iter::once(&error)
        .chain(error.related.iter())
        .collect::<Vec<_>>();
    assert_eq!(all.len(), 2);
    assert!(
        all.iter()
            .all(|e| e.code == "PLG-1301" && e.path == "plugness.yaml")
    );
    assert_eq!(
        (
            all[0].position.as_ref().unwrap().line,
            all[0].position.as_ref().unwrap().column
        ),
        (4, 7)
    );
    assert_eq!(
        (
            all[1].position.as_ref().unwrap().line,
            all[1].position.as_ref().unwrap().column
        ),
        (5, 7)
    );
}
#[test]
fn yf_dgn_02_07_file_references_aggregate_at_authored_values() {
    let p = Project::new();
    p.entry("[]");
    p.write(".plugness/blueprints/worker.yaml","kind: Blueprint\nmetadata: {name: worker}\nspec:\n  rules:\n    - apply:\n        context:\n          references:\n            - file://missing-a.txt\n            - file://missing-b.txt\n");
    let error = load(&p.0).unwrap_err();
    let all = std::iter::once(&error)
        .chain(error.related.iter())
        .collect::<Vec<_>>();
    assert_eq!(all.len(), 2);
    assert!(
        all.iter()
            .all(|e| e.code == "PLG-1004" && e.path == ".plugness/blueprints/worker.yaml")
    );
    assert_eq!(
        (
            all[0].position.as_ref().unwrap().line,
            all[0].position.as_ref().unwrap().column
        ),
        (8, 15)
    );
    assert_eq!(all[1].position.as_ref().unwrap().line, 9);
    p.write(
        ".plugness/blueprints/worker.yaml",
        "kind: Blueprint\nmetadata: {name: worker}\nspec:\n  instructions: file://../secret.txt\n",
    );
    let error = load(&p.0).unwrap_err();
    assert_eq!(error.code, "PLG-1002");
    assert_eq!(error.path, ".plugness/blueprints/worker.yaml");
    assert_eq!(
        (
            error.position.as_ref().unwrap().line,
            error.position.as_ref().unwrap().column
        ),
        (4, 17)
    );
}
#[test]
fn yf_dgn_02_07_nonmapping_documents_all_have_token_positions() {
    let p = Project::new();
    p.entry("[]");
    p.write(".plugness/checks/bad.yaml", "---\n[]\n---\ntext\n");
    let error = load(&p.0).unwrap_err();
    let all = std::iter::once(&error)
        .chain(error.related.iter())
        .collect::<Vec<_>>();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|e| e.code == "PLG-2008"));
    assert_eq!(all[0].position.as_ref().unwrap().line, 2);
    assert_eq!(all[1].position.as_ref().unwrap().line, 4);
}
