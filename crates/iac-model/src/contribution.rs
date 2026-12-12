//! Validation of partial pre-merge contributions; final resources use full mode.
use crate::{Diagnostic, field};
use iac_syntax::{Node, Position, Scalar, ScalarKind, Style, Value as Ast};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Converted {
    pub value: Value,
    /// Converted paths, including list selector aliases, to authored value positions.
    pub positions: BTreeMap<String, Position>,
    /// Converted paths to the mapping key which introduced the value.
    pub key_positions: BTreeMap<String, Position>,
    /// Converted paths to authored paths; set selectors are canonicalized by merge.
    pub source_paths: BTreeMap<String, String>,
}
fn escape(key: &str) -> String {
    key.chars()
        .flat_map(|c| {
            if matches!(c, '.' | '[' | ']' | '\\') {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}
fn paths(
    node: &Node,
    path: &str,
    values: &mut BTreeMap<usize, String>,
    keys: &mut BTreeMap<usize, String>,
) {
    values
        .entry(node.position.offset)
        .or_insert_with(|| path.into());
    match &node.value {
        Ast::Mapping(items) => {
            for (k, v) in items {
                let name = crate::scalar_text(k).unwrap_or("");
                let next = format!("{path}.{}", escape(name));
                keys.insert(k.position.offset, next.clone());
                paths(v, &next, values, keys);
            }
        }
        Ast::Sequence(items) => {
            for (i, v) in items.iter().enumerate() {
                paths(v, &format!("{path}[{i}]"), values, keys);
            }
        }
        _ => {}
    }
}
pub fn validate_contribution(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
) -> Result<Value, Vec<Diagnostic>> {
    validate_tracked_contribution(kind, name, spec, file).map(|r| r.value)
}
pub fn validate_tracked_contribution(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
) -> Result<Converted, Vec<Diagnostic>> {
    convert_contribution(kind, name, spec, file, false)
}
/// Merge-only conversion: collection shape errors are diagnosed against the
/// lower layer by merge, or by mandatory final merged-resource validation.
pub fn convert_for_merge(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
) -> Result<Converted, Vec<Diagnostic>> {
    convert_contribution(kind, name, spec, file, true)
}
fn convert_contribution(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
    merge_shapes: bool,
) -> Result<Converted, Vec<Diagnostic>> {
    // Explicit YAML absence is authoring-only. Keep a null marker through
    // layering so an inherited default can be cleared; final IR never has null.
    let absent_default = kind == "Project" && field(spec, "default_domain")
        .is_some_and(|node| matches!(&node.value, Ast::Scalar(value) if matches!(value.kind, ScalarKind::Null)));
    if absent_default {
        let mut cleaned = spec.clone();
        if let Ast::Mapping(items) = &mut cleaned.value { items.retain(|(key, _)| crate::scalar_text(key) != Some("default_domain")); }
        let mut converted = convert_contribution(kind, name, &cleaned, file, merge_shapes)?;
        converted.value["default_domain"] = Value::Null;
        let position = field(spec, "default_domain").unwrap().position;
        converted.positions.insert("spec.default_domain".into(), position);
        converted.key_positions.insert("spec.default_domain".into(), position);
        converted.source_paths.insert("spec.default_domain".into(), "spec.default_domain".into());
        return Ok(converted);
    }
    // Connector's core validator dispatches on type before walking any field.
    // When type is inherited, try only branches declaring all supplied fields,
    // so a missing discriminator never suppresses validation of provided values.
    let mut result = if kind == "Connector"
        && field(spec, "type").is_none()
        && matches!(spec.value, Ast::Mapping(_))
    {
        connector_without_type(name, spec, file)?
    } else {
        crate::validation::validate_merge_mode(kind, name, spec, file, false, true, merge_shapes)?
    };
    let mut values = BTreeMap::new();
    let mut keys = BTreeMap::new();
    paths(spec, "spec", &mut values, &mut keys);
    for (path, position) in &result.positions {
        let original = result
            .key_positions
            .get(path)
            .and_then(|p| keys.get(&p.offset))
            .or_else(|| values.get(&position.offset));
        result.source_paths.insert(
            path.clone(),
            original.cloned().unwrap_or_else(|| path.clone()),
        );
    }
    Ok(result)
}
fn connector_without_type(
    name: &str,
    spec: &Node,
    file: &str,
) -> Result<Converted, Vec<Diagnostic>> {
    let schema = crate::assets::schema("Connector").expect("embedded Connector");
    let branches = schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(Value::as_array)
        .expect("Connector branches");
    let Ast::Mapping(entries) = &spec.value else {
        unreachable!()
    };
    let mut best: Option<Vec<Diagnostic>> = None;
    let mut recognized = std::collections::BTreeSet::new();
    for branch in branches {
        let Some(properties) = branch.get("properties").and_then(Value::as_object) else {
            continue;
        };
        recognized.extend(properties.keys().cloned());
        if !entries
            .iter()
            .all(|(k, _)| crate::scalar_text(k).is_some_and(|k| properties.contains_key(k)))
        {
            continue;
        }
        let Some(discriminator) = properties
            .get("type")
            .and_then(|v| v.get("const"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let mut augmented = spec.clone();
        let Ast::Mapping(items) = &mut augmented.value else {
            unreachable!()
        };
        let string = |s: &str| Node {
            position: spec.position,
            style: Style::Plain,
            value: Ast::Scalar(Scalar {
                text: s.into(),
                kind: ScalarKind::String,
                source_segments: Vec::new(),
            }),
        };
        items.push((string("type"), string(discriminator)));
        match crate::validation::validate_mode("Connector", name, &augmented, file, false, true) {
            Ok(mut result) => {
                result.value.as_object_mut().unwrap().remove("type");
                result.positions.remove("spec.type");
                result.key_positions.remove("spec.type");
                return Ok(result);
            }
            Err(errors) => {
                if best.as_ref().is_none_or(|old| errors.len() < old.len()) {
                    best = Some(errors)
                }
            }
        }
    }
    if let Some(errors) = best {
        return Err(errors);
    }
    let mut errors = Vec::new();
    for (key, _) in entries {
        let k = crate::scalar_text(key).unwrap_or("");
        if !recognized.contains(k) {
            errors.push(Diagnostic::new(
                "PLG-3104",
                file,
                format!("spec.{}", escape(k)),
                format!("unknown Connector key {k}"),
                key.position,
            ));
        }
    }
    if errors.is_empty() {
        errors.push(Diagnostic::new(
            "PLG-3114",
            file,
            "spec",
            "no Connector type permits this field combination",
            spec.position,
        ));
    }
    Err(errors)
}
