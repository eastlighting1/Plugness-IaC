use iac_model::{Layer, SourceDocument, validate_documents};
use std::{fs, path::PathBuf};
fn project() -> SourceDocument {
    SourceDocument{file:"plugness.yaml".into(),layer:Layer::Project,node:iac_syntax::parse(b"apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: p}\nspec: {domains: [default], classes: {worker: {model: model, max_turns: 10}}}").documents.remove(0)}
}
#[test]
fn yf_env_12_schema_corpus_has_independent_exact_diagnostics() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugness-iac/corpus/invalid/schema");
    let expected: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("expected.diagnostics.json")).unwrap()).unwrap();
    for (file, expected) in expected.as_object().unwrap() {
        let parsed = iac_syntax::parse(&fs::read(root.join(file)).unwrap());
        assert!(parsed.is_valid());
        let document = SourceDocument {
            file: file.clone(),
            layer: Layer::Project,
            node: parsed.documents.into_iter().next().unwrap(),
        };
        let report = validate_documents(&[project(), document]);
        let actual:Vec<_>=report.diagnostics.iter().map(|e|serde_json::json!({"code":e.code,"line":e.position.line,"column":e.position.column,"hint":e.hint})).collect();
        assert_eq!(&serde_json::json!(actual), expected, "{file}");
    }
}
struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn yf_env_16_17_loader_to_model_preserves_opaque_json_and_expands_surface_values() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/model-integration");
    fs::create_dir_all(&base).unwrap();
    static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = base.join(format!(
        "{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    let fixture = Fixture(path);
    fs::write(fixture.0.join("plugness.yaml"),"apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: p}\nspec: {domains: [web], classes: {worker: {model: model, max_turns: 10}}, include: [bp.yaml, check.yaml]}\n").unwrap();
    fs::write(fixture.0.join("instructions.txt"), b"\xef\xbb\xbfTask\r\n").unwrap();
    fs::write(fixture.0.join("bp.yaml"),"apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: worker, description: visible to tooling}\nspec: {instructions: 'file://instructions.txt', tools: {$append: [Read]}, domains: [web], check: report}\n").unwrap();
    fs::write(fixture.0.join("check.yaml"),"apiVersion: plugness/v1alpha1\nkind: Check\nmetadata: {name: report}\nspec: {schema: {type: object, properties: {$append: {type: string, description: 'file://does-not-exist'}}}}\n").unwrap();
    let loaded = iac_loader::load(&fixture.0).unwrap();
    assert_eq!(loaded.inputs.len(), 4);
    let report = iac_model::validate_project(&loaded);
    assert!(report.is_valid(), "{:?}", report.diagnostics);
    let bp = report
        .resources
        .iter()
        .find(|r| r.kind == "Blueprint")
        .unwrap();
    assert_eq!(bp.spec["instructions"], "Task\n");
    assert_eq!(bp.spec["tools"], serde_json::json!({"$append":["Read"]}));
    let check = report.resources.iter().find(|r| r.kind == "Check").unwrap();
    assert_eq!(
        check.spec["schema"]["properties"]["$append"]["description"],
        "file://does-not-exist"
    );
    assert!(iac_model::references::validate_selector_domain(&report.resources, "web").is_none());
}
