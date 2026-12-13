//! File-reference expansion and the loader's narrow typed-string contracts.
//! No environment or secret-store access. Full schema validation belongs to C3.
use crate::{Context, LoadError};
use iac_syntax::{Node, Scalar, ScalarKind, Style, Value};
use serde_json::Value as Json;
use std::{collections::BTreeMap, sync::OnceLock};

pub const ENV_HINT: &str = "environment variables are not interpolated; use secret://name";

/// Apply the no-interpolation rule after a caller has selected a schema type.
pub fn validate_pattern_value(
    type_name: &str,
    value: &str,
    key_path: &str,
) -> Result<(), LoadError> {
    if matches!(
        type_name,
        "Name" | "ProjectPath" | "Url" | "HostPattern" | "Duration"
    ) && value.contains("${")
    {
        let mut error = LoadError::new(
            "PLG-3107",
            key_path,
            format!("{key_path}: environment variables are not interpolated"),
        );
        error.hint = Some(ENV_HINT.into());
        return Err(error);
    }
    Ok(())
}

pub fn validate_secret_ref(value: &str, key_path: &str) -> Result<(), LoadError> {
    let valid = value.strip_prefix("secret://").is_some_and(|name| {
        (1..=64).contains(&name.len())
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    });
    if valid {
        Ok(())
    } else {
        // YF-DGN-04 forbids echoing a malformed SecretRef's content.
        Err(LoadError::new(
            "PLG-3107",
            key_path,
            format!("{key_path}: value \"<redacted>\" violates SecretRef"),
        ))
    }
}

fn scalar(node: &Node) -> Option<&str> {
    match &node.value {
        Value::Scalar(value) => Some(&value.text),
        _ => None,
    }
}
fn member<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    let Value::Mapping(entries) = &node.value else {
        return None;
    };
    entries
        .iter()
        .find_map(|(key, value)| (scalar(key) == Some(name)).then_some(value))
}

// Keep exact core type selection without copying hundreds of field paths.
// These assets are embedded at compile time; the loader never opens them at run time.
fn schemas() -> &'static BTreeMap<&'static str, Json> {
    static SCHEMAS: OnceLock<BTreeMap<&'static str, Json>> = OnceLock::new();
    SCHEMAS.get_or_init(|| {
        macro_rules! schema {
            ($name:literal) => {
                (
                    $name,
                    include_str!(concat!(
                        "../../../.sdk/spec/ir/",
                        $name,
                        ".schema.json"
                    )),
                )
            };
        }
        [
            schema!("Project"),
            schema!("Blueprint"),
            schema!("Policy"),
            schema!("Shield"),
            schema!("Brief"),
            schema!("Check"),
            schema!("Connector"),
            schema!("Egress"),
            schema!("Routes"),
            schema!("Budget"),
            schema!("Operations"),
            schema!("Knowledge"),
            schema!("Cache"),
            schema!("Watch"),
            schema!("Extension"),
        ]
        .into_iter()
        .map(|(name, text)| {
            (
                name,
                serde_json::from_str(text).expect("embedded core schema is valid JSON"),
            )
        })
        .collect()
    })
}

// Published core `if` clauses select by required members and scalar const/enum.
// This selects annotations only; it is not the C3 schema validator.
fn condition_matches(node: &Node, condition: &Json) -> bool {
    let equals = |literal: &Json| match (&node.value, literal) {
        (Value::Scalar(s), Json::String(value)) => s.kind == ScalarKind::String && s.text == *value,
        (Value::Scalar(s), Json::Bool(value)) => s.kind == ScalarKind::Boolean(*value),
        (Value::Scalar(s), Json::Null) => s.kind == ScalarKind::Null,
        (Value::Scalar(s), Json::Number(value)) => value
            .as_i64()
            .is_some_and(|n| s.kind == ScalarKind::Integer(n)),
        _ => false,
    };
    if condition.get("const").is_some_and(|value| !equals(value)) {
        return false;
    }
    if condition
        .get("enum")
        .and_then(Json::as_array)
        .is_some_and(|values| !values.iter().any(equals))
    {
        return false;
    }
    if condition
        .get("required")
        .and_then(Json::as_array)
        .is_some_and(|names| {
            names
                .iter()
                .filter_map(Json::as_str)
                .any(|name| member(node, name).is_none())
        })
    {
        return false;
    }
    if let Some(properties) = condition.get("properties").and_then(Json::as_object) {
        for (name, child_condition) in properties {
            if let Some(child) = member(node, name) {
                if !condition_matches(child, child_condition) {
                    return false;
                }
            }
        }
    }
    true
}

