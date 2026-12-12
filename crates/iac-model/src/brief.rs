//! Frontend Brief forms and instance values. Defaults are read, never inserted.
use crate::{Diagnostic, Layer, Resource, position_at};
use iac_syntax::Node;
use serde_json::Value;
use std::collections::BTreeMap;

fn defaults(field: &str) -> &'static Value {
    crate::assets::schema("Brief")
        .expect("embedded Brief schema")
        .pointer(&format!("/oneOf/0/properties/{field}/default"))
        .expect("embedded Brief default")
}

fn names(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// Check the complete form and mandatory declarations. `source` is the spec node.
/// Partial contribution validation must defer this until the merge is complete.
pub fn validate_spec(spec: &Value, file: &str, source: &Node) -> Vec<Diagnostic> {
    let Some(object) = spec.as_object() else {
        return Vec::new();
    };
    let template = object.contains_key("template");
    let instance = object.contains_key("from");
    let mixed = if instance {
        ["required", "optional", "types", "template", "references"]
            .iter()
            .any(|key| object.contains_key(*key))
    } else {
        template && object.contains_key("values")
    };
    if template == instance || mixed {
        return vec![Diagnostic::new(
            "PLG-3114",
            file,
            "spec",
            "spec is not allowed here: a Brief is a template or an instance",
            source.position,
        )];
    }
    if let Some(required) = object
        .get("required")
        .filter(|value| template && value.is_array())
    {
        let supplied = names(required);
        if names(defaults("required"))
            .iter()
            .any(|name| !supplied.contains(name))
        {
            return vec![Diagnostic::new(
                "PLG-3107",
                file,
                "spec.required",
                "spec.required: value violates required names",
                position_at(source, "required", false),
            )];
        }
    }
    Vec::new()
}

pub fn validate_local(resource: &Resource) -> Vec<Diagnostic> {
    if resource.kind != "Brief" {
        return Vec::new();
    }
    validate_spec(
        &resource.spec,
        &resource.file,
        crate::field(&resource.source, "spec").unwrap_or(&resource.source),
    )
}

fn error(
    resource: &Resource,
    code: &'static str,
    path: &str,
    message: String,
    key: bool,
) -> Diagnostic {
    Diagnostic::new(
        code,
        &resource.file,
        path,
        message,
        position_at(&resource.source, path, key),
    )
}

fn path(name: &str) -> String {
    let escaped: String = name
        .chars()
        .flat_map(|ch| {
            if matches!(ch, '.' | '[' | ']' | '\\') {
                vec!['\\', ch]
            } else {
                vec![ch]
            }
        })
        .collect();
    format!("spec.values.{escaped}")
}

fn value_type(value: &Value, expected: &str) -> bool {
    match expected {
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "boolean" => value.is_boolean(),
        "list" => value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string)),
        _ => false,
    }
}

fn standard_constraint(name: &str, value: &Value) -> Option<&'static str> {
    let valid = match name {
        "task_id" => value.as_str().is_some_and(|text| {
            (1..=64).contains(&text.len())
                && text.as_bytes()[0].is_ascii_alphanumeric()
                && text
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
        }),
        "goal" => value.as_str().is_some_and(|text| !text.is_empty()),
        "done_criteria" => value.as_array().is_some_and(|items| {
            !items.is_empty()
                && items
                    .iter()
                    .all(|item| item.as_str().is_some_and(|text| !text.is_empty()))
        }),
        "base_commit" => value.as_str().is_some_and(|text| {
            matches!(text, "HEAD" | "none")
                || (matches!(text.len(), 40 | 64) && text.bytes().all(|c| c.is_ascii_hexdigit()))
        }),
        _ => return None,
    };
    (!valid).then_some(match name {
        "task_id" => "task_id format",
        "goal" => "non-empty goal",
        "done_criteria" => "non-empty done_criteria strings",
        _ => "base_commit format",
    })
}

