use iac_loader::{
    Context,
    references::{ENV_HINT, resolve_document, validate_pattern_value, validate_secret_ref},
};
use iac_syntax::{Node, Value};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

#[test]
fn yf_env_17_inline_opaque_payloads_never_expand_file_uris_or_surface_operators() {
    let fixture = Fixture::new();
    for source in [
        "kind: Check\nspec:\n  schema: {properties: {value: {$append: [file://missing.txt]}}}\n",
        "kind: Connector\nspec:\n  tools:\n    - input: {value: file://missing.txt, $prepend: [x]}\n      body: {value: file://missing.txt, $append: [y]}\n",
        "kind: Connector\nspec:\n  tools:\n    - body: file://missing.txt\n",
    ] {
        let expected = iac_syntax::parse(source.as_bytes()).documents.remove(0);
        assert_eq!(fixture.resolve(source).unwrap(), expected);
    }
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/reference-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    fn resolve(&self, source: &str) -> Result<Node, iac_loader::LoadError> {
        let mut parsed = iac_syntax::parse(source.as_bytes());
        assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
        let mut context = Context::new(&self.0).unwrap();
        context.source = parsed.source;
        let mut node = parsed.documents.remove(0);
        resolve_document(&mut node, &mut context)?;
        Ok(node)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn field<'a>(node: &'a Node, name: &str) -> &'a Node {
    let Value::Mapping(entries) = &node.value else {
        panic!()
    };
    entries
        .iter()
        .find_map(|(k, v)| matches!(&k.value,Value::Scalar(s) if s.text==name).then_some(v))
        .unwrap()
}
fn text(node: &Node) -> &str {
    let Value::Scalar(s) = &node.value else {
        panic!()
    };
    &s.text
}

#[test]
fn yf_ldr_15_text_bom_newlines_and_literal_blocks() {
    let f = Fixture::new();
    f.put("docs/a.md", b"\xef\xbb\xbfone\r\ntwo\rthree\n");
    for value in [
        "file://docs/a.md",
        "'file://docs/a.md'",
        "\"file://docs/a.md\"",
    ] {
        let source = format!("kind: Blueprint\nspec:\n  instructions: {value}\n");
        let node = f.resolve(&source).unwrap();
        assert_eq!(
            text(field(field(&node, "spec"), "instructions")),
            "one\ntwo\nthree\n"
        );
    }
    let node = f
        .resolve("kind: Blueprint\nspec:\n  instructions: |-\n    file://missing\n")
        .unwrap();
    assert_eq!(
        text(field(field(&node, "spec"), "instructions")),
        "file://missing"
    );
}

#[test]
fn yf_ldr_15_multiline_quoted_references_are_literal() {
    let f = Fixture::new();
    for value in [
        "'file://missing\n    continuation'",
        "\"file://missing\n    continuation\"",
        "file://missing\n    continuation",
    ] {
        let node = f
            .resolve(&format!("kind: Brief\nspec:\n  template: {value}\n"))
            .unwrap();
        assert_eq!(
            text(field(field(&node, "spec"), "template")),
            "file://missing continuation"
        );
    }
}

#[test]
fn yf_ldr_15_mapping_references_and_failures() {
    let f = Fixture::new();
    f.put("schema.json", b"{\"type\": \"object\"}");
    f.put("pricing.yaml", b"model: {input_usd_per_million: '2.00'}");
    for (kind, key, path) in [
        ("Check", "schema", "schema.json"),
        ("Budget", "pricing", "pricing.yaml"),
    ] {
        let node = f
            .resolve(&format!("kind: {kind}\nspec:\n  {key}: file://{path}\n"))
            .unwrap();
        assert!(matches!(
            field(field(&node, "spec"), key).value,
            Value::Mapping(_)
        ));
    }
    f.put("array.yaml", b"[a,b]");
    assert_eq!(
        f.resolve("kind: Check\nspec: {schema: 'file://array.yaml'}")
            .unwrap_err()
            .code,
        "PLG-2008"
    );
    f.put("bad.md", [0xff]);
    assert_eq!(
        f.resolve("kind: Brief\nspec: {template: 'file://bad.md'}")
            .unwrap_err()
            .code,
        "PLG-2007"
    );
    assert_eq!(
        f.resolve("kind: Brief\nspec: {template: 'file://missing'}")
            .unwrap_err()
            .code,
        "PLG-1004"
    );
    assert_eq!(
        f.resolve("kind: Blueprint\nspec: {description: 'file://schema.json'}")
            .unwrap_err()
            .code,
        "PLG-3107"
    );
}

#[test]
fn yf_ldr_15_text_exact_and_over_limit() {
    let f = Fixture::new();
    f.put("exact.md", vec![b'x'; 65_536]);
    f.put("large.md", vec![b'x'; 65_537]);
    assert!(
        f.resolve("kind: Brief\nspec: {template: 'file://exact.md'}")
            .is_ok()
    );
    assert_eq!(
        f.resolve("kind: Brief\nspec: {template: 'file://large.md'}")
            .unwrap_err()
            .code,
        "PLG-1005"
    );
}

