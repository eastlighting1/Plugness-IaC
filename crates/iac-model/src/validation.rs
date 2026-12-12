//! Source-aware surface transforms followed by the core's scalar/constraint engine.
use crate::Diagnostic;
use iac_syntax::{Node, Position, Scalar, ScalarKind, Style, Value as Ast};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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
fn child(path: &str, key: &str) -> String {
    format!("{path}.{}", escape(key))
}
fn selector_path(path: &str, value: &str) -> String {
    let selector = if value
        .chars()
        .any(|c| matches!(c, ']' | '\\' | '"') || c.is_whitespace() || c.is_control())
    {
        serde_json::to_string(value).unwrap()
    } else {
        value.into()
    };
    format!("{path}[{selector}]")
}
fn node_start(node: &Node) -> Position {
    if node.style == Style::Block {
        if let Ast::Mapping(entries) = &node.value {
            if let Some((key, _)) = entries.first() {
                return key.position;
            }
        }
    }
    node.position
}
fn selector_value(schema: &Value, value: &Value) -> Option<String> {
    let key = schema
        .get("x-plugness-unique-key")
        .and_then(Value::as_str)
        .and_then(|k| value.get(k))
        .or_else(|| (schema.get("uniqueItems") == Some(&Value::Bool(true))).then_some(value))?;
    Some(
        key.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| key.to_string()),
    )
}
fn scalar(node: &Node) -> Option<&str> {
    if let Ast::Scalar(s) = &node.value {
        Some(&s.text)
    } else {
        None
    }
}
fn member<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    if let Ast::Mapping(items) = &node.value {
        items
            .iter()
            .find_map(|(k, v)| (scalar(k) == Some(key)).then_some(v))
    } else {
        None
    }
}
fn opaque(kind: &str, path: &str) -> bool {
    (kind == "Check" && path == "spec.schema")
        || (kind == "Connector"
            && path.starts_with("spec.tools[")
            && (path.ends_with("].input") || path.ends_with("].body")))
}
fn resolved<'a>(schema: &'a Value, root: &'a Value) -> &'a Value {
    let mut current = schema;
    for _ in 0..32 {
        let Some(reference) = current.get("$ref").and_then(Value::as_str) else {
            break;
        };
        let Some(target) = reference.strip_prefix('#').and_then(|p| root.pointer(p)) else {
            break;
        };
        current = target;
    }
    current
}
fn selected<'a>(schema: &'a Value, node: &Node, root: &'a Value) -> &'a Value {
    let schema = resolved(schema, root);
    if let Some(branches) = schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(Value::as_array)
    {
        // Trusted core branches discriminate on type or on the sole condition key.
        for branch in branches {
            let branch = resolved(branch, root);
            if let Some(expected) = branch
                .pointer("/properties/type/const")
                .and_then(Value::as_str)
            {
                if member(node, "type").and_then(scalar) == Some(expected) {
                    return branch;
                }
                continue;
            }
            if let Some(required) = branch.get("required").and_then(Value::as_array) {
                if !required.is_empty()
                    && required
                        .iter()
                        .all(|k| k.as_str().is_some_and(|k| member(node, k).is_some()))
                {
                    return branch;
                }
            }
            if let Some(t) = branch.get("type").and_then(Value::as_str) {
                let matches = matches!(
                    (t, &node.value),
                    (
                        "string",
                        Ast::Scalar(Scalar {
                            kind: ScalarKind::String,
                            ..
                        })
                    ) | (
                        "boolean",
                        Ast::Scalar(Scalar {
                            kind: ScalarKind::Boolean(_),
                            ..
                        })
                    ) | ("array", Ast::Sequence(_))
                );
                if matches {
                    return branch;
                }
            }
        }
    }
    schema
}

