use iac_model::{
    Layer, Resource,
    references::{validate, validate_selector_domain},
};
use serde_json::{Value, json};

fn resource(kind: &str, name: &str, spec: Value) -> Resource {
    let text =
        serde_json::to_string(&json!({"kind":kind,"metadata":{"name":name},"spec":spec})).unwrap();
    let mut parsed = iac_syntax::parse(text.as_bytes());
    assert!(parsed.is_valid());
    let source = parsed.documents.remove(0);
    Resource {
        kind: kind.into(),
        name: name.into(),
        spec,
        file: format!("{name}.yaml"),
        position: source.position,
        source,
        layer: Layer::Project,
    }
}

#[test]
fn yf_env_19_explicit_references_only_and_wrong_kind() {
    let empty = resource(
        "Blueprint",
        "empty",
        json!({"instructions":"x", "tools":["Read"]}),
    );
    assert!(
        validate(&[empty]).is_empty(),
        "core default shield-basic must not be injected"
    );
    let records = [
        resource(
            "Blueprint",
            "worker",
            json!({"policy":["nope"],"budget":"wrong","secrets":{"db":{}}}),
        ),
        resource("Check", "wrong", json!({})),
    ];
    let errors = validate(&records);
    assert_eq!(
        errors.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["PLG-4001", "PLG-4003", "PLG-4001"]
    );
    assert!(errors[0].message.contains("Policy"));
    assert!(errors[0].hint.is_some());
    assert!(errors[1].hint.is_none());
    assert!(errors[2].message.contains("Connector"));
}

#[test]
fn yf_env_19_all_declared_blueprint_reference_fields_are_checked() {
    let records = [resource(
        "Blueprint",
        "worker",
        json!({
            "policy":["p"],"shield":["s"],"check":"c","budget":"b","egress":"e",
            "knowledge":"k","cache":"cache","delegate":[{"to":"d"}],
            "links":{"allow":[{"to":"l"}]},"secrets":{"connector":{}}
        }),
    )];
    let errors = validate(&records);
    assert_eq!(errors.len(), 10);
    for field in [
        "policy",
        "shield",
        "check",
        "budget",
        "egress",
        "knowledge",
        "cache",
        "delegate",
        "links.allow",
        "secrets",
    ] {
        assert!(
            errors
                .iter()
                .any(|e| e.key_path.starts_with(&format!("spec.{field}"))),
            "{field}"
        );
    }
}

#[test]
fn yf_env_19_pack_targets_and_surface_operations_are_available() {
    let mut policy = resource("Policy", "packed", json!({}));
    policy.layer = Layer::Pack("base".into());
    let blueprint = resource(
        "Blueprint",
        "worker",
        json!({"policy":{"$append":["packed"],"$prepend":["missing"]}}),
    );
    let errors = validate(&[policy, blueprint]);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].key_path, "spec.policy.$prepend[0]");
    assert!(errors[0].hint.as_ref().unwrap().contains("packed"));
}

#[test]
fn yf_env_19_pack_default_fragment_is_not_a_named_target() {
    let mut fragment = resource("Blueprint", "pack-defaults", json!({}));
    fragment.layer = Layer::Pack("base".into());
    let worker = resource(
        "Blueprint",
        "worker",
        json!({"delegate":[{"to":"pack-defaults"}]}),
    );
    let errors = validate(&[fragment, worker]);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "PLG-4001");
}

#[test]
fn yf_env_19_brief_templates_and_extension_interfaces_are_checked() {
    let records = [
        resource("Brief", "template", json!({"template":"x"})),
        resource("Brief", "instance", json!({"from":"template"})),
        resource("Brief", "bad", json!({"from":"instance"})),
        resource("Extension", "rule", json!({"type":"rule"})),
        resource("Policy", "policy", json!({"extensions":["rule"]})),
        resource("Check", "check", json!({"extensions":["rule"]})),
    ];
    let errors = validate(&records);
    assert_eq!(errors.len(), 2);
    assert!(errors.iter().all(|e| e.code == "PLG-4003"));
    assert!(errors.iter().any(|e| e.message.contains("Brief template")));
    assert!(errors.iter().any(|e| e.message.contains("Extension/check")));
}

#[test]
fn yf_env_19_routes_names_and_delegate_self_reference() {
    let records = [
        resource("Blueprint", "self", json!({"delegate":[{"to":"self"}]})),
        resource(
            "Routes",
            "routes",
            json!({"intent":{"task_types":{"review":"missing-a"},"keywords":[{"blueprint":"missing-b"}],"classify":{"choices":["missing-c"]}}}),
        ),
    ];
    let errors = validate(&records);
    assert_eq!(errors.len(), 4);
    assert_eq!(errors[0].code, "PLG-3107");
    assert!(errors[1..].iter().all(|e| e.code == "PLG-4001"));
}

#[test]
fn yf_env_21_domains_and_selector_resolve_without_overlap_checks() {
    let records = [
        resource(
            "Project",
            "project",
            json!({"domains":[{"id":"web","paths":["."]},{"id":"api","paths":["."]}],"default_domain":"web"}),
        ),
        resource("Blueprint", "worker", json!({"domains":["web","mobile"]})),
    ];
    let errors = validate(&records);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "PLG-4004");
    assert_eq!(errors[0].key_path, "spec.domains[1]");
    assert!(validate_selector_domain(&records, "api").is_none());
    let selector = validate_selector_domain(&records, "missing").unwrap();
    assert_eq!(selector.code, "PLG-4004");
    assert_eq!(selector.key_path, "selector.domain");
}

#[test]
fn yf_env_21_domain_surface_operations_keep_supplied_pack_domains() {
    let mut pack = resource(
        "Project",
        "pack-defaults",
        json!({"domains":[{"id":"default"}]}),
    );
    pack.layer = Layer::Pack("base".into());
    let project = resource(
        "Project",
        "project",
        json!({"domains":{"$append":[{"id":"web"}]}}),
    );
    let records = [
        pack,
        project,
        resource("Blueprint", "worker", json!({"domains":["default","web"]})),
    ];
    assert!(validate(&records).is_empty());
    assert!(validate_selector_domain(&records, "default").is_none());
}

#[test]
fn yf_env_19_reference_diagnostic_uses_original_value_position() {
    let text = "kind: Blueprint\nmetadata: {name: worker}\nspec:\n  policy:\n    - missing\n";
    let mut parsed = iac_syntax::parse(text.as_bytes());
    assert!(parsed.is_valid());
    let source = parsed.documents.remove(0);
    let mut value = resource("Blueprint", "worker", json!({"policy":["missing"]}));
    value.source = source;
    let errors = validate(&[value]);
    assert_eq!((errors[0].position.line, errors[0].position.column), (5, 7));
}
