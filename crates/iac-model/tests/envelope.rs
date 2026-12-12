use iac_model::{Layer, SourceDocument, validate_documents};
fn doc(file: &str, source: &str) -> SourceDocument {
    let parsed = iac_syntax::parse(source.as_bytes());
    assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
    SourceDocument {
        file: file.into(),
        node: parsed.documents.into_iter().next().unwrap(),
        layer: Layer::Project,
    }
}
fn project() -> SourceDocument {
    doc(
        "plugness.yaml",
        "apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: sample}\nspec: {domains: [default], classes: {worker: {model: model, max_turns: 10}}}\n",
    )
}
fn blueprint(file: &str, name: &str) -> SourceDocument {
    doc(
        file,
        &format!(
            "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {{name: {name}}}\nspec: {{instructions: task, tools: [Read]}}\n"
        ),
    )
}
fn contains(documents: &[SourceDocument], code: &str) -> bool {
    validate_documents(documents)
        .diagnostics
        .iter()
        .any(|e| e.code == code)
}
#[test]
fn yf_env_01_02_envelope_required_closed_keys_and_key_positions() {
    let broken = doc(
        "broken.yaml",
        "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetdata: {name: demo}\nspec: {}\n",
    );
    let result = validate_documents(&[project(), broken]);
    assert!(result.resources.is_empty());
    let typo = result
        .diagnostics
        .iter()
        .find(|e| e.code == "PLG-3104")
        .unwrap();
    assert_eq!((typo.position.line, typo.position.column), (3, 1));
    assert_eq!(typo.hint.as_deref(), Some("did you mean \"metadata\"?"));
    assert!(
        result
            .diagnostics
            .iter()
            .any(|e| e.code == "PLG-3101" && e.position.line == 1)
    );
    assert!(contains(
        &[
            project(),
            doc(
                "x.yaml",
                "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: demo}\nspec: []"
            )
        ],
        "PLG-3106"
    ));
}
#[test]
fn yf_env_03_04_versions_exact_kinds_and_suggestions() {
    for (kind, version, code) in [
        ("Blueprint", "plugness/v9", "PLG-3102"),
        ("Blueprnt", "plugness/v1alpha1", "PLG-3103"),
        ("''", "plugness/v1alpha1", "PLG-3103"),
    ] {
        let bad = doc(
            "x.yaml",
            &format!("apiVersion: {version}\nkind: {kind}\nmetadata: {{name: x}}\nspec: {{}}"),
        );
        assert!(contains(&[project(), bad], code));
    }
    let bad = doc(
        "x.yaml",
        "apiVersion: plugness/v1alpha1\nkind: Blueprnt\nmetadata: {name: x}\nspec: {}",
    );
    let r = validate_documents(&[project(), bad]);
    assert_eq!(
        r.diagnostics
            .iter()
            .find(|e| e.code == "PLG-3103")
            .unwrap()
            .hint
            .as_deref(),
        Some("did you mean \"Blueprint\"?")
    );
}
#[test]
fn yf_env_05_06_unicode_description_and_name_boundaries() {
    for (description, valid) in [
        ("한".repeat(512), true),
        ("한".repeat(513), false),
        (String::new(), false),
    ] {
        let bp = doc(
            "x.yaml",
            &format!(
                "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {{name: demo, description: '{description}'}}\nspec: {{instructions: task, tools: [Read]}}"
            ),
        );
        let r = validate_documents(&[project(), bp]);
        assert_eq!(r.is_valid(), valid, "{:?}", r.diagnostics);
        if valid {
            assert!(
                r.resources
                    .iter()
                    .find(|r| r.kind == "Blueprint")
                    .unwrap()
                    .spec
                    .get("description")
                    .is_none()
            );
        }
    }
    for name in ["-x".to_string(), "x".repeat(65), "pack-defaults".into()] {
        assert!(contains(
            &[project(), blueprint("x.yaml", &name)],
            "PLG-3108"
        ));
    }
    assert!(validate_documents(&[project(), blueprint("x.yaml", &"x".repeat(64))]).is_valid());
}
// verifies: YF-ENV-07
#[test]
fn yf_env_07_project_exactly_once_only_in_entry() {
    assert!(contains(&[blueprint("x.yaml", "x")], "PLG-3114"));
    assert!(contains(&[project(), project()], "PLG-3114"));
    let mut outside = project();
    outside.file = "included.yaml".into();
    assert!(contains(&[outside], "PLG-3114"));
}
#[test]
fn yf_env_08_duplicates_distinguish_files_and_pack_layers() {
    assert!(contains(
        &[
            project(),
            blueprint("x.yaml", "x"),
            blueprint("x.yaml", "x")
        ],
        "PLG-3109"
    ));
    assert!(contains(
        &[
            project(),
            blueprint("x.yaml", "x"),
            blueprint("y.yaml", "x")
        ],
        "PLG-4002"
    ));
    let mut packed = blueprint("pack.yaml", "x");
    packed.layer = Layer::Pack("test@1".into());
    let result = validate_documents(&[project(), packed, blueprint("x.yaml", "x")]);
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|e| matches!(e.code, "PLG-3109" | "PLG-4002")),
        "{:?}",
        result.diagnostics
    );
}
#[test]
fn yf_env_12_all_documents_report_and_no_default_references_are_injected() {
    let mut bad = blueprint("one.yaml", "one");
    if let iac_syntax::Value::Mapping(root) = &mut bad.node.value {
        let spec = root
            .iter_mut()
            .find(|(k, _)| iac_model::scalar_text(k) == Some("spec"))
            .unwrap();
        spec.1 = iac_syntax::parse(b"{instructions: task, toools: [Read]}")
            .documents
            .remove(0);
    }
    let mut second = bad.clone();
    second.file = "two.yaml".into();
    let r = validate_documents(&[project(), bad, second]);
    assert!(
        r.diagnostics
            .iter()
            .any(|e| e.file == "one.yaml" && e.code == "PLG-3104")
    );
    assert!(
        r.diagnostics
            .iter()
            .any(|e| e.file == "two.yaml" && e.code == "PLG-3104")
    );
    let r = validate_documents(&[project(), blueprint("x.yaml", "x")]);
    assert!(r.is_valid(), "{:?}", r.diagnostics);
    assert!(
        r.resources
            .iter()
            .find(|r| r.kind == "Blueprint")
            .unwrap()
            .spec
            .get("shield")
            .is_none()
    );
}
#[test]
fn yf_env_20_embedded_schema_release_matches_core_and_handshake() {
    assert_eq!(
        iac_model::assets::IR_VERSION,
        plugness_types::parameters::defaults::IR_VERSION
    );
    assert!(iac_model::assets::verify_handshake_ir_version(
        iac_model::assets::IR_VERSION
    ));
    assert!(!iac_model::assets::verify_handshake_ir_version("other"));
    let core_manifest = include_str!("../../../Cargo.toml");
    let package = core_manifest
        .split("[workspace.package]")
        .nth(1)
        .unwrap()
        .split('[')
        .next()
        .unwrap();
    assert!(
        package
            .lines()
            .any(|line| line.trim()
                == format!("version = \"{}\"", iac_model::assets::SCHEMA_VERSION))
    );
    for kind in iac_model::KINDS {
        assert_eq!(
            iac_model::assets::schema(kind).unwrap(),
            &plugness_ir::schema::schema_document(kind).unwrap(),
            "{kind}"
        );
    }
    assert!(iac_model::assets::explain().contains(iac_model::assets::SCHEMA_VERSION));
    assert!(
        iac_model::assets::build_metadata()["version"]
            .as_str()
            .unwrap()
            .contains("+core-schema.")
    );
}
