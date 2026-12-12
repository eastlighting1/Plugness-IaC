use iac_merge::{kernel, origins};
use iac_model::{Layer, SourceDocument};
use serde_json::json;
use std::collections::BTreeMap;
fn source(kind: &str, spec: &str, pack: bool) -> SourceDocument {
    let text = format!(
        "apiVersion: plugness/v1alpha1\nkind: {kind}\nmetadata: {{name: sample}}\nspec:\n{spec}"
    );
    let parsed = iac_syntax::parse(text.as_bytes());
    assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
    SourceDocument {
        file: if kind == "Project" {
            "plugness.yaml".into()
        } else {
            ".plugness/sample.yaml".into()
        },
        node: parsed.documents.into_iter().next().unwrap(),
        layer: if pack {
            Layer::Pack("plugness:pack/sample@1".into())
        } else {
            Layer::Project
        },
    }
}
fn tracked(kind: &str, spec: &str, pack: bool) -> kernel::Tracked {
    let s = source(kind, spec, pack);
    let spec = iac_model::field(&s.node, "spec").unwrap();
    let converted =
        iac_model::contribution::validate_tracked_contribution(kind, "sample", spec, &s.file)
            .unwrap();
    origins::track_converted(kind, &s, converted)
}
#[test]
fn yf_mrg_13_mapping_keys_and_element_positions_are_authored() {
    let t = tracked(
        "Blueprint",
        "  tools:\n    - Read\n    - Write\n  instructions: hi\n",
        false,
    );
    assert_eq!(
        (t.origins["spec.tools"].line, t.origins["spec.tools"].column),
        (Some(5), Some(3))
    );
    assert_eq!(
        (
            t.origins["spec.tools[Read]"].line,
            t.origins["spec.tools[Read]"].column
        ),
        (Some(6), Some(7))
    );
    assert_eq!(t.origins["spec.instructions"].layer, "blueprint");
    let t = tracked(
        "Policy",
        "  rules: [{id: r, tool: Read, decide: deny}]\n",
        false,
    );
    assert_eq!(t.origins["spec.rules[0].decide"].layer, "project");
}
#[test]
fn yf_mrg_13_pack_sets_and_escaped_map_keys_use_ir_paths() {
    let t = tracked("Blueprint", "  tools: [Read, Write]\n", true);
    assert_eq!(
        t.origins["spec.tools[Read]"].key_path.as_deref(),
        Some("spec.tools[Read]")
    );
    assert_eq!(
        tracked(
            "Check",
            "  schema: {type: object, properties: {'service.key': {type: string}}}\n",
            true
        )
        .origins["spec.schema"]
            .key_path
            .as_deref(),
        Some("spec.schema")
    );
    assert_eq!(t.origins["spec.tools[Read]"].line, None);
    let t = tracked(
        "Connector",
        "  type: http\n  tools: [{name: get, method: GET, path: /, input: {type: object}}]\n",
        true,
    );
    assert!(
        t.origins.contains_key("spec.tools[get].name"),
        "{:?}",
        t.origins
    );
}
#[test]
fn yf_mrg_13_transformed_conditions_keep_authored_paths_and_positions() {
    let spec = "  rules:\n    - id: r\n      tool: Bash\n      decide: allow\n      match:\n        argv: [git, status]\n        path: {glob: src/**}\n";
    let t = tracked("Policy", spec, true);
    assert_eq!(
        t.origins["spec.rules[0].match.all[0].argv"]
            .key_path
            .as_deref(),
        Some("spec.rules[0].match.argv")
    );
    let t = tracked("Policy", spec, false);
    assert_eq!(t.origins["spec.rules[0].match.all[0].argv"].line, Some(10));
    assert_eq!(
        t.origins["spec.rules[0].match.all[1].path.glob[0]"].line,
        Some(11)
    );
}
#[test]
fn yf_mrg_14_mixed_list_final_indexes_preserve_pack_source_indexes() {
    let base = tracked("Blueprint", "  policy: [first, second]\n", true);
    let overlay = tracked("Blueprint", "  policy:\n    $prepend: [custom]\n", false);
    let result = kernel::merge("Blueprint", &base, &overlay).unwrap();
    assert_eq!(result.value["policy"], json!(["custom", "first", "second"]));
    assert_eq!(result.origins["spec.policy[0]"].layer, "blueprint");
    assert_eq!(
        result.origins["spec.policy[1]"].key_path.as_deref(),
        Some("spec.policy[0]")
    );
    assert_eq!(
        result.origins["spec.policy[2]"].key_path.as_deref(),
        Some("spec.policy[1]")
    );
    origins::ensure_resource_coverage("Blueprint", &result.value, &result.origins).unwrap();
}
#[test]
fn yf_mrg_14_set_duplicate_keeps_first_writer() {
    let base = tracked("Blueprint", "  tools: [Read]\n", true);
    let overlay = tracked("Blueprint", "  tools:\n    $append: [Read, Write]\n", false);
    let result = kernel::merge("Blueprint", &base, &overlay).unwrap();
    assert_eq!(result.value["tools"], json!(["Read", "Write"]));
    assert_eq!(result.origins["spec.tools[Read]"].layer, "pack");
    assert_eq!(
        result.origins["spec.tools[Read]"].key_path.as_deref(),
        Some("spec.tools[Read]")
    );
    assert_eq!(result.origins["spec.tools[Write]"].layer, "blueprint");
    let s = source("Blueprint", "  tools:\n    - Read\n    - Read\n", false);
    let t = origins::track("Blueprint", &s, json!({"tools":["Read","Read"]}));
    assert_eq!(t.origins["spec.tools[Read]"].line, Some(6));
}
#[test]
fn yf_mrg_13_coverage_requires_leaves_not_nonleaf_containers() {
    let mut t = tracked("Blueprint", "  tools: [Read]\n  instructions: hi\n", false);
    kernel::canonicalize("Blueprint", &mut t).unwrap();
    assert!(!t.origins.contains_key("spec"));
    origins::ensure_resource_coverage("Blueprint", &t.value, &t.origins).unwrap();
    t.origins.remove("spec.instructions");
    assert_eq!(
        origins::ensure_resource_coverage("Blueprint", &t.value, &t.origins)
            .unwrap_err()
            .key_path,
        "spec.instructions"
    );
    let o = kernel::Origin {
        layer: "pack".into(),
        source: "plugness:pack/a@1".into(),
        key_path: Some("spec.tools[Read]".into()),
        line: None,
        column: None,
    };
    let origins = BTreeMap::from([("spec.tools[Read]".into(), o)]);
    origins::ensure_resource_coverage("Blueprint", &json!({"tools":["Read"]}), &origins).unwrap();
    assert!(
        origins::ensure_resource_coverage(
            "Blueprint",
            &json!({"tools":["Read","Write"]}),
            &origins
        )
        .is_err()
    );
}
#[test]
fn yf_mrg_18_derived_domain_inherits_shorthand_element_origin() {
    let doc = source(
        "Project",
        "  domains: [default]\n  classes: {standard: {model: sonnet, effort: medium, max_turns: 40}}\n",
        false,
    );
    let loaded = iac_loader::LoadedProject {
        documents: vec![iac_loader::LoadedDocument {
            path: doc.file,
            document_index: 0,
            node: doc.node,
        }],
        packs_lock: None,
        inputs: Vec::new(),
        read_order: Vec::new(),
    };
    let catalog = iac_packs::bundled();
    let prepared = iac_packs::prepare::prepare(catalog, &loaded).unwrap();
    let result = iac_merge::resolve(&prepared, catalog, None, &[], None).unwrap();
    let p = &result.resources[0];
    assert_eq!(p.spec["default_domain"], "default");
    assert_eq!(p.origins["spec.default_domain"].line, Some(5));
}
#[test]
fn yf_mrg_09_13_opaque_empty_keys_keep_atomic_provenance() {
    // Strict source YAML rejects empty mapping keys; opaque JSON supplied at the
    // model boundary can still contain them and must not be rendered as IR paths.
    let s = source("Check", "  schema: {}\n", true);
    let mut converted = iac_model::contribution::validate_tracked_contribution(
        "Check",
        "sample",
        iac_model::field(&s.node, "spec").unwrap(),
        &s.file,
    )
    .unwrap();
    converted.value =
        json!({"schema":{"type":"object","properties":{"":{"type":"string"}},"required":[""]}});
    let t = origins::track_converted("Check", &s, converted);
    assert!(t.origins.contains_key("spec.schema"));
    assert!(!t.origins.keys().any(|p| p.starts_with("spec.schema.")));
    origins::ensure_resource_coverage("Check", &t.value, &t.origins).unwrap();
    let s = source(
        "Connector",
        "  type: http\n  tools: [{name: post, method: POST, path: /, input: {type: object}, body: {}}]\n",
        true,
    );
    let mut converted = iac_model::contribution::validate_tracked_contribution(
        "Connector",
        "sample",
        iac_model::field(&s.node, "spec").unwrap(),
        &s.file,
    )
    .unwrap();
    converted.value["tools"][0]["input"] =
        json!({"type":"object","properties":{"":{"type":"string"}}});
    converted.value["tools"][0]["body"] = json!({"":"value","$append":{"arbitrary":1}});
    let t = origins::track_converted("Connector", &s, converted);
    assert!(t.origins.contains_key("spec.tools[post].input"));
    assert!(t.origins.contains_key("spec.tools[post].body"));
    assert!(
        !t.origins
            .keys()
            .any(|p| p.starts_with("spec.tools[post].body."))
    );
    origins::ensure_resource_coverage("Connector", &t.value, &t.origins).unwrap();
    let synthetic = source(
        "Project",
        "  classes: {'escaped.key': {model: sonnet}}\n",
        true,
    );
    let t = origins::track(
        "Project",
        &synthetic,
        json!({"classes":{"escaped.key":{"model":"sonnet"}}}),
    );
    assert_eq!(
        t.origins["spec.classes.escaped\\.key.model"]
            .key_path
            .as_deref(),
        Some("spec.classes.escaped\\.key.model")
    );
}