fn typed_strings(
    node: &Node,
    schema: &Json,
    root: &Json,
    path: &str,
    depth: usize,
) -> Result<(), LoadError> {
    // Fixed trusted schemas contain local references; bound traversal defensively.
    if depth > 96 {
        return Err(LoadError::new(
            "PLG-3107",
            path,
            "typed schema traversal depth exceeded",
        ));
    }
    let mut errors = None;
    if let Some(reference) = schema.get("$ref").and_then(Json::as_str) {
        if let Some(target) = reference.strip_prefix('#').and_then(|p| root.pointer(p)) {
            if let Err(error) = typed_strings(node, target, root, path, depth + 1) {
                crate::append_error(&mut errors, error);
            }
        }
    }
    if let (Some(value), Some(type_name)) = (
        scalar(node),
        schema.get("x-plugness-type").and_then(Json::as_str),
    ) {
        if let Err(mut error) = validate_pattern_value(type_name, value, path) {
            error.position = Some(Box::new(node.position));
            crate::append_error(&mut errors, error);
        }
        if type_name == "SecretRef" {
            if let Err(mut error) = validate_secret_ref(value, path) {
                error.position = Some(Box::new(node.position));
                crate::append_error(&mut errors, error);
            }
        }
    }
    for union in ["allOf", "anyOf", "oneOf"] {
        if let Some(branches) = schema.get(union).and_then(Json::as_array) {
            for branch in branches {
                if let Err(error) = typed_strings(node, branch, root, path, depth + 1) {
                    crate::append_error(&mut errors, error);
                }
            }
        }
    }
    if let Some(condition) = schema.get("if") {
        let selected = if condition_matches(node, condition) {
            "then"
        } else {
            "else"
        };
        if let Some(branch) = schema.get(selected) {
            if let Err(error) = typed_strings(node, branch, root, path, depth + 1) {
                crate::append_error(&mut errors, error);
            }
        }
    }
    match &node.value {
        Value::Mapping(entries) => {
            for (key, value) in entries {
                let Some(name) = scalar(key) else { continue };
                let child_path = format!("{path}.{name}");
                if let Some(key_schema) = schema.get("propertyNames") {
                    if let Err(error) = typed_strings(key, key_schema, root, &child_path, depth + 1)
                    {
                        crate::append_error(&mut errors, error);
                    }
                }
                if let Some(child_schema) = schema.get("properties").and_then(|p| p.get(name)) {
                    if let Err(error) =
                        typed_strings(value, child_schema, root, &child_path, depth + 1)
                    {
                        crate::append_error(&mut errors, error);
                    }
                } else if let Some(patterns) =
                    schema.get("patternProperties").and_then(Json::as_object)
                {
                    // Published core map schemas use one catch-all value contract.
                    for child_schema in patterns.values() {
                        if let Err(error) =
                            typed_strings(value, child_schema, root, &child_path, depth + 1)
                        {
                            crate::append_error(&mut errors, error);
                        }
                    }
                } else if let Some(child_schema) =
                    schema.get("additionalProperties").filter(|v| v.is_object())
                {
                    if let Err(error) =
                        typed_strings(value, child_schema, root, &child_path, depth + 1)
                    {
                        crate::append_error(&mut errors, error);
                    }
                }
            }
        }
        Value::Sequence(items) => {
            if let Some(item_schema) = schema.get("items") {
                for (index, item) in items.iter().enumerate() {
                    if let Err(error) = typed_strings(
                        item,
                        item_schema,
                        root,
                        &format!("{path}[{index}]"),
                        depth + 1,
                    ) {
                        crate::append_error(&mut errors, error);
                    }
                }
            }
        }
        Value::Scalar(_) => {}
    }
    if let Some(error) = errors {
        return Err(error);
    }
    Ok(())
}

