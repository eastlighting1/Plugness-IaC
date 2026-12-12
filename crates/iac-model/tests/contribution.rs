use iac_model::{
    contribution::{validate_contribution, validate_tracked_contribution},
    validation::validate_named_spec,
};
use serde_json::json;
fn node(text: &str) -> iac_syntax::Node {
    let p = iac_syntax::parse(text.as_bytes());
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    p.documents.into_iter().next().unwrap()
}
#[test]
fn yf_env_contribution_nested_required_is_deferred_but_provided_fields_are_checked() {
    assert!(validate_contribution("Project", "p", &node("classes: {}"), "plugness.yaml").is_ok());
    let n = node("classes: {standard: {max_turns: 60}}\n");
    assert_eq!(
        validate_contribution("Project", "p", &n, "plugness.yaml").unwrap(),
        json!({"classes":{"standard":{"max_turns":60}}})
    );
    assert!(
        validate_named_spec("Project", "p", &n, "plugness.yaml", false)
            .unwrap_err()
            .iter()
            .any(|e| e.code == "PLG-3105")
    );
    for text in [
        "classes: {standard: {max_turns: nope}}",
        "classes: {standard: {max_turns: 0}}",
        "classes: {standard: {unknown: 1}}",
    ] {
        assert!(
            validate_contribution("Project", "p", &node(text), "plugness.yaml").is_err(),
            "{text}"
        );
    }
    let n = node("rules: {$append: [{id: extra, decide: deny}]}\n");
    assert!(validate_contribution("Policy", "p", &n, "p.yaml").is_ok());
    assert!(validate_named_spec("Policy", "p", &n, "p.yaml", false).is_err());
}
#[test]
fn yf_env_contribution_conditions_defer_until_complete_validation() {
    let n = node("fence: {paths: [src]}\n");
    assert!(validate_contribution("Blueprint", "a", &n, "a.yaml").is_ok());
    assert!(validate_named_spec("Blueprint", "a", &n, "a.yaml", false).is_err());
    let n = node("use: [plugness:pack/starter@1]\ninclude: [other.yaml]\nrules: []\n");
    assert!(validate_contribution("Project", "p", &n, "p.yaml").is_err());
    let n = node("use: [plugness:pack/starter@1]\ninclude: [other.yaml]\n");
    let v = validate_contribution("Project", "p", &n, "p.yaml").unwrap();
    assert!(v.get("use").is_some());
    assert!(v.get("include").is_some());
}
#[test]
fn yf_env_contribution_missing_connector_discriminator_does_not_skip_value_checks() {
    assert!(validate_contribution("Connector", "c", &node("timeout: 2s"), "c.yaml").is_ok());
    for text in ["timeout: false", "timeout: nope", "unknown: true"] {
        assert!(
            validate_contribution("Connector", "c", &node(text), "c.yaml").is_err(),
            "{text}"
        );
    }
}
#[test]
fn yf_env_contribution_origin_maps_cover_transformed_condition_and_domain() {
    let n = node("domains: [default]\nclasses: {standard: {max_turns: 60}}\n");
    let c = validate_tracked_contribution("Project", "p", &n, "p.yaml").unwrap();
    assert_eq!(c.positions["spec.domains[0].id"].line, 1);
    assert_eq!(c.key_positions["spec.classes.standard.max_turns"].line, 2);
    let n = node(
        "rules: [{id: a, tool: Bash, decide: allow, match: {argv: [git, status], path: {glob: src/**}}}]\n",
    );
    let c = validate_tracked_contribution("Policy", "p", &n, "p.yaml").unwrap();
    assert!(c.value["rules"][0]["match"]["all"].is_array());
    assert_eq!(
        c.source_paths["spec.rules[0].match.all[0].argv"],
        "spec.rules[0].match.argv"
    );
}
#[test]
fn yf_env_contribution_envelope_only_keeps_closed_contract() {
    let document = |text: &str| iac_model::SourceDocument {
        file: "x.yaml".into(),
        node: node(text),
        layer: iac_model::Layer::Project,
    };
    assert!(
        iac_model::validate_envelope(&document(
            "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a}\nspec: {}\n"
        ))
        .is_ok()
    );
    assert!(iac_model::validate_envelope(&document("apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a, typo: true}\nspec: {}\n")).is_err());
}