struct Walk<'a> {
    merge_shapes: bool,
    deferred_shapes: BTreeSet<String>,
    kind: &'a str,
    file: &'a str,
    root: &'a Value,
    positions: BTreeMap<String, Position>,
    keys: BTreeMap<String, Position>,
    candidates: BTreeMap<String, Vec<String>>,
    annotations: BTreeMap<String, String>,
    mappings: BTreeSet<String>,
    operators: BTreeSet<String>,
    set_operators: BTreeSet<String>,
    deferred_duplicates: BTreeMap<String, usize>,
    map_minimums: BTreeMap<String, usize>,
    errors: Vec<Diagnostic>,
}
impl Walk<'_> {
    fn error(
        &mut self,
        code: &'static str,
        path: &str,
        message: impl Into<String>,
        position: Position,
    ) {
        self.errors.push(Diagnostic::new(
            code,
            self.file,
            path,
            message.into(),
            position,
        ));
    }
    fn value(&mut self, node: &Node, schema: &Value, path: &str, in_opaque: bool) -> Value {
        self.positions.insert(path.into(), node_start(node));
        if matches!(node.value, Ast::Mapping(_)) {
            self.mappings.insert(path.into());
        }
        let in_opaque = in_opaque || opaque(self.kind, path);
        if in_opaque {
            return self.raw(node, path, true);
        }
        // Multi-key match expands in a fixed order before selecting a Condition branch.
        if schema.get("$ref").and_then(Value::as_str) == Some("#/$defs/condition") {
            if let Ast::Mapping(items) = &node.value {
                let keys: Vec<_> = items.iter().filter_map(|(k, _)| scalar(k)).collect();
                if keys.len() > 1 {
                    if keys.iter().any(|k| matches!(*k, "all" | "any" | "not")) {
                        self.error(
                            "PLG-3107",
                            path,
                            "a logical condition cannot be combined with another condition key",
                            node.position,
                        );
                    } else if keys
                        .iter()
                        .all(|k| matches!(*k, "argv" | "path" | "url" | "arg"))
                    {
                        let mut all = Vec::new();
                        for key in ["argv", "path", "url", "arg"] {
                            if let Some((k, v)) = items.iter().find(|(k, _)| scalar(k) == Some(key))
                            {
                                let synthetic = Node {
                                    position: node.position,
                                    style: Style::Flow,
                                    value: Ast::Mapping(vec![(k.clone(), v.clone())]),
                                };
                                all.push(self.value(
                                    &synthetic,
                                    schema,
                                    &format!("{path}.all[{}]", all.len()),
                                    false,
                                ));
                            }
                        }
                        return serde_json::json!({"all":all});
                    }
                }
            }
        }
        let schema = selected(schema, node, self.root);
        if let Some(minimum) = schema.get("minProperties").and_then(Value::as_u64) {
            self.map_minimums.insert(path.into(), minimum as usize);
        }
        if let Some(t) = schema.get("x-plugness-type").and_then(Value::as_str) {
            self.annotations.insert(path.into(), t.into());
        }
        if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
            self.candidates
                .insert(path.into(), properties.keys().cloned().collect());
        }
        let is_array = schema.get("type").and_then(Value::as_str) == Some("array");
        if let Ast::Mapping(entries) = &node.value {
            let has_operator = entries
                .iter()
                .any(|(k, _)| matches!(scalar(k), Some("$append" | "$prepend")));
            if has_operator {
                if !is_array {
                    self.error(
                        "PLG-5002",
                        path,
                        format!("$append or $prepend at {path} needs a list"),
                        node.position,
                    );
                    return self.raw(node, path, false);
                }
                self.operators.insert(path.into());
                if schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set") {
                    self.set_operators.insert(path.into());
                }
                let mut output = Map::new();
                for (key, value) in entries {
                    let name = scalar(key).unwrap_or("");
                    let next = child(path, name);
                    self.keys.insert(next.clone(), key.position);
                    if !matches!(name, "$append" | "$prepend") {
                        self.error(
                            "PLG-3104",
                            &next,
                            format!("unknown key \"{name}\" in {}.spec", self.kind),
                            key.position,
                        );
                        continue;
                    }
                    if !matches!(value.value, Ast::Sequence(_)) {
                        self.error(
                            "PLG-3106",
                            &next,
                            format!("{next} must be of type array"),
                            value.position,
                        );
                    }
                    let converted = self.array(value, schema, &next, true);
                    output.insert(name.into(), converted);
                }
                let mut index = 0;
                let mut object_keys = BTreeSet::new();
                for operation in ["$prepend", "$append"] {
                    if let Some(items) = output.get(operation).and_then(Value::as_array) {
                        for (i, value) in items.iter().enumerate() {
                            let from = format!("{path}.{operation}[{i}]");
                            self.alias(&from, &format!("{path}[{index}]"));
                            if let Some(selector) = selector_value(schema, value) {
                                self.alias(&from, &selector_path(path, &selector));
                            }
                            if !self.set_operators.contains(path) {
                                if let Some(key) =
                                    schema.get("x-plugness-unique-key").and_then(Value::as_str)
                                {
                                    if let Some(value) = value.get(key) {
                                        if !object_keys.insert(value.to_string()) {
                                            *self
                                                .deferred_duplicates
                                                .entry(child(&format!("{path}[{index}]"), key))
                                                .or_default() += 1;
                                        }
                                    }
                                }
                            }
                            index += 1;
                        }
                    }
                }
                return Value::Object(output);
            }
            if is_array && !entries.is_empty() && !self.merge_shapes {
                for (key, _) in entries {
                    let name = scalar(key).unwrap_or("");
                    self.error(
                        "PLG-3104",
                        &child(path, name),
                        format!("unknown key \"{name}\" in {}.spec", self.kind),
                        key.position,
                    );
                    self.errors.last_mut().unwrap().hint = Some(crate::hints::unknown_key(
                        name,
                        &["$append".into(), "$prepend".into()],
                    ));
                }
            }
        }
        if self.merge_shapes && path != "spec" {
            let expected = schema.get("type").and_then(Value::as_str);
            let mismatch = match (&node.value, expected) {
                (Ast::Mapping(_), Some(t)) => t != "object",
                (Ast::Sequence(_), Some(t)) => t != "array",
                (Ast::Scalar(_), Some("array" | "object")) => {
                    !(is_array && path.ends_with(".glob"))
                }
                _ => false,
            };
            if mismatch {
                self.deferred_shapes.insert(path.into());
                return self.raw(node, path, false);
            }
        }
        if is_array
            && path.ends_with(".glob")
            && matches!(&node.value,Ast::Scalar(s) if s.kind==ScalarKind::String)
        {
            return Value::Array(vec![self.value(
                node,
                &schema["items"],
                &format!("{path}[0]"),
                false,
            )]);
        }
        if schema.get("x-plugness-type").and_then(Value::as_str) == Some("UsdAmount") {
            if let Ast::Scalar(s) = &node.value {
                if matches!(s.kind, ScalarKind::Integer(_) | ScalarKind::Float) {
                    let unsigned = s.text.trim_start_matches(['+', '-']);
                    if !unsigned.eq_ignore_ascii_case(".inf")
                        && !unsigned.eq_ignore_ascii_case(".nan")
                    {
                        return Value::String(s.text.clone());
                    }
                }
            }
        }
        match &node.value {
            Ast::Sequence(_) => self.array(node, schema, path, false),
            Ast::Mapping(entries) => {
                let mut result = Map::new();
                for (key, value) in entries {
                    let name = scalar(key).unwrap_or("");
                    let next = child(path, name);
                    self.keys.insert(next.clone(), key.position);
                    // The root owns full validation of these surface additions.
                    let addition = path == "spec"
                        && ((self.kind == "Project"
                            && matches!(name, "use" | "include" | "rules"))
                            || (self.kind == "Blueprint" && matches!(name, "use" | "rules")));
                    let sub = schema
                        .get("properties")
                        .and_then(|p| p.get(name))
                        .or_else(|| schema.get("additionalProperties").filter(|s| s.is_object()))
                        .or_else(|| {
                            schema
                                .get("patternProperties")
                                .and_then(Value::as_object)
                                .and_then(|p| p.values().next())
                        })
                        .unwrap_or(&Value::Null);
                    result.insert(
                        name.into(),
                        if addition {
                            self.raw(value, &next, true)
                        } else {
                            self.value(value, sub, &next, false)
                        },
                    );
                }
                Value::Object(result)
            }
            Ast::Scalar(_) => self.raw(node, path, false),
        }
    }
    fn array(&mut self, node: &Node, schema: &Value, path: &str, operation: bool) -> Value {
        let Ast::Sequence(items) = &node.value else {
            return self.raw(node, path, false);
        };
        let mut values = Vec::new();
        let mut seen = BTreeSet::new();
        let field_path = path
            .strip_suffix(".$append")
            .or_else(|| path.strip_suffix(".$prepend"))
            .unwrap_or(path);
        for (index, item) in items.iter().enumerate() {
            let next = format!("{path}[{index}]");
            let domain = self.kind == "Project"
                && field_path == "spec.domains"
                && matches!(&item.value,Ast::Scalar(s) if s.kind==ScalarKind::String);
            let synthetic;
            let item = if domain {
                synthetic = Node {
                    position: item.position,
                    style: Style::Flow,
                    value: Ast::Mapping(vec![(
                        Node {
                            position: item.position,
                            style: Style::Plain,
                            value: Ast::Scalar(Scalar {
                                text: "id".into(),
                                kind: ScalarKind::String,
                                source_segments: Vec::new(),
                            }),
                        },
                        item.clone(),
                    )]),
                };
                &synthetic
            } else {
                item
            };
            let mut value = self.value(item, &schema["items"], &next, false);
            if self.kind == "Project" && field_path == "spec.domains" {
                if let Some(object) = value.as_object_mut() {
                    object
                        .entry("paths")
                        .or_insert_with(|| serde_json::json!(["."]));
                    if let Some(paths) = object.get_mut("paths").and_then(Value::as_array_mut) {
                        for p in paths {
                            if let Some(s) = p.as_str() {
                                *p = Value::String(s.strip_suffix('/').unwrap_or(s).into())
                            }
                        }
                    }
                }
            }
            // Core set paths use values or declared unique keys rather than indexes.
            if let Some(selector) = selector_value(schema, &value) {
                let from = format!("{path}[{index}]");
                let to = selector_path(path, &selector);
                self.alias(&from, &to);
            }
            if operation
                && schema.get("uniqueItems") == Some(&Value::Bool(true))
                && schema.get("x-plugness-collection").and_then(Value::as_str) != Some("set")
                && schema
                    .get("items")
                    .and_then(|i| i.get("type"))
                    .and_then(Value::as_str)
                    == Some("string")
            {
                let key = schema
                    .get("x-plugness-unique-key")
                    .and_then(Value::as_str)
                    .and_then(|k| value.get(k))
                    .unwrap_or(&value);
                if !seen.insert(key.to_string()) {
                    self.error(
                        "PLG-3107",
                        &next,
                        "duplicate value in list operation",
                        item.position,
                    )
                }
            }
            values.push(value);
        }
        // An operand is list<T>; the resulting field's min/max is checked after
        // merging with its base. Parser collection limits still bound each operand.
        Value::Array(values)
    }
    fn alias(&mut self, from: &str, to: &str) {
        macro_rules! copy_prefix {
            ($map:expr) => {{
                let entries: Vec<_> = $map
                    .range(from.to_owned()..)
                    .take_while(|(k, _)| k.starts_with(from))
                    .map(|(k, v)| (format!("{to}{}", &k[from.len()..]), v.clone()))
                    .collect();
                $map.extend(entries);
            }};
        }
        copy_prefix!(self.positions);
        copy_prefix!(self.keys);
        copy_prefix!(self.candidates);
        copy_prefix!(self.annotations);
        copy_prefix!(self.map_minimums);
        let operators: Vec<_> = self
            .operators
            .range(from.to_owned()..)
            .take_while(|p| p.starts_with(from))
            .map(|p| format!("{to}{}", &p[from.len()..]))
            .collect();
        self.operators.extend(operators);
        let sets: Vec<_> = self
            .set_operators
            .range(from.to_owned()..)
            .take_while(|p| p.starts_with(from))
            .map(|p| format!("{to}{}", &p[from.len()..]))
            .collect();
        self.set_operators.extend(sets);
        let mappings: Vec<_> = self
            .mappings
            .range(from.to_owned()..)
            .take_while(|p| p.starts_with(from))
            .map(|p| format!("{to}{}", &p[from.len()..]))
            .collect();
        self.mappings.extend(mappings);
    }
    fn raw(&mut self, node: &Node, path: &str, opaque: bool) -> Value {
        self.positions.insert(path.into(), node_start(node));
        if matches!(node.value, Ast::Mapping(_)) {
            self.mappings.insert(path.into());
        }
        match &node.value {
            Ast::Scalar(s) => match &s.kind {
                ScalarKind::String => Value::String(s.text.clone()),
                ScalarKind::Boolean(b) => Value::Bool(*b),
                ScalarKind::Integer(n) => Value::from(*n),
                ScalarKind::Null => {
                    if !opaque {
                        self.error(
                            "PLG-3106",
                            path,
                            format!("{path} must not be null"),
                            node.position,
                        );
                        self.errors.last_mut().unwrap().hint = Some("omit the key".into())
                    }
                    Value::Null
                }
                ScalarKind::Float => {
                    if opaque {
                        if let Ok(value) = serde_json::from_str::<Value>(&s.text) {
                            if value.is_number() {
                                return value;
                            }
                        }
                    }
                    self.error(
                        "PLG-3106",
                        path,
                        format!("{path} must not be a float"),
                        node.position,
                    );
                    Value::Null
                }
            },
            Ast::Sequence(items) => Value::Array(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, n)| self.raw(n, &format!("{path}[{i}]"), opaque))
                    .collect(),
            ),
            Ast::Mapping(items) => Value::Object(
                items
                    .iter()
                    .map(|(k, v)| {
                        let name = scalar(k).unwrap_or("");
                        let next = child(path, name);
                        self.keys.insert(next.clone(), k.position);
                        (name.into(), self.raw(v, &next, opaque))
                    })
                    .collect(),
            ),
        }
    }
    fn position(&self, path: &str, key: bool) -> Position {
        if key {
            if let Some(p) = self.keys.get(path) {
                return *p;
            }
        }
        let mut current = path.to_owned();
        loop {
            if let Some(p) = self.positions.get(&current) {
                return *p;
            }
            if let Some(index) = current.rfind(['.', '[']) {
                current.truncate(index)
            } else {
                return self.positions["spec"];
            }
        }
    }
}