fn single_line(node: &Node, source: &str) -> bool {
    let Some(value) = scalar(node) else {
        return false;
    };
    if value.contains(['\r', '\n']) {
        return false;
    }
    let Some(raw) = source.get(node.position.offset..) else {
        return false;
    };
    match node.style {
        Style::Plain => {
            let line = raw.split(['\r', '\n']).next().unwrap_or("");
            // A folded plain continuation changes the decoded value; only the
            // first physical line must contain the entire reference lexeme.
            line.starts_with(value)
                && line[value.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| c.is_whitespace() || matches!(c, ',' | ']' | '}'))
        }
        Style::SingleQuoted | Style::DoubleQuoted => {
            let bytes = raw.as_bytes();
            let quote = if node.style == Style::SingleQuoted {
                b'\''
            } else {
                b'"'
            };
            if bytes.first() != Some(&quote) {
                return false;
            }
            let mut i = 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\r' | b'\n' => return false,
                    b'\\' if quote == b'"' => {
                        if bytes.get(i + 1).is_some_and(|b| matches!(b, b'\r' | b'\n')) {
                            return false;
                        }
                        i += 2;
                    }
                    b if b == quote => {
                        if quote == b'\'' && bytes.get(i + 1) == Some(&quote) {
                            i += 2;
                        } else {
                            return true;
                        }
                    }
                    _ => i += 1,
                }
            }
            false
        }
        _ => false,
    }
}

