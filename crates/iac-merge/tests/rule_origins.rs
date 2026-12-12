use iac_merge::kernel::{Origin, Tracked, canonicalize, compact_origins, merge};
use serde_json::json;
use std::collections::BTreeMap;
fn origin(source: &str, path: &str) -> Origin {
    Origin {
        layer: "project".into(),
        source: source.into(),
        key_path: Some(path.into()),
        line: Some(4),
        column: Some(7),
    }
}
fn tracked() -> Tracked {
    Tracked {
        value: json!({"schema":{"type":"object","properties":{"":{"type":"string"}},"required":["z","a","a"],"const":{"required":["z","a"]}}}),
        origins: BTreeMap::from([
            ("spec.schema".into(), origin("check.yaml", "spec.schema")),
            (
                "spec.schema.required[0]".into(),
                origin("check.yaml", "spec.schema.required[0]"),
            ),
            (
                "spec.schema.required[1]".into(),
                origin("rules.yaml", "rules[0].apply.output.required_fields[0]"),
            ),
            (
                "spec.schema.required[2]".into(),
                origin("later.yaml", "rules[1].apply.output.required_fields[0]"),
            ),
        ]),
    }
}
#[test]
fn yf_rul_12_17_opaque_required_origins_survive_sort_dedup_and_compaction() {
    let mut t = tracked();
    canonicalize("Check", &mut t).unwrap();
    compact_origins("Check", &mut t);
    assert_eq!(t.value["schema"]["required"], json!(["a", "z"]));
    assert_eq!(t.value["schema"]["const"]["required"], json!(["z", "a"]));
    assert_eq!(t.origins["spec.schema.required[0]"].source, "rules.yaml");
    assert_eq!(t.origins["spec.schema.required[1]"].source, "check.yaml");
    assert!(!t.origins.contains_key("spec.schema.required[2]"));
    assert_eq!(t.origins["spec.schema"].source, "check.yaml");
    assert_eq!(t.origins.len(), 3); // Empty opaque property name is never an IR path.
    let saved = t.clone();
    canonicalize("Check", &mut t).unwrap();
    compact_origins("Check", &mut t);
    assert_eq!(t, saved);
}
#[test]
fn yf_rul_17_opaque_origins_survive_other_field_fold_but_atomic_replacement_removes_them() {
    let t = tracked();
    let overlay = Tracked {
        value: json!({"commands":[]}),
        origins: BTreeMap::from([(
            "spec.commands".into(),
            origin("other.yaml", "spec.commands"),
        )]),
    };
    let mut next = merge("Check", &t, &overlay).unwrap();
    compact_origins("Check", &mut next);
    assert_eq!(next.origins["spec.schema.required[0]"].source, "rules.yaml");
    let replacement = Tracked {
        value: json!({"schema":{"type":"string"}}),
        origins: BTreeMap::from([("spec.schema".into(), origin("replace.yaml", "spec.schema"))]),
    };
    let mut replaced = merge("Check", &next, &replacement).unwrap();
    compact_origins("Check", &mut replaced);
    assert_eq!(replaced.origins["spec.schema"].source, "replace.yaml");
    assert!(
        !replaced
            .origins
            .keys()
            .any(|p| p.starts_with("spec.schema.required"))
    );
}
#[test]
fn yf_rul_17_nested_schema_origins_reindex_without_touching_payload() {
    let mut t = Tracked {
        value: json!({"schema":{"properties":{"x":{"required":["z","a"]}},"enum":[{"required":["z","a"]}]}}),
        origins: BTreeMap::from([
            ("spec.schema".into(), origin("check.yaml", "spec.schema")),
            (
                "spec.schema.properties.x.required[0]".into(),
                origin("z.yaml", "rules[0].apply.output.required_fields"),
            ),
            (
                "spec.schema.properties.x.required[1]".into(),
                origin("a.yaml", "rules[1].apply.output.required_fields"),
            ),
        ]),
    };
    canonicalize("Check", &mut t).unwrap();
    compact_origins("Check", &mut t);
    assert_eq!(
        t.origins["spec.schema.properties.x.required[0]"].source,
        "a.yaml"
    );
    assert_eq!(t.value["schema"]["enum"][0]["required"], json!(["z", "a"]));
}
