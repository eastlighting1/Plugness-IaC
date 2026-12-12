//! Pure schema-directed folding with explicit provenance. No default table.
use plugness_ir::key_path::{Segment, parse, render};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub layer: String,
    pub source: String,
    pub key_path: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tracked {
    pub value: Value,
    pub origins: BTreeMap<String, Origin>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeError {
    pub code: &'static str,
    pub key_path: String,
    pub message: String,
    pub origins: Vec<Origin>,
}
#[derive(Clone)]
struct Tree {
    value: Value,
    origin: Option<Origin>,
    writer: Option<Origin>,
    children: BTreeMap<String, Tree>,
    items: Vec<Tree>,
    /// Only explicitly supplied origins may be emitted inside opaque JSON.
    opaque_explicit: bool,
}
fn key(path: &str, k: &str) -> String {
    let mut p = parse(path).expect("internal path");
    p.push(Segment::Key(k.into()));
    render(&p).expect("nonempty key")
}
fn selector(path: &str, k: &str) -> String {
    let mut p = parse(path).expect("internal path");
    p.push(Segment::Selector(k.into()));
    render(&p).expect("nonempty selector")
}
fn dereference<'a>(kind: &str, schema: &'a Value) -> &'a Value {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix('#'))
        .and_then(|pointer| iac_model::assets::schema(kind).and_then(|root| root.pointer(pointer)))
        .unwrap_or(schema)
}
fn child_schema<'a>(kind: &str, schema: &'a Value, k: &str) -> &'a Value {
    let schema = dereference(kind, schema);
    if let Some(v) = schema.get("properties").and_then(|p| p.get(k)) {
        return v;
    }
    if let Some(v) = schema.get("additionalProperties").filter(|v| v.is_object()) {
        return v;
    }
    if let Some(v) = schema
        .get("patternProperties")
        .and_then(Value::as_object)
        .and_then(|m| m.values().next())
    {
        return v;
    }
    for branch in ["oneOf", "anyOf", "allOf"] {
        if let Some(branches) = schema.get(branch).and_then(Value::as_array) {
            for s in branches {
                let found = child_schema(kind, s, k);
                if !found.is_null() {
                    return found;
                }
            }
        }
    }
    &Value::Null
}
fn item_schema<'a>(kind: &str, schema: &'a Value) -> &'a Value {
    let schema = dereference(kind, schema);
    schema.get("items").unwrap_or(&Value::Null)
}
fn is_set(schema: &Value) -> bool {
    schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set")
}
fn label(value: &Value, schema: &Value, index: usize) -> String {
    if is_set(schema) {
        let k = schema.get("x-plugness-unique-key").and_then(Value::as_str);
        let value = k.and_then(|k| value.get(k)).unwrap_or(value);
        value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string())
    } else {
        index.to_string()
    }
}
fn find_origin(origins: &BTreeMap<String, Origin>, path: &str) -> Option<Origin> {
    if let Some(o) = origins.get(path) {
        return Some(o.clone());
    }
    let mut pieces = parse(path).ok()?;
    while pieces.len() > 1 {
        pieces.pop();
        if let Ok(parent) = render(&pieces) {
            if let Some(o) = origins.get(&parent) {
                return Some(o.clone());
            }
        }
    }
    None
}
fn build(
    kind: &str,
    value: &Value,
    path: &str,
    schema: &Value,
    origins: &BTreeMap<String, Origin>,
    writer: Option<Origin>,
) -> Tree {
    let origin = find_origin(origins, path);
    let writer = writer.or_else(|| origin.clone());
    if opaque(kind, path) {
        let mut tree = build_opaque(value, origin, writer);
        attach_opaque_origins(&mut tree, path, origins);
        return tree;
    }
    let mut out = Tree {
        value: value.clone(),
        origin,
        writer,
        children: BTreeMap::new(),
        items: Vec::new(),
        opaque_explicit: false,
    };
    if let Some(map) = value.as_object() {
        for (k, v) in map {
            out.children.insert(
                k.clone(),
                build(
                    kind,
                    v,
                    &key(path, k),
                    child_schema(kind, schema, k),
                    origins,
                    None,
                ),
            );
        }
    }
    if let Some(items) = value.as_array() {
        for (i, v) in items.iter().enumerate() {
            let selected = selector(path, &label(v, schema, i));
            let indexed = selector(path, &i.to_string());
            let p = if origins.contains_key(&selected) {
                selected
            } else {
                indexed
            };
            let element_origin = find_origin(origins, &p);
            let writer = if same_writer(&element_origin, &out.origin) {
                out.origin.clone()
            } else {
                element_origin
            };
            out.items.push(build(
                kind,
                v,
                &p,
                item_schema(kind, schema),
                origins,
                writer,
            ));
        }
    }
    out
}
fn build_opaque(value: &Value, origin: Option<Origin>, writer: Option<Origin>) -> Tree {
    // JSON object keys are not IR17 paths (empty keys are valid opaque data).
    Tree {
        value: value.clone(),
        origin: origin.clone(),
        writer: writer.clone(),
        opaque_explicit: false,
        children: value
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(k, v)| (k.clone(), build_opaque(v, origin.clone(), writer.clone())))
                    .collect()
            })
            .unwrap_or_default(),
        items: value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|v| build_opaque(v, origin.clone(), writer.clone()))
                    .collect()
            })
            .unwrap_or_default(),
    }
}
fn attach_opaque_origins(tree: &mut Tree, path: &str, origins: &BTreeMap<String, Origin>) {
    let Ok(prefix) = parse(path) else { return };
    for (key, origin) in origins {
        let Ok(parts) = parse(key) else { continue };
        if !parts.starts_with(&prefix) || parts.len() <= prefix.len() {
            continue;
        }
        let mut target = &mut *tree;
        let mut found = true;
        for part in &parts[prefix.len()..] {
            let child = match part {
                Segment::Key(key) => target.children.get_mut(key),
                Segment::Selector(index) => index
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| target.items.get_mut(i)),
            };
            if let Some(child) = child {
                target = child;
            } else {
                found = false;
                break;
            }
        }
        if found {
            target.origin = Some(origin.clone());
            target.writer = Some(origin.clone());
            target.opaque_explicit = true;
        }
    }
}
fn has_opaque_origin(tree: &Tree) -> bool {
    tree.opaque_explicit
        || tree.children.values().any(has_opaque_origin)
        || tree.items.iter().any(has_opaque_origin)
}
#[derive(Clone, Copy)]
enum OpaquePath {
    Data,
    Schema,
    Properties,
    Schemas,
    Required,
}
fn emit_opaque_origins(
    tree: &Tree,
    path: &str,
    out: &mut BTreeMap<String, Origin>,
    mode: OpaquePath,
) {
    if tree.opaque_explicit {
        if let Some(origin) = &tree.origin {
            out.insert(path.into(), origin.clone());
        }
    }
    for (name, child) in &tree.children {
        if has_opaque_origin(child) {
            let nested = match (mode, name.as_str()) {
                (OpaquePath::Properties, _) => OpaquePath::Schema,
                (OpaquePath::Schema, "required") => OpaquePath::Required,
                (OpaquePath::Schema, "properties") => OpaquePath::Properties,
                (OpaquePath::Schema, "items" | "additionalProperties" | "not") => {
                    OpaquePath::Schema
                }
                (OpaquePath::Schema, "prefixItems" | "anyOf" | "oneOf" | "allOf") => {
                    OpaquePath::Schemas
                }
                _ => OpaquePath::Data,
            };
            emit_opaque_origins(child, &key(path, name), out, nested);
        }
    }
    for (index, child) in tree.items.iter().enumerate() {
        if has_opaque_origin(child) {
            let label = if matches!(mode, OpaquePath::Required) {
                child
                    .value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| index.to_string())
            } else {
                index.to_string()
            };
            let nested = if matches!(mode, OpaquePath::Schemas) {
                OpaquePath::Schema
            } else {
                OpaquePath::Data
            };
            emit_opaque_origins(child, &selector(path, &label), out, nested);
        }
    }
}
fn refresh(tree: &mut Tree) {
    if tree.value.is_object() {
        tree.value = Value::Object(
            tree.children
                .iter()
                .map(|(k, v)| (k.clone(), v.value.clone()))
                .collect(),
        )
    } else if tree.value.is_array() {
        tree.value = Value::Array(tree.items.iter().map(|v| v.value.clone()).collect())
    }
}
fn err(
    code: &'static str,
    path: &str,
    message: impl Into<String>,
    base: Option<&Tree>,
    overlay: &Tree,
) -> MergeError {
    MergeError {
        code,
        key_path: path.into(),
        message: message.into(),
        origins: base
            .and_then(|t| t.origin.clone())
            .into_iter()
            .chain(overlay.origin.clone())
            .collect(),
    }
}
fn opaque(kind: &str, path: &str) -> bool {
    kind=="Check"&&path=="spec.schema"||kind=="Connector"&&parse(path).is_ok_and(|p|matches!(p.as_slice(),[Segment::Key(a),Segment::Key(b),Segment::Selector(_),Segment::Key(c)] if a=="spec"&&b=="tools"&&(c=="input"||c=="body")))
}
fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Object(_) => "map",
        Value::Array(_) => "list",
        _ => "scalar",
    }
}
fn is_operation(tree: &Tree) -> bool {
    tree.value
        .as_object()
        .is_some_and(|m| m.contains_key("$append") || m.contains_key("$prepend"))
}
fn fold(
    kind: &str,
    path: &str,
    schema: &Value,
    base: Option<Tree>,
    mut overlay: Tree,
) -> Result<Tree, MergeError> {
    if opaque(kind, path) {
        return Ok(overlay);
    }
    let denied = kind == "Project" && path == "spec.limits.deny_rules";
    let operation = is_operation(&overlay);
    if operation || denied {
        if operation
            && overlay
                .children
                .keys()
                .any(|k| k != "$append" && k != "$prepend")
        {
            return Err(err(
                "PLG-3104",
                path,
                "list operation contains unknown key",
                base.as_ref(),
                &overlay,
            ));
        }
        let mut original = if let Some(base) = base {
            if !base.value.is_array() {
                return Err(err(
                    "PLG-5002",
                    path,
                    "list operation has non-list base",
                    Some(&base),
                    &overlay,
                ));
            }
            base
        } else {
            let value = if operation {
                schema
                    .get("default")
                    .filter(|v| v.is_array())
                    .cloned()
                    .unwrap_or_else(|| Value::Array(vec![]))
            } else {
                Value::Array(vec![])
            };
            let default = Origin {
                layer: "default".into(),
                source: "plugness:default".into(),
                key_path: Some(path.into()),
                line: None,
                column: None,
            };
            build(
                kind,
                &value,
                path,
                schema,
                &BTreeMap::from([(path.to_owned(), default)]),
                None,
            )
        };
        let mut additions = Vec::new();
        let mut prepend = Vec::new();
        if operation {
            for (name, target) in [("$prepend", &mut prepend), ("$append", &mut additions)] {
                if let Some(operand) = overlay.children.remove(name) {
                    if !operand.value.is_array() {
                        return Err(err(
                            "PLG-3106",
                            path,
                            "list operation operand must be array",
                            Some(&original),
                            &operand,
                        ));
                    }
                    target.extend(operand.items);
                }
            }
        } else if overlay.value.is_array() {
            additions.append(&mut overlay.items)
        } else {
            return Err(err(
                "PLG-3106",
                path,
                "deny_rules must be array",
                Some(&original),
                &overlay,
            ));
        }
        if denied {
            original.items.extend(prepend);
            original.items.extend(additions);
        } else {
            prepend.append(&mut original.items);
            prepend.extend(additions);
            original.items = prepend;
        }
        original.origin = overlay.origin.clone();
        original.writer = overlay.writer.clone();
        refresh(&mut original);
        check_array(kind, path, schema, &mut original, operation)?;
        return Ok(original);
    }
    let Some(mut base) = base else {
        // Evaluate nested operations even when the surrounding map did not exist.
        if overlay.value.is_object() {
            let mut children = BTreeMap::new();
            for (k, v) in overlay.children {
                children.insert(
                    k.clone(),
                    fold(
                        kind,
                        &key(path, &k),
                        child_schema(kind, schema, &k),
                        None,
                        v,
                    )?,
                );
            }
            overlay.children = children;
            refresh(&mut overlay)
        }
        return Ok(overlay);
    };
    match (&base.value, &overlay.value) {
        (Value::Object(_), Value::Object(_)) => {
            for (k, v) in overlay.children {
                let b = base.children.remove(&k);
                base.children.insert(
                    k.clone(),
                    fold(kind, &key(path, &k), child_schema(kind, schema, &k), b, v)?,
                );
            }
            base.origin = overlay.origin;
            refresh(&mut base);
            Ok(base)
        }
        (Value::Array(_), Value::Array(_)) => Ok(overlay),
        (Value::Object(_), _)
        | (_, Value::Object(_))
        | (Value::Array(_), _)
        | (_, Value::Array(_)) => Err(err(
            "PLG-5001",
            path,
            format!(
                "cannot merge {} from {} with {} from {} at {path}",
                type_name(&base.value),
                base.origin
                    .as_ref()
                    .map(|o| o.layer.as_str())
                    .unwrap_or("unknown"),
                type_name(&overlay.value),
                overlay
                    .origin
                    .as_ref()
                    .map(|o| o.layer.as_str())
                    .unwrap_or("unknown")
            ),
            Some(&base),
            &overlay,
        )),
        _ => Ok(overlay),
    }
}
fn check_array(
    kind: &str,
    path: &str,
    schema: &Value,
    tree: &mut Tree,
    operation: bool,
) -> Result<(), MergeError> {
    let denied = kind == "Project" && path == "spec.limits.deny_rules";
    if denied {
        let mut seen = BTreeSet::new();
        for item in &tree.items {
            if item.value.get("decide").and_then(Value::as_str) != Some("deny") {
                return Err(err("PLG-3107", path, "decide must be deny", None, item));
            }
            let id = item.value.get("id").and_then(Value::as_str).unwrap_or("");
            if id.is_empty() || !seen.insert(id) {
                return Err(err(
                    "PLG-3107",
                    path,
                    format!("value \"{id}\" violates unique id"),
                    None,
                    item,
                ));
            }
        }
    }
    if operation
        && !is_set(schema)
        && schema
            .get("items")
            .and_then(|s| s.get("type"))
            .and_then(Value::as_str)
            == Some("string")
        && schema.get("uniqueItems") == Some(&Value::Bool(true))
    {
        let mut seen = BTreeSet::new();
        for item in &tree.items {
            if !seen.insert(item.value.to_string()) {
                return Err(err(
                    "PLG-3107",
                    path,
                    format!("value {} violates unique", item.value),
                    None,
                    item,
                ));
            }
        }
    }
    Ok(())
}
fn scalar_normalize(value: &mut Value, schema: &Value) {
    let Some(s) = value.as_str() else { return };
    let normalized = match schema.get("x-plugness-type").and_then(Value::as_str) {
        Some("ProjectPath") => s
            .parse::<plugness_types::ProjectPath>()
            .ok()
            .map(|p| p.as_str().to_string()),
        Some("Duration") => s
            .parse::<plugness_types::Duration>()
            .ok()
            .map(|p| p.to_string()),
        Some("UsdAmount") => s
            .parse::<plugness_types::UsdAmount>()
            .ok()
            .map(|p| p.to_string()),
        _ => None,
    };
    if let Some(s) = normalized {
        *value = Value::String(s)
    }
}
fn normalize_schema_json(tree: &mut Tree) {
    if let Some(properties) = tree.children.get_mut("properties") {
        for child in properties.children.values_mut() {
            normalize_schema_json(child);
        }
        refresh(properties);
    }
    for key in ["additionalProperties", "items", "not"] {
        if let Some(child) = tree.children.get_mut(key) {
            normalize_schema_json(child);
        }
    }
    for key in ["prefixItems", "anyOf", "oneOf", "allOf"] {
        if let Some(children) = tree.children.get_mut(key) {
            for child in &mut children.items {
                normalize_schema_json(child);
            }
            refresh(children);
        }
    }
    if let Some(required) = tree.children.get_mut("required") {
        if required.items.iter().all(|i| i.value.is_string()) && required.value.is_array() {
            required
                .items
                .sort_by(|a, b| utf16(a.value.as_str().unwrap(), b.value.as_str().unwrap()));
            required.items.dedup_by(|a, b| a.value == b.value);
            refresh(required)
        }
    }
    refresh(tree);
}
fn utf16(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
fn compare(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) {
        (Value::String(a), Value::String(b)) => utf16(a, b),
        (Value::Number(a), Value::Number(b)) => a.as_i64().cmp(&b.as_i64()),
        _ => utf16(&a.to_string(), &b.to_string()),
    }
}
fn canonical_tree(
    kind: &str,
    path: &str,
    schema: &Value,
    tree: &mut Tree,
) -> Result<(), MergeError> {
    if opaque(kind, path) {
        if kind == "Check" || (kind == "Connector" && path.ends_with(".input")) {
            normalize_schema_json(tree)
        }
        return Ok(());
    }
    for (k, v) in &mut tree.children {
        canonical_tree(kind, &key(path, k), child_schema(kind, schema, k), v)?
    }
    for (i, v) in tree.items.iter_mut().enumerate() {
        canonical_tree(
            kind,
            &selector(path, &i.to_string()),
            item_schema(kind, schema),
            v,
        )?
    }
    scalar_normalize(&mut tree.value, schema);
    if tree.value.is_array() {
        check_array(kind, path, schema, tree, false)?;
        if is_set(schema) {
            let id = schema.get("x-plugness-unique-key").and_then(Value::as_str);
            if let Some(id) = id {
                let mut identities = BTreeMap::new();
                for item in &tree.items {
                    let identity = item
                        .value
                        .get(id)
                        .cloned()
                        .unwrap_or(Value::Null)
                        .to_string();
                    if let Some(previous) = identities.insert(identity.clone(), &item.value) {
                        if previous != &item.value {
                            return Err(err(
                                "PLG-3107",
                                path,
                                format!("value {identity} violates unique {id}"),
                                None,
                                item,
                            ));
                        }
                    }
                }
            }
            let mut seen = BTreeSet::new();
            tree.items.retain(|v| {
                seen.insert(
                    id.and_then(|k| v.value.get(k))
                        .unwrap_or(&v.value)
                        .to_string(),
                )
            });
            tree.items.sort_by(|a, b| {
                compare(
                    id.and_then(|k| a.value.get(k)).unwrap_or(&a.value),
                    id.and_then(|k| b.value.get(k)).unwrap_or(&b.value),
                )
            });
        }
    }
    refresh(tree);
    Ok(())
}
fn same_writer(a: &Option<Origin>, b: &Option<Origin>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.layer == b.layer && a.source == b.source,
        _ => a == b,
    }
}
fn emit(
    kind: &str,
    tree: &Tree,
    path: &str,
    schema: &Value,
    out: &mut BTreeMap<String, Origin>,
    compact: bool,
) {
    if opaque(kind, path) {
        if let Some(origin) = &tree.origin {
            out.insert(path.into(), origin.clone());
        }
        emit_opaque_origins(tree, path, out, OpaquePath::Data);
        return;
    }
    if tree.value.is_array() {
        let mixed = tree.items.first().is_some_and(|first| {
            tree.items
                .iter()
                .any(|i| !same_writer(&i.writer, &first.writer))
        });
        if compact && !mixed {
            let origin = tree
                .items
                .first()
                .and_then(|i| i.writer.as_ref())
                .filter(|o| !same_writer(&Some((*o).clone()), &tree.origin))
                .or(tree.origin.as_ref());
            if let Some(o) = origin {
                out.insert(path.into(), o.clone());
                return;
            }
        }
        if let Some(o) = &tree.origin {
            out.insert(path.into(), o.clone());
        }
        for (i, item) in tree.items.iter().enumerate() {
            let p = selector(path, &label(&item.value, schema, i));
            if let Some(o) = &item.origin {
                out.insert(p.clone(), o.clone());
            }
            emit(kind, item, &p, item_schema(kind, schema), out, compact)
        }
        return;
    }
    if !tree.children.is_empty() {
        for (k, v) in &tree.children {
            emit(
                kind,
                v,
                &key(path, k),
                child_schema(kind, schema, k),
                out,
                compact,
            )
        }
    } else if let Some(o) = &tree.origin {
        out.insert(path.into(), o.clone());
    }
}
fn schema_at(kind: &str, path: &str) -> Value {
    let mut schema = iac_model::assets::schema(kind)
        .cloned()
        .unwrap_or(Value::Null);
    if let Ok(parts) = parse(path) {
        for part in parts.into_iter().skip(1) {
            schema = match part {
                Segment::Key(k) => child_schema(kind, &schema, &k).clone(),
                Segment::Selector(_) => item_schema(kind, &schema).clone(),
            }
        }
    }
    schema
}
pub fn merge(kind: &str, base: &Tracked, overlay: &Tracked) -> Result<Tracked, MergeError> {
    merge_at(kind, "spec", Some(base), overlay)
}
pub fn merge_at(
    kind: &str,
    path: &str,
    base: Option<&Tracked>,
    overlay: &Tracked,
) -> Result<Tracked, MergeError> {
    let schema = schema_at(kind, path);
    let base = base.map(|b| build(kind, &b.value, path, &schema, &b.origins, None));
    let overlay = build(kind, &overlay.value, path, &schema, &overlay.origins, None);
    let mut result = fold(kind, path, &schema, base, overlay)?;
    canonical_tree(kind, path, &schema, &mut result)?;
    let mut origins = BTreeMap::new();
    emit(kind, &result, path, &schema, &mut origins, false);
    Ok(Tracked {
        value: result.value,
        origins,
    })
}
pub fn canonicalize(kind: &str, tracked: &mut Tracked) -> Result<(), MergeError> {
    let schema = schema_at(kind, "spec");
    let mut tree = build(
        kind,
        &tracked.value,
        "spec",
        &schema,
        &tracked.origins,
        None,
    );
    canonical_tree(kind, "spec", &schema, &mut tree)?;
    let mut origins = BTreeMap::new();
    emit(kind, &tree, "spec", &schema, &mut origins, false);
    tracked.value = tree.value;
    tracked.origins = origins;
    Ok(())
}

