use serde_json::{Value, json};
use std::path::{Path, PathBuf};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/yaml/scenarios")
}
fn compile(name: &str) -> iac_merge::MergeOutput {
    let loaded = iac_loader::load(&root().join(name)).unwrap();
    let prepared = iac_packs::prepare::prepare(iac_packs::bundled(), &loaded).unwrap();
    iac_merge::resolve(
        &prepared,
        iac_packs::bundled(),
        None,
        &[],
        Some(&iac_rules::Compiler),
    )
    .unwrap()
}
fn resource<'a>(out: &'a iac_merge::MergeOutput, kind: &str, name: &str) -> &'a Value {
    &out.resources
        .iter()
        .find(|r| r.kind == kind && r.name == name)
        .unwrap()
        .spec
}
#[test]
fn yf_tst_02_first_three_shared_scenarios_match_reviewed_ir() {
    for name in ["minimal-project", "code-worker-basic", "readonly-reviewer"] {
        let out = compile(name);
        let actual: Vec<_> = out
            .resources
            .iter()
            .map(|r| json!({"kind":r.kind,"name":r.name,"spec":r.spec}))
            .collect();
        let expected: Value = serde_json::from_slice(
            &std::fs::read(root().join(name).join("expected.ir.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(json!(actual), expected, "{name}");
        assert!(out.warnings.is_empty() && out.rule_warnings.is_empty());
        let repeated = compile(name);
        assert_eq!(
            serde_json::to_vec(&actual).unwrap(),
            serde_json::to_vec(
                &repeated
                    .resources
                    .iter()
                    .map(|r| json!({"kind":r.kind,"name":r.name,"spec":r.spec}))
                    .collect::<Vec<_>>()
            )
            .unwrap()
        );
    }
}
#[test]
fn yf_tst_02_annex_f_independent_semantic_oracles() {
    let minimal = compile("minimal-project");
    let project = resource(&minimal, "Project", "minimal");
    assert_eq!(
        project["classes"],
        json!({"fast":{"model":"haiku","effort":"low","max_turns":20},"standard":{"model":"sonnet","effort":"medium","max_turns":40},"deep":{"model":"opus","effort":"high","max_turns":80}})
    );
    assert_eq!(project["requires"]["egress"], "L1");
    assert_eq!(project["limits"]["deny_rules"].as_array().unwrap().len(), 6);
    let p = plugness_ir::schema::normalize_spec("Project", "minimal", project, &json!({})).unwrap();
    assert_eq!(p.value["domains"], json!([{"id":"main","paths":["."]}]));
    let bp = plugness_ir::schema::normalize_spec(
        "Blueprint",
        "worker",
        resource(&minimal, "Blueprint", "worker"),
        &p.value,
    )
    .unwrap();
    assert_eq!(
        bp.value["fence"],
        json!({"fs":"workcell","net":"off","shell":"off"})
    );
    assert_eq!(bp.value["web"], "off");
    assert_eq!(bp.value["class"], "standard");
    assert_eq!(bp.value["shield"], json!(["shield-basic"]));
    assert_eq!(bp.value["links"]["allow"], json!([]));
    assert_eq!(bp.value["links"]["max_depth"], 2);
    let code = compile("code-worker-basic");
    assert_eq!(
        resource(&code, "Policy", "code-worker-policy")["rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["git-read", "git-push", "no-rm-rf"]
    );
    let check = plugness_ir::schema::normalize_spec(
        "Check",
        "tests-pass",
        resource(&code, "Check", "tests-pass"),
        &json!({}),
    )
    .unwrap();
    assert_eq!(check.value["commands"][0]["run"], json!(["cargo", "test"]));
    assert_eq!(
        check.value["no_progress"],
        json!({"same_call":3,"idle_turns":4})
    );
    let review = compile("readonly-reviewer");
    assert_eq!(
        resource(&review, "Blueprint", "reviewer")["tools"],
        json!(["Glob", "Grep", "Read"])
    );
    assert_eq!(
        resource(&review, "Blueprint", "reviewer")["fence"],
        json!({"fs":"read_only","net":"off","shell":"off"})
    );
    assert_eq!(
        resource(&review, "Check", "findings")["schema"]["required"],
        json!(["findings"])
    );
}
