//! IR17 origin projection for transformed surface contributions.
use crate::kernel::{MergeError, Origin, Tracked};
use iac_model::{Layer, SourceDocument};
use serde_json::Value;
use std::collections::BTreeMap;
pub fn under(path: &str, parent: &str) -> bool {
    path == parent
        || path
            .strip_prefix(parent)
            .is_some_and(|tail| tail.starts_with('.') || tail.starts_with('['))
}
pub fn lookup<'a>(origins: &'a BTreeMap<String, Origin>, path: &str) -> Option<&'a Origin> {
    origins
        .iter()
        .filter(|(p, _)| under(path, p))
        .max_by_key(|(p, _)| p.len())
        .map(|(_, o)| o)
}
/// Convert a validator's numeric array indexes to the schema-defined set keys.
/// Lists retain indexes; maps retain keys. This is evaluated against the final
/// value so sorting cannot attach a reference error to the wrong authored item.
pub fn diagnostic_path(kind: &str, value: &Value, path: &str) -> Option<String> {
    use plugness_ir::key_path::{Segment, parse, render};
    let root = iac_model::assets::schema(kind)?;
    let mut schema = root;
    let mut current = value;
    let mut parts = parse(path).ok()?;
    if parts.first() != Some(&Segment::Key("spec".into())) {
        return None;
    }
    for part in parts.iter_mut().skip(1) {
        schema = resolved(schema, root, current);
        match part {
            Segment::Key(key) => {
                schema = property(schema, key);
                current = current.get(key.as_str())?;
            }
            Segment::Selector(selector) => {
                if let Some(items) = current.as_array() {
                    let index = selector.parse::<usize>().ok()?;
                    let item = items.get(index)?;
                    if schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set") {
                        let key = schema
                            .get("x-plugness-unique-key")
                            .and_then(Value::as_str)
                            .and_then(|key| item.get(key))
                            .unwrap_or(item);
                        *selector = key
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| key.to_string());
                    }
                    schema = schema.get("items")?;
                    current = item;
                } else {
                    schema = property(schema, selector);
                    current = current.get(selector.as_str())?;
                }
            }
        }
    }
    render(&parts).ok()
}
fn escaped(key: &str) -> String {
    plugness_ir::key_path::render(&[plugness_ir::key_path::Segment::Key(key.into())]).unwrap()
}
fn element(path: &str, selector: &str) -> String {
    let mut parts = plugness_ir::key_path::parse(path).unwrap();
    parts.push(plugness_ir::key_path::Segment::Selector(selector.into()));
    plugness_ir::key_path::render(&parts).unwrap()
}
fn opaque(path: &str) -> bool {
    path == "spec.schema"
        || (path.starts_with("spec.tools[")
            && (path.ends_with("].input") || path.ends_with("].body")))
}
fn resolved<'a>(mut schema: &'a Value, root: &'a Value, value: &Value) -> &'a Value {
    for _ in 0..32 {
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            if let Some(target) = reference.strip_prefix('#').and_then(|p| root.pointer(p)) {
                schema = target;
                continue;
            }
        }
        if let Some(branches) = schema
            .get("oneOf")
            .or_else(|| schema.get("anyOf"))
            .and_then(Value::as_array)
        {
            if let Some(branch) = branches.iter().find(|branch| {
                branch
                    .pointer("/properties/type/const")
                    .is_some_and(|tag| value.get("type") == Some(tag))
                    || branch
                        .get("required")
                        .and_then(Value::as_array)
                        .is_some_and(|keys| {
                            !keys.is_empty()
                                && keys
                                    .iter()
                                    .all(|k| k.as_str().is_some_and(|k| value.get(k).is_some()))
                        })
            }) {
                schema = branch;
                continue;
            }
        }
        break;
    }
    schema
}
fn property<'a>(schema: &'a Value, key: &str) -> &'a Value {
    if let Some(found) = schema
        .get("properties")
        .and_then(|p| p.get(key))
        .or_else(|| schema.get("additionalProperties").filter(|p| p.is_object()))
        .or_else(|| {
            schema
                .get("patternProperties")
                .and_then(Value::as_object)
                .and_then(|p| p.values().next())
        })
    {
        return found;
    }
    for branches in ["oneOf", "anyOf", "allOf"] {
        if let Some(branches) = schema.get(branches).and_then(Value::as_array) {
            for branch in branches {
                let found = property(branch, key);
                if !found.is_null() {
                    return found;
                }
            }
        }
    }
    &Value::Null
}
pub fn track(kind: &str, source: &SourceDocument, value: Value) -> Tracked {
    let mut result = Tracked {
        value,
        origins: BTreeMap::new(),
    };
    let schema = iac_model::assets::schema(kind).unwrap();
    collect(
        &result.value,
        schema,
        schema,
        source,
        "spec",
        "spec",
        false,
        None,
        &mut result.origins,
    );
    result
}
#[allow(clippy::too_many_arguments)] // Recursive traversal carries both authored and emitted addresses.
fn collect(
    value: &Value,
    schema: &Value,
    root_schema: &Value,
    source: &SourceDocument,
    path: &str,
    source_path: &str,
    list_element: bool,
    converted: Option<&iac_model::contribution::Converted>,
    out: &mut BTreeMap<String, Origin>,
) {
    let schema = resolved(schema, root_schema, value);
    let position = converted
        .and_then(|c| {
            if list_element {
                c.positions.get(source_path)
            } else {
                c.key_positions
                    .get(source_path)
                    .or_else(|| c.positions.get(source_path))
            }
        })
        .copied()
        .unwrap_or_else(|| iac_model::position_at(&source.node, source_path, !list_element));
    let authored = converted
        .and_then(|c| c.source_paths.get(source_path))
        .filter(|p| p.as_str() != source_path)
        .map(String::as_str)
        .unwrap_or(path);
    let origin = match &source.layer {
        Layer::Pack(uri) => Origin {
            layer: "pack".into(),
            source: uri.clone(),
            key_path: Some(authored.into()),
            line: None,
            column: None,
        },
        Layer::Project => Origin {
            layer: if iac_model::field(&source.node, "kind").and_then(iac_model::scalar_text)
                == Some("Blueprint")
            {
                "blueprint".into()
            } else {
                "project".into()
            },
            source: source.file.clone(),
            key_path: None,
            line: Some(position.line),
            column: Some(position.column),
        },
    };
    // Duplicate set values keep the first writer, including its authored line.
    out.entry(path.into()).or_insert(origin);
    // JSON object keys are unrestricted, unlike IR17 key segments. The schema
    // boundary is atomic for merge and provenance; never descend into its data.
    if opaque(path) {
        return;
    }
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let child = format!("{path}.{}", escaped(k));
                let authored = format!("{source_path}.{}", escaped(k));
                let property = property(schema, k);
                collect(
                    v,
                    property,
                    root_schema,
                    source,
                    &child,
                    &authored,
                    false,
                    converted,
                    out,
                );
            }
        }
        Value::Array(items) => {
            let set = schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set");
            for (i, v) in items.iter().enumerate() {
                let selector = if set {
                    schema
                        .get("x-plugness-unique-key")
                        .and_then(Value::as_str)
                        .and_then(|k| v.get(k))
                        .unwrap_or(v)
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            schema
                                .get("x-plugness-unique-key")
                                .and_then(Value::as_str)
                                .and_then(|k| v.get(k))
                                .unwrap_or(v)
                                .to_string()
                        })
                } else {
                    i.to_string()
                };
                collect(
                    v,
                    schema.get("items").unwrap_or(&Value::Null),
                    root_schema,
                    source,
                    &element(path, &selector),
                    &format!("{source_path}[{i}]"),
                    true,
                    converted,
                    out,
                );
            }
        }
        _ => {}
    }
}
pub fn ensure_coverage(
    value: &Value,
    origins: &BTreeMap<String, Origin>,
    path: &str,
) -> Result<(), MergeError> {
    coverage(value, origins, path, &Value::Null, &Value::Null)
}
/// Validate emitted leaves using schema-defined set selectors, not array indexes.
pub fn ensure_resource_coverage(
    kind: &str,
    value: &Value,
    origins: &BTreeMap<String, Origin>,
) -> Result<(), MergeError> {
    let schema = iac_model::assets::schema(kind).unwrap_or(&Value::Null);
    coverage(value, origins, "spec", schema, schema)
}
fn coverage(
    value: &Value,
    origins: &BTreeMap<String, Origin>,
    path: &str,
    schema: &Value,
    root: &Value,
) -> Result<(), MergeError> {
    if opaque(path) {
        return lookup(origins, path).map(|_| ()).ok_or_else(|| MergeError {
            code: "missing_origin",
            key_path: path.into(),
            message: "opaque value lacks origin".into(),
            origins: Vec::new(),
        });
    }
    let schema = resolved(schema, root, value);
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (k, v) in map {
                coverage(
                    v,
                    origins,
                    &format!("{path}.{}", escaped(k)),
                    property(schema, k),
                    root,
                )?;
            }
            return Ok(());
        }
        Value::Array(items) if !items.is_empty() => {
            for (i, v) in items.iter().enumerate() {
                let selector =
                    if schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set") {
                        let label = schema
                            .get("x-plugness-unique-key")
                            .and_then(Value::as_str)
                            .and_then(|k| v.get(k))
                            .unwrap_or(v);
                        label
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| label.to_string())
                    } else {
                        i.to_string()
                    };
                coverage(
                    v,
                    origins,
                    &element(path, &selector),
                    schema.get("items").unwrap_or(&Value::Null),
                    root,
                )?;
            }
            return Ok(());
        }
        _ => {}
    }
    if lookup(origins, path).is_none() {
        return Err(MergeError {
            code: "missing_origin",
            key_path: path.into(),
            message: "emitted value lacks origin".into(),
            origins: Vec::new(),
        });
    }
    Ok(())
}
pub fn track_converted(
    kind: &str,
    source: &SourceDocument,
    converted: iac_model::contribution::Converted,
) -> Tracked {
    let mut origins = BTreeMap::new();
    collect(
        &converted.value,
        iac_model::assets::schema(kind).unwrap(),
        iac_model::assets::schema(kind).unwrap(),
        source,
        "spec",
        "spec",
        false,
        Some(&converted),
        &mut origins,
    );
    Tracked {
        value: converted.value,
        origins,
    }
}