/// Compact homogeneous collection provenance only at the final output boundary.
/// No further merge/run/rules writes may follow: those need exact element positions.
pub fn compact_origins(kind: &str, tracked: &mut Tracked) {
    let schema = schema_at(kind, "spec");
    let tree = build(
        kind,
        &tracked.value,
        "spec",
        &schema,
        &tracked.origins,
        None,
    );
    let mut origins = BTreeMap::new();
    emit(kind, &tree, "spec", &schema, &mut origins, true);
    tracked.origins = origins;
}

/// Serialize provenance using IR set selectors without changing positional fold state.
pub fn ir_origins(
    kind: &str,
    value: &Value,
    origins: &BTreeMap<String, Origin>,
) -> BTreeMap<String, Origin> {
    let mut output = origins.clone();
    let mut roots = std::collections::BTreeSet::new();
    for path in origins.keys() {
        let Ok(parts) = parse(path) else { continue };
        let length = if kind == "Check" && parts.get(1) == Some(&Segment::Key("schema".into())) {
            2
        } else if kind == "Connector"
            && parts.get(1) == Some(&Segment::Key("tools".into()))
            && parts.get(3) == Some(&Segment::Key("input".into()))
        {
            4
        } else {
            continue;
        };
        if let Ok(root) = plugness_ir::key_path::render(&parts[..length]) {
            roots.insert(root);
        }
    }
    let Some(schema) = plugness_ir::schema::resource_schema(kind) else {
        return output;
    };
    for path in roots {
        let Some(value) = schema.value_at_path(value, &path) else {
            continue;
        };
        let mut tree = build_opaque(value, find_origin(origins, &path), None);
        attach_opaque_origins(&mut tree, &path, origins);
        let prefix = parse(&path).expect("rendered path");
        output.retain(|key, _| {
            !parse(key).is_ok_and(|p| p.len() > prefix.len() && p.starts_with(&prefix))
        });
        emit_opaque_origins(&tree, &path, &mut output, OpaquePath::Schema);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn origin(layer: &str, source: &str, path: &str) -> Origin {
        Origin {
            layer: layer.into(),
            source: source.into(),
            key_path: Some(path.into()),
            line: if layer == "pack" { None } else { Some(3) },
            column: if layer == "pack" { None } else { Some(5) },
        }
    }
    fn tracked(value: Value, layer: &str, source: &str) -> Tracked {
        Tracked {
            value,
            origins: BTreeMap::from([("spec".into(), origin(layer, source, "spec"))]),
        }
    }
    #[test]
    fn yf_mrg_06_07_deep_maps_scalars_and_empty_lists() {
        let b = tracked(
            json!({"classes":{"standard":{"model":"sonnet","effort":"medium","max_turns":40}},"domains":[{"id":"a","paths":["."]}]}),
            "pack",
            "pack",
        );
        let o = tracked(
            json!({"classes":{"standard":{"max_turns":60}},"domains":[]}),
            "project",
            "plugness.yaml",
        );
        let r = merge("Project", &b, &o).unwrap();
        assert_eq!(
            r.value["classes"]["standard"],
            json!({"model":"sonnet","effort":"medium","max_turns":60})
        );
        assert_eq!(r.value["domains"], json!([]));
        assert_eq!(r.origins["spec.classes.standard.model"].layer, "pack");
        assert_eq!(
            r.origins["spec.classes.standard.max_turns"].layer,
            "project"
        );
    }
    #[test]
    fn yf_mrg_08_14_prepend_append_mixed_provenance_and_duplicate_names() {
        let mut b = tracked(json!({"policy":["a","b"]}), "pack", "plugness:pack/test@1");
        b.origins.insert(
            "spec.policy".into(),
            origin("pack", "plugness:pack/test@1", "spec.policy"),
        );
        b.origins.insert(
            "spec.policy[0]".into(),
            origin("pack", "plugness:pack/test@1", "spec.policy[0]"),
        );
        b.origins.insert(
            "spec.policy[1]".into(),
            origin("pack", "plugness:pack/test@1", "spec.policy[1]"),
        );
        let o = tracked(
            json!({"policy":{"$prepend":["first"],"$append":["last"]}}),
            "blueprint",
            "a.yaml",
        );
        let r = merge("Blueprint", &b, &o).unwrap();
        assert_eq!(r.value["policy"], json!(["first", "a", "b", "last"]));
        assert_eq!(
            r.origins["spec.policy[1]"].key_path.as_deref(),
            Some("spec.policy[0]")
        );
        assert_eq!(r.origins["spec.policy[0]"].layer, "blueprint");
        let o = tracked(json!({"policy":{"$append":["a"]}}), "blueprint", "a.yaml");
        assert_eq!(merge("Blueprint", &b, &o).unwrap_err().code, "PLG-3107");
    }
    #[test]
    fn yf_mrg_08_list_operator_formula_for_generated_sequences() {
        for n in 0..50 {
            let a: Vec<_> = (0..n % 7).map(|i| json!({"id":format!("a{i}")})).collect();
            let p: Vec<_> = (0..n % 4).map(|i| json!({"id":format!("p{i}")})).collect();
            let z: Vec<_> = (0..n % 3).map(|i| json!({"id":format!("z{i}")})).collect();
            let b = tracked(json!({"rules":a}), "pack", "p");
            let o = tracked(
                json!({"rules":{"$prepend":p,"$append":z}}),
                "project",
                "a.yaml",
            );
            let r = merge("Policy", &b, &o).unwrap();
            let expected: Vec<_> = p.into_iter().chain(a).chain(z).collect();
            assert_eq!(r.value["rules"], json!(expected));
        }
    }
    #[test]
    fn yf_mrg_09_atomic_opaque_and_recursive_required_sort() {
        let b = tracked(
            json!({"schema":{"type":"object","properties":{"old":{"type":"string"}}}}),
            "pack",
            "p",
        );
        let o = tracked(
            json!({"schema":{"required":["z","a","a"],"properties":{"child":{"required":["z","b","b"]}}}}),
            "project",
            "check.yaml",
        );
        let r = merge("Check", &b, &o).unwrap();
        assert!(r.value["schema"]["properties"].get("old").is_none());
        assert_eq!(r.value["schema"]["required"], json!(["a", "z"]));
        assert_eq!(
            r.value["schema"]["properties"]["child"]["required"],
            json!(["b", "z"])
        );
        let o = tracked(json!({"schema":{"$append":[1]}}), "project", "check.yaml");
        assert_eq!(
            merge("Check", &b, &o).unwrap().value["schema"],
            json!({"$append":[1]})
        );
    }
    #[test]
    fn yf_mrg_13_schema_required_origins_use_values_only_at_final_emission() {
        let empty = tracked(json!({}), "pack", "p");
        let mut authored = tracked(
            json!({"schema":{
                "required":["z","0","a","a"],
                "properties":{"child":{"required":["x"]}},
                "anyOf":[{"required":["nested"]}],
                "const":{"required":["z","a"]},
                "enum":[{"required":["z","a"]}]
            }}),
            "project",
            "check.yaml",
        );
        for (line, path) in [
            "spec.schema.required[0]",
            "spec.schema.required[1]",
            "spec.schema.required[2]",
            "spec.schema.required[3]",
            "spec.schema.properties.child.required[0]",
            "spec.schema.anyOf[0].required[0]",
            "spec.schema.const.required[0]",
            "spec.schema.enum[0].required[1]",
        ]
        .iter()
        .enumerate()
        {
            let mut item = origin("project", "check.yaml", path);
            item.line = Some(line + 10);
            authored.origins.insert((*path).into(), item);
        }
        let initial = merge("Check", &empty, &authored).unwrap();
        // A second fold must retain the original record after sorting/deduplication.
        let mut result = merge(
            "Check",
            &initial,
            &tracked(json!({}), "project", "other.yaml"),
        )
        .unwrap();
        compact_origins("Check", &mut result);
        result.origins = ir_origins("Check", &result.value, &result.origins);
        for (path, line) in [
            ("spec.schema.required[z]", 10),
            ("spec.schema.required[0]", 11),
            ("spec.schema.required[a]", 12),
            ("spec.schema.properties.child.required[x]", 14),
            ("spec.schema.anyOf[0].required[nested]", 15),
            ("spec.schema.const.required[0]", 16),
            ("spec.schema.enum[0].required[1]", 17),
        ] {
            assert_eq!(result.origins[path].line, Some(line), "{path}");
        }
        assert!(!result.origins.contains_key("spec.schema.required[1]"));
        let schema = plugness_ir::schema::resource_schema("Check").unwrap();
        let leaves = schema.leaf_paths(&result.value).unwrap();
        let origins = serde_json::Value::Object(
            result
                .origins
                .keys()
                .map(|p| (p.clone(), json!({})))
                .collect(),
        );
        assert!(plugness_ir::origin::nonexistent_paths(&leaves, &origins).is_empty());
        assert!(plugness_ir::origin::uncovered_paths(&leaves, &origins).is_empty());
    }
    #[test]
    fn yf_mrg_13_connector_input_sets_preserve_body_payload_origins() {
        let value = json!({"type":"http","tools":[{"name":"lookup","input":{"required":["0","z"]},"body":{"required":["z","a"]}}]});
        let origins: BTreeMap<_, _> = [
            "spec.tools[lookup].input",
            "spec.tools[lookup].input.required[0]",
            "spec.tools[lookup].input.required[1]",
            "spec.tools[lookup].body.required[0]",
        ]
        .into_iter()
        .map(|p| (p.into(), origin("project", "connector.yaml", p)))
        .collect();
        let wire = ir_origins("Connector", &value, &origins);
        assert_eq!(
            wire["spec.tools[lookup].input.required[z]"],
            origins["spec.tools[lookup].input.required[1]"]
        );
        assert_eq!(
            wire["spec.tools[lookup].input.required[0]"],
            origins["spec.tools[lookup].input.required[0]"]
        );
        assert_eq!(
            wire["spec.tools[lookup].body.required[0]"],
            origins["spec.tools[lookup].body.required[0]"]
        );
        assert_eq!(wire, ir_origins("Connector", &value, &origins));
    }
    #[test]
    fn yf_mrg_10_protected_deny_rules_are_additive_and_checked() {
        let b = tracked(
            json!({"limits":{"deny_rules":[{"id":"pack","decide":"deny"}]}}),
            "pack",
            "p",
        );
        for additions in [json!([]), json!({"$prepend":[]}), json!({"$append":[]})] {
            let o = tracked(
                json!({"limits":{"deny_rules":additions}}),
                "project",
                "plugness.yaml",
            );
            assert_eq!(
                merge("Project", &b, &o).unwrap().value["limits"]["deny_rules"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
        let o = tracked(
            json!({"limits":{"deny_rules":{"$prepend":[{"id":"local","decide":"deny"}]}}}),
            "project",
            "plugness.yaml",
        );
        assert_eq!(
            merge("Project", &b, &o).unwrap().value["limits"]["deny_rules"][0]["id"],
            "pack"
        );
        for rule in [
            json!({"id":"pack","decide":"deny"}),
            json!({"id":"local","decide":"allow"}),
        ] {
            let o = tracked(
                json!({"limits":{"deny_rules":[rule]}}),
                "project",
                "plugness.yaml",
            );
            assert_eq!(merge("Project", &b, &o).unwrap_err().code, "PLG-3107");
        }
    }
    #[test]
    fn yf_mrg_11_mismatch_names_both_origins() {
        let b = tracked(json!({"class":{}}), "pack", "p");
        let o = tracked(json!({"class":"standard"}), "blueprint", "a.yaml");
        let e = merge("Blueprint", &b, &o).unwrap_err();
        assert_eq!(e.code, "PLG-5001");
        assert_eq!(e.origins.len(), 2);
        assert!(
            e.message
                .contains("map from pack with scalar from blueprint")
        );
        let o = tracked(json!({"class":{"$append":[]}}), "blueprint", "a.yaml");
        assert_eq!(merge("Blueprint", &b, &o).unwrap_err().code, "PLG-5002");
    }
    #[test]
    fn yf_mrg_12_no_limit_clamping_or_core_error_codes() {
        let b = tracked(
            json!({"tools":["Read"],"fence":{"fs":"read_only"}}),
            "pack",
            "p",
        );
        let o = tracked(
            json!({"tools":{"$append":["Write"]},"fence":{"fs":"workcell"}}),
            "blueprint",
            "a.yaml",
        );
        let r = merge("Blueprint", &b, &o).unwrap();
        assert_eq!(r.value["tools"], json!(["Read", "Write"]));
        assert_eq!(r.value["fence"]["fs"], "workcell");
    }
    #[test]
    fn yf_mrg_02_19_only_operations_materialize_asset_defaults() {
        let b = tracked(json!({}), "pack", "p");
        let o = tracked(json!({"instructions":"hi"}), "blueprint", "a.yaml");
        let r = merge("Blueprint", &b, &o).unwrap();
        assert!(r.value.get("shield").is_none());
        let o = tracked(
            json!({"shield":{"$append":["mine"]}}),
            "blueprint",
            "a.yaml",
        );
        let r = merge("Blueprint", &b, &o).unwrap();
        assert_eq!(r.value["shield"], json!(["mine", "shield-basic"]));
        assert_eq!(r.origins["spec.shield[shield-basic]"].layer, "default");
        let o = tracked(
            json!({"ports":{"$prepend":[123]}}),
            "project",
            "egress.yaml",
        );
        let r = merge("Egress", &b, &o).unwrap();
        assert_eq!(r.value["ports"], json!([80, 123, 443]));
    }
    #[test]
    fn yf_mrg_13_14_20_set_sort_dedup_first_writer_and_repeat_fold() {
        let b = tracked(json!({"tools":["Write","Read"]}), "pack", "p");
        let o = tracked(
            json!({"tools":{"$append":["Read","Glob"]}}),
            "blueprint",
            "a.yaml",
        );
        let r = merge("Blueprint", &b, &o).unwrap();
        assert_eq!(r.value["tools"], json!(["Glob", "Read", "Write"]));
        assert_eq!(r.origins["spec.tools[Read]"].layer, "pack");
        assert_eq!(r.origins["spec.tools[Glob]"].layer, "blueprint");
        let o = tracked(json!({"tools":{"$append":["Bash"]}}), "run", "run:--set");
        let r = merge("Blueprint", &r, &o).unwrap();
        assert_eq!(r.origins["spec.tools[Read]"].layer, "pack");
        assert_eq!(r.origins["spec.tools[Glob]"].layer, "blueprint");
        assert_eq!(r.origins["spec.tools[Bash]"].layer, "run");
        let mut v = tracked(
            json!({"tools":["\u{e000}","\u{10000}"]}),
            "blueprint",
            "a.yaml",
        );
        canonicalize("Blueprint", &mut v).unwrap();
        compact_origins("Blueprint", &mut v);
        assert_eq!(v.value["tools"], json!(["\u{10000}", "\u{e000}"]));
        assert!(v.origins.contains_key("spec.tools"));
        assert!(!v.origins.contains_key("spec.tools[0]"));
    }
    #[test]
    fn yf_mrg_20_object_set_sort_and_path_normalization() {
        let b = tracked(json!({}), "pack", "p");
        let o = tracked(
            json!({"domains":[{"id":"z","paths":["src/"]},{"id":"a","paths":["."]}]}),
            "project",
            "plugness.yaml",
        );
        let r = merge("Project", &b, &o).unwrap();
        assert_eq!(r.value["domains"][0]["id"], "a");
        assert_eq!(r.value["domains"][1]["paths"], json!(["src"]));
        let b = tracked(json!({"domains":[{"id":"a","paths":["src"]}]}), "pack", "p");
        let o = tracked(
            json!({"domains":{"$append":[{"id":"a","paths":["other"]}]}}),
            "project",
            "plugness.yaml",
        );
        assert_eq!(merge("Project", &b, &o).unwrap_err().code, "PLG-3107");
        let o = tracked(
            json!({"domains":{"$append":[{"id":"a","paths":["src"]}]}}),
            "project",
            "plugness.yaml",
        );
        assert_eq!(
            merge("Project", &b, &o).unwrap().value["domains"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn yf_mrg_09_20_schema_references_and_connector_opaque_subtrees() {
        let b = tracked(json!({}), "pack", "p");
        let o = tracked(
            json!({"rules":[{"id":"x","match":{"all":[{"argv":["z","a"]}]}}]}),
            "project",
            "policy.yaml",
        );
        let r = merge("Policy", &b, &o).unwrap();
        assert_eq!(
            r.value["rules"][0]["match"]["all"][0]["argv"],
            json!(["z", "a"])
        );
        assert_eq!(
            schema_at("Policy", "spec.rules[0].match.all[0].argv")["maxItems"],
            64
        );
        let path = "spec.tools[0].body";
        let b = Tracked {
            value: json!({"a":1}),
            origins: BTreeMap::from([(path.into(), origin("pack", "p", path))]),
        };
        let o = Tracked {
            value: json!({"$append":[1]}),
            origins: BTreeMap::from([(path.into(), origin("project", "connector.yaml", path))]),
        };
        assert_eq!(
            merge_at("Connector", path, Some(&b), &o).unwrap().value,
            json!({"$append":[1]})
        );
        let o = Tracked {
            value: json!({"": {"$append":[1]},"weird.key":true}),
            origins: o.origins,
        };
        let r = merge_at("Connector", path, Some(&b), &o).unwrap();
        assert_eq!(r.value, o.value);
        assert_eq!(r.origins.len(), 1);
        let b = tracked(json!({}), "pack", "p");
        let o = tracked(
            json!({"schema":{"properties":{"":{"required":["z","a","a"]}}}}),
            "project",
            "check.yaml",
        );
        let r = merge("Check", &b, &o).unwrap();
        assert_eq!(
            r.value["schema"]["properties"][""]["required"],
            json!(["a", "z"])
        );
        let o = tracked(
            json!({"schema":{"const":{"required":["z","a","a"]}}}),
            "project",
            "check.yaml",
        );
        assert_eq!(merge("Check", &b, &o).unwrap().value, o.value);
        let o = tracked(
            json!({"tools":[{"name":"x","input":{"required":["z","a","a"]},"body":{"required":["z","a","a"]}}]}),
            "project",
            "connector.yaml",
        );
        let r = merge("Connector", &b, &o).unwrap();
        assert_eq!(r.value["tools"][0]["input"]["required"], json!(["a", "z"]));
        assert_eq!(
            r.value["tools"][0]["body"]["required"],
            json!(["z", "a", "a"])
        );
    }
    #[test]
    fn yf_mrg_14_intermediate_folds_preserve_scalar_element_positions() {
        let empty = tracked(json!({}), "pack", "p");
        let mut authored = tracked(json!({"policy":["first","second"]}), "blueprint", "a.yaml");
        let mut first = origin("blueprint", "a.yaml", "spec.policy[0]");
        first.line = Some(7);
        first.column = Some(9);
        let mut second = first.clone();
        second.line = Some(8);
        second.column = Some(11);
        authored
            .origins
            .insert("spec.policy[0]".into(), first.clone());
        authored
            .origins
            .insert("spec.policy[1]".into(), second.clone());
        let initial = merge("Blueprint", &empty, &authored).unwrap();
        let unrelated = tracked(json!({"instructions":"hi"}), "blueprint", "a.yaml");
        let intermediate = merge("Blueprint", &initial, &unrelated).unwrap();
        let run = tracked(json!({"policy":{"$prepend":["run"]}}), "run", "run:--set");
        let mut result = merge("Blueprint", &intermediate, &run).unwrap();
        compact_origins("Blueprint", &mut result);
        assert_eq!(result.origins["spec.policy[1]"], first);
        assert_eq!(result.origins["spec.policy[2]"], second);
        assert_eq!(result.origins["spec.policy[0]"].layer, "run");
    }
}