fn core_proxy(
    value: &Value,
    kind: &str,
    path: &str,
    operators: &BTreeSet<String>,
    sets: &BTreeSet<String>,
) -> Value {
    if opaque(kind, path) {
        return value.clone();
    }
    if operators.contains(path) {
        let mut values: Vec<_> = ["$prepend", "$append"]
            .into_iter()
            .flat_map(|key| {
                value
                    .get(key)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(move |(i, item)| (format!("{path}.{key}[{i}]"), item))
            })
            .map(|(path, item)| core_proxy(item, kind, &path, operators, sets))
            .collect();
        if sets.contains(path) {
            let mut seen = BTreeSet::new();
            values.retain(|v| seen.insert(v.to_string()));
        }
        return Value::Array(values);
    }
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| {
                    !(path == "spec"
                        && ((kind == "Project"
                            && matches!(key.as_str(), "use" | "include" | "rules"))
                            || (kind == "Blueprint" && matches!(key.as_str(), "use" | "rules"))))
                })
                .map(|(key, v)| {
                    (
                        key.clone(),
                        core_proxy(v, kind, &child(path, key), operators, sets),
                    )
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, v)| core_proxy(v, kind, &format!("{path}[{i}]"), operators, sets))
                .collect(),
        ),
        _ => value.clone(),
    }
}