/// Validate instances against the effective resource catalog. Project resources
/// shadow supplied pack resources, matching explicit reference resolution.
/// Call after merging contributions; this does not fetch packs or render text.
pub fn validate_instances(resources: &[Resource]) -> Vec<Diagnostic> {
    let mut catalog = BTreeMap::new();
    for project in [false, true] {
        for resource in resources {
            if resource.name == "pack-defaults" && matches!(resource.layer, Layer::Pack(_)) {
                continue;
            }
            if matches!(resource.layer, Layer::Project) == project {
                catalog.insert((resource.kind.as_str(), resource.name.as_str()), resource);
            }
        }
    }
    let mut errors = Vec::new();
    for resource in resources.iter().filter(|resource| resource.kind == "Brief") {
        let Some(from) = resource.spec.get("from").and_then(Value::as_str) else {
            continue;
        };
        let Some(template) = catalog.get(&("Brief", from)).filter(|target| {
            target.spec.get("template").is_some() && target.spec.get("from").is_none()
        }) else {
            let actual = catalog.get(&("Brief", from)).copied().or_else(|| {
                catalog
                    .iter()
                    .find(|((_, name), _)| *name == from)
                    .map(|(_, r)| *r)
            });
            let exists = actual.is_some();
            let code = if exists { "PLG-4003" } else { "PLG-4001" };
            let message = if exists {
                let actual_kind = actual
                    .map(|r| {
                        if r.kind == "Brief" && r.spec.get("from").is_some() {
                            "Brief instance"
                        } else {
                            r.kind.as_str()
                        }
                    })
                    .expect("existing target");
                format!(
                    "\"{from}\" referenced at spec.from is a {actual_kind}, expected Brief template"
                )
            } else {
                format!("Brief template \"{from}\" referenced at spec.from does not exist")
            };
            let mut diagnostic = error(resource, code, "spec.from", message, false);
            if !exists {
                diagnostic.hint = Some(crate::hints::reference_hint(
                    from,
                    &catalog
                        .iter()
                        .filter(|((kind, _), target)| {
                            *kind == "Brief" && target.spec.get("template").is_some()
                        })
                        .map(|((_, name), _)| (*name).to_owned())
                        .collect::<Vec<_>>(),
                ));
            }
            errors.push(diagnostic);
            continue;
        };
        let Some(values) = resource.spec.get("values").and_then(Value::as_object) else {
            continue;
        };
        let required = names(
            template
                .spec
                .get("required")
                .unwrap_or_else(|| defaults("required")),
        );
        let optional = names(template.spec.get("optional").unwrap_or(&Value::Null));
        let candidates = required
            .iter()
            .chain(&optional)
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>();
        for name in &required {
            if !values.contains_key(*name) {
                errors.push(error(
                    resource,
                    "PLG-3105",
                    &path(name),
                    format!("required key \"{name}\" is missing in Brief.spec.values"),
                    false,
                ));
            }
        }
        for (name, value) in values {
            if !required.contains(&name.as_str()) && !optional.contains(&name.as_str()) {
                let mut diagnostic = error(
                    resource,
                    "PLG-3104",
                    &path(name),
                    format!("unknown key \"{name}\" in Brief.spec.values"),
                    true,
                );
                diagnostic.hint = Some(crate::hints::unknown_key(name, &candidates));
                errors.push(diagnostic);
                continue;
            }
            let expected = template
                .spec
                .get("types")
                .and_then(|types| types.get(name))
                .and_then(Value::as_str)
                .or_else(|| defaults("types").get(name).and_then(Value::as_str))
                .unwrap_or("string");
            if !value_type(value, expected) {
                errors.push(error(
                    resource,
                    "PLG-3106",
                    &path(name),
                    format!("{}: expected {expected}", path(name)),
                    false,
                ));
                continue;
            }
            if let Some(constraint) = standard_constraint(name, value) {
                errors.push(error(
                    resource,
                    "PLG-3107",
                    &path(name),
                    format!("{}: value {value} violates {constraint}", path(name)),
                    false,
                ));
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn resource(name: &str, spec: Value) -> Resource {
        let source = json!({"apiVersion":"plugness/v1alpha1","kind":"Brief","metadata":{"name":name},"spec":spec});
        let parsed = iac_syntax::parse(source.to_string().as_bytes());
        let node = parsed.documents.into_iter().next().unwrap();
        Resource {
            kind: "Brief".into(),
            name: name.into(),
            spec,
            file: format!("{name}.yaml"),
            position: node.position,
            source: node,
            layer: Layer::Project,
        }
    }
    fn values() -> Value {
        json!({"task_id":"t-1","goal":"g","done_criteria":["ok"],"base_commit":"HEAD"})
    }
    fn pair(values: Value) -> Vec<Resource> {
        vec![
            resource("t", json!({"template":"{{goal}}"})),
            resource("i", json!({"from":"t","values":values})),
        ]
    }

    #[test]
    fn yf_brf_07_09_complete_forms_and_required_names() {
        for spec in [
            json!({}),
            json!({"required":[]}),
            json!({"template":"x","from":"t"}),
            json!({"template":"x","values":{}}),
            json!({"from":"t","optional":[]}),
        ] {
            assert_eq!(validate_local(&resource("t", spec))[0].code, "PLG-3114");
        }
        assert_eq!(
            validate_local(&resource("t", json!({"template":"x","required":["goal"]})))[0].code,
            "PLG-3107"
        );
        assert!(validate_local(&resource("t", json!({"template":"x"}))).is_empty());
        assert!(validate_local(&resource("i", json!({"from":"t","values":values()}))).is_empty());
    }

    #[test]
    fn yf_brf_08_13_missing_unknown_and_type_checks_are_aggregated() {
        let mut v = values();
        v.as_object_mut().unwrap().remove("goal");
        v["gol"] = json!("g");
        v["done_criteria"] = json!("x");
        v["task_id"] = json!(123);
        let errors = validate_instances(&pair(v));
        assert!(
            errors
                .iter()
                .any(|e| e.code == "PLG-3105" && e.key_path == "spec.values.goal")
        );
        assert!(
            errors.iter().any(
                |e| e.code == "PLG-3104" && e.hint.as_deref() == Some("did you mean \"goal\"?")
            )
        );
        assert_eq!(errors.iter().filter(|e| e.code == "PLG-3106").count(), 2);
    }

    #[test]
    fn yf_brf_08_declared_types_defaults_and_pack_precedence() {
        let mut resources = pair(values());
        resources[0].layer = Layer::Pack("p".into());
        resources[0].spec["optional"] = json!(["n", "b", "s", "xs"]);
        resources[0].spec["types"] = json!({"n":"integer","b":"boolean","xs":"list"});
        resources[1].spec["values"]["n"] = json!(3);
        resources[1].spec["values"]["b"] = json!(true);
        resources[1].spec["values"]["s"] = json!("3");
        resources[1].spec["values"]["xs"] = json!([]);
        assert!(validate_instances(&resources).is_empty());
        resources[1].spec["values"]["n"] = json!("3");
        assert_eq!(validate_instances(&resources)[0].code, "PLG-3106");
        resources.insert(0, resource("t", json!({"template":"x"})));
        assert!(
            validate_instances(&resources)
                .iter()
                .any(|e| e.code == "PLG-3104")
        );
    }

    #[test]
    fn yf_brf_08_reference_failures_and_instance_targets() {
        let mut resources = pair(values());
        resources[1].spec["from"] = json!("none");
        assert_eq!(validate_instances(&resources)[0].code, "PLG-4001");
        resources[1].spec["from"] = json!("i");
        assert_eq!(validate_instances(&resources)[0].code, "PLG-4003");
        resources[0].kind = "Policy".into();
        resources[1].spec["from"] = json!("t");
        assert_eq!(validate_instances(&resources)[0].code, "PLG-4003");
    }

    #[test]
    fn yf_brf_10_default_value_boundaries() {
        for (name, invalid) in [
            ("task_id", json!("a".repeat(65))),
            ("task_id", json!("../x")),
            ("task_id", json!(".x")),
            ("goal", json!("")),
            ("done_criteria", json!([])),
            ("done_criteria", json!([""])),
            ("base_commit", json!("a".repeat(41))),
            ("base_commit", json!("HEAD~1")),
        ] {
            let mut v = values();
            v[name] = invalid;
            assert!(
                validate_instances(&pair(v))
                    .iter()
                    .any(|e| e.code == "PLG-3107"),
                "{name}"
            );
        }
        for commit in ["HEAD".into(), "none".into(), "a".repeat(40), "F".repeat(64)] {
            let mut v = values();
            v["base_commit"] = json!(commit);
            v["task_id"] = json!("a".repeat(64));
            assert!(validate_instances(&pair(v)).is_empty());
        }
    }

    #[test]
    fn yf_brf_11_head_and_quoted_numbers_are_preserved_without_defaults() {
        let mut v = values();
        v["task_id"] = json!("123");
        let resources = pair(v);
        let before = resources.iter().map(|r| r.spec.clone()).collect::<Vec<_>>();
        assert!(validate_instances(&resources).is_empty());
        assert_eq!(
            before,
            resources.iter().map(|r| r.spec.clone()).collect::<Vec<_>>()
        );
        assert_eq!(resources[1].spec["values"]["base_commit"], "HEAD");
        assert!(resources[0].spec.get("required").is_none());
    }

    #[test]
    fn yf_brf_08_values_errors_keep_authored_key_and_value_coordinates() {
        let mut resources = pair(values());
        let yaml = "spec:\n  from: t\n  values:\n    task_id: 123\n    goal: g\n    done_criteria: [ok]\n    base_commit: HEAD\n    gol: x\n";
        resources[1].source = iac_syntax::parse(yaml.as_bytes()).documents.remove(0);
        resources[1].spec["values"]["task_id"] = json!(123);
        resources[1].spec["values"]["gol"] = json!("x");
        let errors = validate_instances(&resources);
        let unknown = errors.iter().find(|e| e.code == "PLG-3104").unwrap();
        assert_eq!((unknown.position.line, unknown.position.column), (8, 5));
        let typed = errors.iter().find(|e| e.code == "PLG-3106").unwrap();
        assert_eq!((typed.position.line, typed.position.column), (4, 14));
    }
    #[test]
    fn yf_brf_08_c5_partial_template_waits_for_effective_instance_validation() {
        let mut base = resource("t", json!({"template":"{{goal}}"}));
        base.layer = Layer::Pack("test@1".into());
        let partial = resource("t", json!({"references":["file://docs/a.md"]}));
        let instance = resource("i", json!({"from":"t","values":values()}));
        let contributions = vec![base.clone(), partial, instance.clone()];
        assert!(crate::references::validate_contributions(&contributions).is_empty());
        base.layer = Layer::Project;
        base.spec["references"] = json!(["file://docs/a.md"]);
        let mut effective = vec![base, instance];
        assert!(crate::references::validate(&effective).is_empty());
        effective[1].spec["values"]
            .as_object_mut()
            .unwrap()
            .remove("goal");
        assert!(
            crate::references::validate(&effective)
                .iter()
                .any(|e| e.code == "PLG-3105")
        );
        effective[1].spec["from"] = json!("absent");
        assert!(
            crate::references::validate_contributions(&effective)
                .iter()
                .any(|e| e.code == "PLG-4001")
        );
    }
}