fn field_path(parts: &[String]) -> String {
    parts.join(".")
}
fn data_reference(kind: &str, parts: &[String]) -> bool {
    if !matches!(kind, "Blueprint" | "Project") {
        return false;
    }
    // Surface arrays may use append/prepend wrappers. These operation names
    // are recognized only in the two known list slots, never stripped globally.
    let mut index = 0;
    for expected in ["spec", "rules"] {
        if parts.get(index).map(String::as_str) != Some(expected) {
            return false;
        }
        index += 1;
    }
    if parts
        .get(index)
        .is_some_and(|s| matches!(s.as_str(), "$append" | "$prepend"))
    {
        index += 1;
    }
    if !parts.get(index).is_some_and(|s| s.starts_with('[')) {
        return false;
    }
    index += 1;
    for expected in ["apply", "context", "references"] {
        if parts.get(index).map(String::as_str) != Some(expected) {
            return false;
        }
        index += 1;
    }
    if parts
        .get(index)
        .is_some_and(|s| matches!(s.as_str(), "$append" | "$prepend"))
    {
        index += 1;
    }
    parts.get(index).is_some_and(|s| s.starts_with('[')) && index + 1 == parts.len()
}
fn expand(
    node: &mut Node,
    kind: &str,
    parts: &mut Vec<String>,
    context: &mut Context,
) -> Result<(), LoadError> {
    let position = node.position;
    expand_one(node, kind, parts, context).map_err(|mut error| {
        if error.position.is_none() {
            error.position = Some(Box::new(position));
        }
        error
    })
}
fn expand_one(
    node: &mut Node,
    kind: &str,
    parts: &mut Vec<String>,
    context: &mut Context,
) -> Result<(), LoadError> {
    // ENV-17: opaque payloads are JSON data, not surface syntax. Only the
    // whole Check.schema scalar may be an LDR-15 file reference.
    let check_schema = kind == "Check" && parts.as_slice() == ["spec", "schema"];
    let connector_payload = kind == "Connector"
        && parts.len() == 4
        && parts[0] == "spec"
        && parts[1] == "tools"
        && parts[2].starts_with('[')
        && matches!(parts[3].as_str(), "input" | "body");
    if connector_payload || (check_schema && scalar(node).is_none()) {
        return Ok(());
    }
    if let Some(uri) = scalar(node).filter(|s| s.starts_with("file://")) {
        let path = uri[7..].to_owned();
        if data_reference(kind, parts) {
            validate_pattern_value("ProjectPath", &path, &field_path(parts))?;
            context.check_readable(&path)?;
            return Ok(());
        }
        if !single_line(node, &context.source) {
            return Ok(());
        }
        validate_pattern_value("ProjectPath", &path, &field_path(parts))?;
        let field = if parts.len() == 2 && parts[0] == "spec" {
            parts[1].as_str()
        } else {
            ""
        };
        match (kind, field) {
            ("Blueprint", "instructions") | ("Brief", "template") => {
                let bytes = context.read(&path, 65_536)?;
                let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
                let text = std::str::from_utf8(bytes).map_err(|e| {
                    LoadError::new(
                        "PLG-2007",
                        &path,
                        format!("invalid UTF-8 at byte {}", e.valid_up_to()),
                    )
                })?;
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                node.value = Value::Scalar(Scalar {
                    text: normalized,
                    kind: ScalarKind::String,
                    source_segments: Vec::new(),
                });
            }
            ("Check", "schema") | ("Budget", "pricing") => {
                let bytes = context.read(&path, iac_syntax::MAX_BYTES)?;
                let mut parsed = iac_syntax::parse(&bytes);
                if let Some(diagnostic) = parsed.diagnostics.first() {
                    let mut error = LoadError::new(diagnostic.code, &path, &diagnostic.message);
                    error.position = Some(Box::new(diagnostic.position));
                    error.related = parsed
                        .diagnostics
                        .iter()
                        .skip(1)
                        .map(|d| {
                            let mut error = LoadError::new(d.code, &path, &d.message);
                            error.position = Some(Box::new(d.position));
                            error
                        })
                        .collect();
                    return Err(error);
                }
                if parsed.documents.len() != 1
                    || !matches!(parsed.documents[0].value, Value::Mapping(_))
                {
                    return Err(LoadError::new(
                        "PLG-2008",
                        &path,
                        format!("reference \"{path}\" must contain exactly one mapping"),
                    ));
                }
                // Preserve the referring field's position/style; included child
                // positions describe the referenced document itself.
                node.value = parsed.documents.remove(0).value;
            }
            _ => {
                return Err(LoadError::new(
                    "PLG-3107",
                    field_path(parts),
                    format!(
                        "{}: field does not accept a file reference",
                        field_path(parts)
                    ),
                ));
            }
        }
        return Ok(());
    }
    let mut errors = None;
    match &mut node.value {
        Value::Mapping(entries) => {
            for (key, value) in entries {
                if let Some(name) = scalar(key) {
                    parts.push(name.into());
                    if let Err(error) = expand(value, kind, parts, context) {
                        crate::append_error(&mut errors, error);
                    }
                    parts.pop();
                }
            }
        }
        Value::Sequence(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                parts.push(format!("[{index}]"));
                if let Err(error) = expand(item, kind, parts, context) {
                    crate::append_error(&mut errors, error);
                }
                parts.pop();
            }
        }
        Value::Scalar(_) => {}
    }
    if let Some(error) = errors {
        return Err(error);
    }
    Ok(())
}

pub fn resolve_document(document: &mut Node, context: &mut Context) -> Result<(), LoadError> {
    let kind = member(document, "kind")
        .and_then(scalar)
        .unwrap_or("")
        .to_owned();
    let mut errors = None;
    if let Some(name) = member(document, "metadata")
        .and_then(|m| member(m, "name"))
        .and_then(scalar)
    {
        if let Err(error) = validate_pattern_value("Name", name, "metadata.name") {
            crate::append_error(&mut errors, error);
        }
    }
    if let (Some(schema), Some(spec)) = (schemas().get(kind.as_str()), member(document, "spec")) {
        if let Err(error) = typed_strings(spec, schema, schema, "spec", 0) {
            crate::append_error(&mut errors, error);
        }
    }
    if let Err(error) = expand(document, &kind, &mut Vec::new(), context) {
        crate::append_error(&mut errors, error);
    }
    if let Some(error) = errors {
        Err(error)
    } else {
        Ok(())
    }
}
