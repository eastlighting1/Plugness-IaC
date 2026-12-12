//! Reserve only names that rule effects actually create, before C5 lookup.
use iac_model::{Resource, field, scalar_text};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn expand(value: &Value) -> Value {
    match value {
        Value::Object(m)
            if !m.is_empty() && m.keys().all(|k| k == "$append" || k == "$prepend") =>
        {
            Value::Array(
                ["$prepend", "$append"]
                    .into_iter()
                    .flat_map(|k| m.get(k).and_then(Value::as_array).into_iter().flatten())
                    .map(expand)
                    .collect(),
            )
        }
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), expand(v))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(expand).collect()),
        _ => value.clone(),
    }
}

/// Pack catalogs forbid Project/Blueprint shorthand rules. Their scalar fields
/// still affect rule targets and whether output shorthand creates a new Check.
pub fn reserve(
    records: &mut Vec<Resource>,
    prepared: &iac_packs::prepare::Prepared,
    authored: &[Resource],
) {
    let mut blueprints = BTreeMap::new();
    for r in records
        .iter()
        .filter(|r| r.kind == "Blueprint" && r.name != "pack-defaults")
    {
        blueprints
            .entry(r.name.clone())
            .or_insert_with(|| r.clone());
    }
    let mut common = Vec::new();
    for id in &prepared.resolution.project {
        if let Ok(pack) = iac_packs::bundled().get(&id.name, Some(id.version)) {
            common.extend(pack.documents.iter().filter(|d| {
                field(&d.node, "kind").and_then(scalar_text) == Some("Blueprint")
                    && field(&d.node, "metadata")
                        .and_then(|m| field(m, "name"))
                        .and_then(scalar_text)
                        == Some("pack-defaults")
            }));
        }
    }
    for (name, bp) in &mut blueprints {
        let mut scalar = json!({});
        // Named pack resource, then pack-default layers, then authored overlay.
        for r in records.iter().filter(|r| {
            r.kind == "Blueprint" && r.name == *name && matches!(r.layer, iac_model::Layer::Pack(_))
        }) {
            copy_scalars(&mut scalar, &r.spec);
        }
        let fragments: Vec<_> = prepared
            .blueprint_fragments
            .get(name)
            .map(|v| v.iter().collect())
            .unwrap_or_else(|| common.clone());
        for d in fragments {
            if let Some(spec) = field(&d.node, "spec") {
                copy_scalars(&mut scalar, &super::source_value(spec));
            }
        }
        for r in authored
            .iter()
            .filter(|r| r.kind == "Blueprint" && r.name == *name)
        {
            copy_scalars(&mut scalar, &r.spec);
        }
        bp.spec = scalar;
    }
    reserve_rules(records, &blueprints, authored);
}
fn copy_scalars(to: &mut Value, from: &Value) {
    for key in ["check", "handle"] {
        if let Some(value) = from.get(key) {
            to[key] = value.clone();
        }
    }
}
fn reserve_rules(
    records: &mut Vec<Resource>,
    blueprints: &BTreeMap<String, Resource>,
    authored: &[Resource],
) {
    let mut rules = Vec::new();
    for owner in authored
        .iter()
        .filter(|r| matches!(r.kind.as_str(), "Project" | "Blueprint"))
    {
        let expanded = expand(&owner.spec["rules"]);
        for rule in expanded.as_array().into_iter().flatten() {
            let target = if let Some(t) = rule.get("target") {
                if let Some(name) = t["blueprint"].as_str() {
                    Some(name.to_owned())
                } else if let Some(role) = t["role"].as_str() {
                    Some(role.replace('_', "-"))
                } else if let Some(handle) = t["handle"].as_str() {
                    let names: Vec<_> = blueprints
                        .iter()
                        .filter(|(_, bp)| bp.spec["handle"] == handle)
                        .map(|(n, _)| n.clone())
                        .collect();
                    (names.len() == 1).then(|| names[0].clone())
                } else {
                    None
                }
            } else {
                Some(owner.name.clone())
            };
            let Some(target) = target.filter(|t| {
                blueprints.contains_key(t) && (owner.kind != "Blueprint" || *t == owner.name)
            }) else {
                continue;
            };
            rules.push((
                target,
                rule["id"].as_str().unwrap_or("").to_owned(),
                rule["apply"].clone(),
            ));
        }
    }
    rules.sort_by(|a, b| {
        iac_loader::utf16_cmp(&a.0, &b.0).then_with(|| iac_loader::utf16_cmp(&a.1, &b.1))
    });
    let mut checks: BTreeMap<_, _> = blueprints
        .iter()
        .map(|(name, bp)| (name.clone(), bp.spec["check"].as_str().map(str::to_owned)))
        .collect();
    for (target, _, apply) in rules {
        let bp = &blueprints[&target];
        if let Some(name) = apply["check"]["reference"].as_str() {
            checks.insert(target.clone(), Some(name.into()));
        }
        if apply["context"].get("references").is_some() && apply["context"].get("brief").is_none() {
            add(
                records,
                bp,
                "Brief",
                "brief",
                json!({"template":"{{goal}}"}),
            );
        }
        if apply["output"].get("required_fields").is_some() && checks[&target].is_none() {
            add(records, bp, "Check", "output", json!({}));
            checks.insert(target.clone(), Some(format!("{target}-output")));
        }
        if apply["shield"]["input"].get("patterns").is_some()
            || apply["shield"]["output"]["pii"].get("patterns").is_some()
        {
            add(records, bp, "Shield", "rules", json!({}));
        }
        if let Some(policies) = apply["policy"]["rules"].as_array() {
            for (suffix, decisions) in [
                ("rules-deny", &["deny", "ask"][..]),
                ("rules-allow", &["allow"][..]),
            ] {
                if policies
                    .iter()
                    .any(|r| r["decide"].as_str().is_some_and(|d| decisions.contains(&d)))
                {
                    add(records, bp, "Policy", suffix, json!({}));
                }
            }
        }
    }
}
fn add(records: &mut Vec<Resource>, bp: &Resource, kind: &str, suffix: &str, spec: Value) {
    let name = format!("{}-{suffix}", bp.name);
    if records.iter().any(|r| r.kind == kind && r.name == name) {
        return;
    }
    let mut resource = bp.clone();
    resource.kind = kind.into();
    resource.name = name;
    resource.spec = spec;
    records.push(resource);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resource(name: &str, spec: Value) -> Resource {
        let source = iac_syntax::parse(b"spec: {}").documents.remove(0);
        Resource {
            kind: "Blueprint".into(),
            name: name.into(),
            spec,
            file: format!("{name}.yaml"),
            position: source.position,
            source,
            layer: iac_model::Layer::Project,
        }
    }
    #[test]
    fn c5_only_reserves_actual_generated_effects() {
        let bp = resource(
            "coder",
            json!({"rules":[{"id":"r","apply":{"context":{"references":[]},"output":{"required_fields":[]},"shield":{"input":{"patterns":[]}},"policy":{"rules":[{"decide":"ask"}]}}}]}),
        );
        let mut records = vec![bp.clone()];
        reserve_rules(
            &mut records,
            &BTreeMap::from([("coder".into(), bp.clone())]),
            &[bp],
        );
        for (kind, name) in [
            ("Brief", "coder-brief"),
            ("Check", "coder-output"),
            ("Shield", "coder-rules"),
            ("Policy", "coder-rules-deny"),
        ] {
            assert!(records.iter().any(|r| r.kind == kind && r.name == name));
        }
        assert!(
            !records
                .iter()
                .any(|r| r.name == "coder-shield" || r.name == "coder-rules-allow")
        );
    }
    #[test]
    fn c5_existing_check_and_unrelated_rules_do_not_reserve_output() {
        for rules in [
            json!([{"id":"r","apply":{"tools":{"references":["Read"]}}}]),
            json!([{"id":"r","apply":{"check":{"reference":"report"},"output":{"required_fields":["x"]}}}]),
        ] {
            let bp = resource("coder", json!({"rules":rules}));
            let mut records = vec![bp.clone()];
            reserve_rules(
                &mut records,
                &BTreeMap::from([("coder".into(), bp.clone())]),
                &[bp],
            );
            assert_eq!(records.len(), 1);
        }
        let bp = resource(
            "coder",
            json!({"check":"coder-output","rules":[{"id":"r","apply":{"output":{"required_fields":["x"]}}}]}),
        );
        let mut records = vec![bp.clone()];
        reserve_rules(
            &mut records,
            &BTreeMap::from([("coder".into(), bp.clone())]),
            &[bp],
        );
        assert_eq!(records.len(), 1);
    }
    #[test]
    fn c5_project_handle_target_and_rule_order_match_expansion() {
        let bp = resource("coder", json!({"handle":"writer"}));
        let mut owner = resource(
            "app",
            json!({"rules":{"$append":[{"id":"z","target":{"handle":"writer"},"apply":{"output":{"required_fields":["x"]}}},{"id":"a","target":{"role":"coder"},"apply":{"check":{"reference":"existing"}}}]}}),
        );
        owner.kind = "Project".into();
        let mut records = vec![bp.clone(), owner.clone()];
        reserve_rules(
            &mut records,
            &BTreeMap::from([("coder".into(), bp)]),
            &[owner],
        );
        assert_eq!(records.len(), 2);
    }
}