pub fn validate_spec(
    kind: &str,
    spec: &Node,
    file: &str,
    fragment: bool,
) -> Result<Value, Vec<Diagnostic>> {
    validate_named_spec(kind, "", spec, file, fragment)
}
pub fn validate_named_spec(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
    fragment: bool,
) -> Result<Value, Vec<Diagnostic>> {
    validate_mode(kind, name, spec, file, fragment, false).map(|result| result.value)
}
pub(crate) fn validate_mode(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
    fragment: bool,
    contribution: bool,
) -> Result<crate::contribution::Converted, Vec<Diagnostic>> {
    validate_merge_mode(kind, name, spec, file, fragment, contribution, false)
}
pub(crate) fn validate_merge_mode(
    kind: &str,
    name: &str,
    spec: &Node,
    file: &str,
    fragment: bool,
    contribution: bool,
    merge_shapes: bool,
) -> Result<crate::contribution::Converted, Vec<Diagnostic>> {
    let Some(schema) = crate::assets::schema(kind) else {
        return Err(vec![Diagnostic::new(
            "PLG-3103",
            file,
            "kind",
            format!("unknown kind \"{kind}\""),
            spec.position,
        )]);
    };
    let mut walk = Walk {
        merge_shapes,
        deferred_shapes: BTreeSet::new(),
        kind,
        file,
        root: schema,
        positions: BTreeMap::new(),
        keys: BTreeMap::new(),
        candidates: BTreeMap::new(),
        annotations: BTreeMap::new(),
        mappings: BTreeSet::new(),
        operators: BTreeSet::new(),
        set_operators: BTreeSet::new(),
        deferred_duplicates: BTreeMap::new(),
        map_minimums: BTreeMap::new(),
        errors: Vec::new(),
    };
    let output = walk.value(spec, schema, "spec", false);
    walk.errors
        .extend(crate::surface::validate_additions(kind, spec, file));
    let proxy = core_proxy(&output, kind, "spec", &walk.operators, &walk.set_operators);
    if kind == "Brief" {
        if let Ast::Mapping(entries) = &spec.value {
            if let Some((_, template)) = entries
                .iter()
                .find(|(key, _)| scalar(key) == Some("template"))
            {
                if let Ast::Scalar(value) = &template.value {
                    if value.kind == ScalarKind::String {
                        if let Err(error) = crate::brief_template::parse(&value.text) {
                            let position = value
                                .source_position(error.offset)
                                .unwrap_or(template.position);
                            walk.errors.push(Diagnostic::new(
                                "PLG-3107",
                                file,
                                "spec.template",
                                format!(
                                    "value violates template syntax: {} at template line {}",
                                    error.detail, error.line
                                ),
                                position,
                            ));
                        }
                    }
                }
            }
        }
        if !contribution {
            walk.errors
                .extend(crate::brief::validate_spec(&proxy, file, spec));
        }
    }
    let descriptor = plugness_ir::schema::resource_schema(kind).unwrap();
    for error in plugness_ir::schema::validate_spec(kind, name, &proxy).unwrap_or_default() {
        if walk.deferred_shapes.iter().any(|path| {
            error.key_path == *path
                || error.key_path.starts_with(&format!("{path}."))
                || error.key_path.starts_with(&format!("{path}["))
        }) {
            continue;
        }
        // An invalid list operator already explains why this authored value
        // cannot have the scalar field's type. Do not report its encoding as a
        // second, independent schema failure.
        if error.code == "PLG-3106"
            && walk
                .errors
                .iter()
                .any(|d| d.code == "PLG-5002" && d.key_path == error.key_path)
        {
            continue;
        }
        if kind == "Brief"
            && error.code == "PLG-3115"
            && error.key_path == "spec.required"
            && walk
                .errors
                .iter()
                .any(|d| d.code == "PLG-3107" && d.key_path == "spec.required")
        {
            continue;
        }
        // Contributions may inherit required siblings and conditions from lower
        // layers; final merged resources still use the ordinary complete mode.
        if contribution && matches!(error.code, "PLG-3105" | "PLG-3114" | "PLG-3115") {
            continue;
        }
        if contribution
            && error.code == "PLG-3107"
            && walk
                .map_minimums
                .get(&error.key_path)
                .is_some_and(|minimum| {
                    descriptor
                        .value_at_path(&proxy, &error.key_path)
                        .and_then(Value::as_object)
                        .is_some_and(|map| map.len() < *minimum)
                })
        {
            continue;
        }
        if error.code == "PLG-3107" {
            if let Some(remaining) = walk.deferred_duplicates.get_mut(&error.key_path) {
                if *remaining > 0 {
                    *remaining -= 1;
                    continue;
                }
            }
        }
        if fragment
            && error.code == "PLG-3105"
            && plugness_ir::key_path::parse(&error.key_path).is_ok_and(|p| p.len() == 2)
        {
            continue;
        }
        if error.code == "PLG-3107" && walk.operators.contains(&error.key_path) {
            continue;
        }
        let code = if error.code == "PLG-3110" {
            "PLG-3107"
        } else {
            error.code
        };
        if walk
            .errors
            .iter()
            .any(|d| d.code == code && d.key_path == error.key_path)
        {
            continue;
        }
        let path = &error.key_path;
        let key = matches!(code, "PLG-3104" | "PLG-3114");
        let parent = path.rsplit_once('.').map(|(p, _)| p).unwrap_or("spec");
        let mut cross_parent = path.clone();
        if code == "PLG-3115" {
            while !walk.mappings.contains(&cross_parent) {
                if let Some(i) = cross_parent.rfind(['.', '[']) {
                    cross_parent.truncate(i)
                } else {
                    break;
                }
            }
        }
        let position = walk.position(
            if code == "PLG-3105" {
                parent
            } else if code == "PLG-3115" {
                &cross_parent
            } else {
                path
            },
            key,
        );
        let raw_key = plugness_ir::key_path::parse(path)
            .ok()
            .and_then(|p| p.last().cloned())
            .map(|p| match p {
                plugness_ir::key_path::Segment::Key(k)
                | plugness_ir::key_path::Segment::Selector(k) => k,
            })
            .unwrap_or_else(|| path.clone());
        let actual = descriptor.value_at_path(&proxy, path);
        let mut diagnostic = Diagnostic::new(
            code,
            file,
            path,
            match code {
                "PLG-3104" => format!("unknown key \"{raw_key}\" in {kind}.spec"),
                "PLG-3105" => format!("required key \"{raw_key}\" is missing at {parent}"),
                "PLG-3106" => format!(
                    "{path} must be of type {}",
                    descriptor
                        .expected_type_at_path(&proxy, path)
                        .unwrap_or("the declared schema type")
                ),
                "PLG-3111" => format!("{path}: value is not in the enumeration"),
                "PLG-3114" => {
                    format!("{path} is not allowed or required under the current condition")
                }
                "PLG-3115" => format!("{path}: cross-field rule is violated"),
                _ => format!(
                    "{path}: value violates {}",
                    walk.annotations
                        .get(path)
                        .map(String::as_str)
                        .unwrap_or("the schema constraint")
                ),
            },
            position,
        );
        if code == "PLG-3104" {
            let candidates = walk.candidates.get(parent).cloned().unwrap_or_default();
            diagnostic.hint = Some(if matches!(raw_key.as_str(), "use" | "include" | "rules") {
                format!(
                    "\"{raw_key}\" is allowed only in {}",
                    if raw_key == "include" {
                        "Project"
                    } else if raw_key == "rules" {
                        "Project, Blueprint, Policy"
                    } else {
                        "Project, Blueprint"
                    }
                )
            } else {
                crate::hints::unknown_key(&raw_key, &candidates)
            });
        }
        if code == "PLG-3111" {
            if let (Some(value), Some(candidates)) = (
                actual.and_then(Value::as_str),
                descriptor.allowed_values_at_path(&proxy, path),
            ) {
                diagnostic.hint = Some(crate::hints::unknown_key(
                    value,
                    &candidates
                        .into_iter()
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                ));
            }
        }
        if code == "PLG-3106" && actual == Some(&Value::Null) {
            diagnostic.hint = Some("omit the key".into());
        }
        if walk.annotations.get(path).is_some_and(|t| t == "Regex")
            && actual.and_then(Value::as_str).is_some_and(|s| {
                s.as_bytes().windows(3).any(|w| {
                    w[0] == b'(' && w[1] == b'?' && (w[2].is_ascii_alphabetic() || w[2] == b'-')
                })
            })
        {
            diagnostic.hint =
                Some("case-insensitive patterns spell out each letter, for example [aA]".into());
        }
        walk.errors.push(diagnostic);
    }
    if walk.errors.is_empty() {
        Ok(crate::contribution::Converted {
            value: output,
            positions: walk.positions,
            key_positions: walk.keys,
            source_paths: BTreeMap::new(),
        })
    } else {
        walk.errors.sort_by_key(|d| (d.position.offset, d.code));
        Err(walk.errors)
    }
}

#[cfg(test)]
mod tests;