#[test]
fn yf_ldr_17_data_reference_checks_readability_without_expansion() {
    let f = Fixture::new();
    f.put("data.bin", [0xff, 0x00]);
    for kind in ["Project", "Blueprint"] {
        let source = format!(
            "kind: {kind}\nspec:\n  rules:\n    - apply:\n        context:\n          references: [file://data.bin]\n"
        );
        let node = f.resolve(&source).unwrap();
        let Value::Sequence(rules) = &field(field(&node, "spec"), "rules").value else {
            panic!()
        };
        let Value::Sequence(references) =
            &field(field(field(&rules[0], "apply"), "context"), "references").value
        else {
            panic!()
        };
        assert_eq!(text(&references[0]), "file://data.bin");
        assert_eq!(
            f.resolve(&source.replace("data.bin", "missing.bin"))
                .unwrap_err()
                .code,
            "PLG-1004"
        );
    }
}

#[test]
fn yf_ldr_14_typed_fields_reject_env_but_free_text_is_literal() {
    for kind in ["Name", "ProjectPath", "Url", "HostPattern", "Duration"] {
        let error = validate_pattern_value(kind, "${HOME}", "spec.test").unwrap_err();
        assert_eq!(error.code, "PLG-3107");
        assert_eq!(error.hint.as_deref(), Some(ENV_HINT));
    }
    assert!(validate_pattern_value("string", "${HOME}", "spec.instructions").is_ok());
    let f = Fixture::new();
    for notify in ["file", "webhook"] {
        let error = f.resolve(&format!("kind: Project\nspec: {{approvals: {{notify: {notify}, notify_target: '${{TARGET}}'}}}}" )).unwrap_err();
        assert_eq!(error.code, "PLG-3107");
        assert_eq!(error.hint.as_deref(), Some(ENV_HINT));
    }
    let error = f
        .resolve("kind: Connector\nspec: {type: http, base_url: '${API}'}")
        .unwrap_err();
    assert_eq!(error.code, "PLG-3107");
    assert_eq!(error.hint.as_deref(), Some(ENV_HINT));
    let node = f
        .resolve("kind: Blueprint\nspec: {instructions: '${HOME} secret://A B'}")
        .unwrap();
    assert_eq!(
        text(field(field(&node, "spec"), "instructions")),
        "${HOME} secret://A B"
    );
}

#[test]
fn yf_ldr_18_secret_references_remain_opaque_and_validate_at_typed_fields() {
    let f = Fixture::new();
    let node = f
        .resolve("kind: Connector\nspec: {type: sql, target: 'secret://orders-db-url'}")
        .unwrap();
    assert_eq!(
        text(field(field(&node, "spec"), "target")),
        "secret://orders-db-url"
    );
    for value in [
        "secret://A B",
        "secret://",
        "secret://_name",
        "not-a-secret-ref",
    ] {
        let error = validate_secret_ref(value, "spec.target").unwrap_err();
        assert_eq!(error.code, "PLG-3107");
        assert!(!error.message.contains(value));
    }
    assert_eq!(
        f.resolve("kind: Connector\nspec: {type: sql, target: 'secret://A B'}")
            .unwrap_err()
            .code,
        "PLG-3107"
    );
    assert_eq!(
        f.resolve("kind: Blueprint\nspec: {secrets: {connector: ['secret://A B']}}")
            .unwrap_err()
            .code,
        "PLG-3107"
    );
    assert!(validate_secret_ref(&format!("secret://{}", "a".repeat(64)), "spec.target").is_ok());
    assert!(validate_secret_ref(&format!("secret://{}", "a".repeat(65)), "spec.target").is_err());
}
#[test]
fn yf_rul_10_block_style_data_reference_still_checks_readability() {
    let fixture = Fixture::new();
    let text = "kind: Blueprint\nspec:\n  rules:\n    - id: refs\n      when: before_assignment\n      apply:\n        context:\n          references:\n            - |-\n              file://docs/ref.md\n";
    assert_eq!(fixture.resolve(text).unwrap_err().code, "PLG-1004");
    fixture.put("docs/ref.md", [0xff, 0xfe, 0x00]);
    let node = fixture.resolve(text).unwrap();
    assert_eq!(node, iac_syntax::parse(text.as_bytes()).documents.remove(0));
    // A data reference opens only for existence/readability: arbitrary raw content
    // remains unparsed and the URI is unchanged, unlike instructions/template expansion.
}
#[test]
fn yf_rul_10_data_reference_list_operations_keep_same_boundary() {
    let fixture = Fixture::new();
    fixture.put("data.bin", [0xff, 0x00]);
    for source in [
        "kind: Blueprint\nspec: {rules: {$append: [{apply: {context: {references: [file://data.bin]}}}]}}",
        "kind: Project\nspec: {rules: [{apply: {context: {references: {$prepend: [file://data.bin]}}}}]}",
    ] {
        assert_eq!(
            fixture.resolve(source).unwrap(),
            iac_syntax::parse(source.as_bytes()).documents.remove(0)
        );
        assert_eq!(
            fixture
                .resolve(&source.replace("data.bin", "missing.bin"))
                .unwrap_err()
                .code,
            "PLG-1004"
        );
    }
}
