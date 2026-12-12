use iac_model::{Layer, SourceDocument};
use serde_json::{Value, json};
use std::path::Path;
fn source(file: &str, text: &str) -> SourceDocument {
    let parsed = iac_syntax::parse(text.as_bytes());
    assert!(parsed.is_valid(), "{file}: {:?}", parsed.diagnostics);
    SourceDocument {
        file: file.into(),
        node: parsed.documents.into_iter().next().unwrap(),
        layer: Layer::Project,
    }
}
#[test]
fn yf_tst_04_positioned_model_invalid_corpus() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/yaml/invalid");
    let manifest: Vec<Value> =
        serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    for case in manifest {
        let files = case
            .get("files")
            .cloned()
            .unwrap_or_else(|| json!([case["file"]]));
        let mut docs = vec![source(
            "plugness.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: sample}\nspec: {domains: [default], classes: {worker: {model: model, max_turns: 10}}}\n",
        )];
        for file in files
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
        {
            let bytes = std::fs::read(root.join(file)).unwrap();
            let parsed = iac_syntax::parse(&bytes);
            assert!(parsed.is_valid());
            for node in parsed.documents {
                docs.push(SourceDocument {
                    file: file.into(),
                    node,
                    layer: Layer::Project,
                });
            }
        }
        let result = iac_model::validate_documents(&docs);
        let actual:Vec<_>=result.diagnostics.iter().map(|d|json!({"code":d.code,"file":d.file,"line":d.position.line,"column":d.position.column})).collect();
        assert_eq!(json!(actual), case["expected"], "{}", case["name"]);
    }
}
