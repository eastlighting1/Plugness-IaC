//! Deterministic rule targeting, conflict enforcement and attributed mutations.
use iac_merge::{
    PendingRules,
    kernel::{MergeError, Origin, Tracked},
    origins,
};
use iac_model::{SourceDocument, field, scalar_text};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
pub type Resources = BTreeMap<(String, String), Tracked>;
pub type Warning = iac_merge::RuleWarning;
#[derive(Debug)]
pub struct Compilation {
    pub resources: Resources,
    pub warnings: Vec<Warning>,
}
#[derive(Clone, Debug)]
pub(crate) struct Rule {
    pub id: String,
    pub target: String,
    pub layer: String,
    pub source: Arc<SourceDocument>,
    pub index: usize,
    pub apply: Value,
    pub on_unavailable: Option<Value>,
    source_path: String,
}
pub(crate) fn origin(rule: &Rule, path: &str) -> Origin {
    let path = existing_apply_path(rule, path);
    let path = path.as_str();
    let suffix = if path == "on_unavailable" {
        path.into()
    } else if path.is_empty() {
        "apply".into()
    } else {
        format!("apply.{path}")
    };
    let actual = authored_path(
        &rule.source.node,
        &format!("{}.{}", rule.source_path, suffix),
    );
    let p = iac_model::position_at(&rule.source.node, &actual, !path.ends_with(']'));
    Origin {
        layer: rule.layer.clone(),
        source: rule.source.file.clone(),
        key_path: Some(format!("rules[{}].{suffix}", rule.index)),
        line: Some(p.line),
        column: Some(p.column),
    }
}
fn node_at<'a>(source: &'a iac_syntax::Node, path: &str) -> Option<&'a iac_syntax::Node> {
    let mut node = source;
    for part in plugness_ir::key_path::parse(path).ok()? {
        match part {
            plugness_ir::key_path::Segment::Key(key) => node = field(node, &key)?,
            plugness_ir::key_path::Segment::Selector(index) => {
                let iac_syntax::Value::Sequence(items) = &node.value else {
                    return None;
                };
                node = items.get(index.parse::<usize>().ok()?)?;
            }
        }
    }
    Some(node)
}
fn existing_apply_path(rule: &Rule, path: &str) -> String {
    if path == "on_unavailable" || path.is_empty() {
        return path.into();
    }
    let Ok(mut parts) = plugness_ir::key_path::parse(path) else {
        return String::new();
    };
    while !parts.is_empty() {
        let candidate = plugness_ir::key_path::render(&parts).unwrap_or_default();
        let actual = authored_path(
            &rule.source.node,
            &format!("{}.apply.{candidate}", rule.source_path),
        );
        if node_at(&rule.source.node, &actual).is_some() {
            return candidate;
        }
        parts.pop();
    }
    String::new()
}
fn attributed_nodes(
    rule: &Rule,
    path: &str,
    value: &Value,
    apply_path: &str,
    out: &mut BTreeMap<String, Origin>,
) {
    out.insert(path.into(), origin(rule, apply_path));
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                if key.is_empty() || key.contains('\0') {
                    continue;
                }
                let escaped = key
                    .chars()
                    .flat_map(|c| {
                        if matches!(c, '.' | '[' | ']' | '\\') {
                            vec!['\\', c]
                        } else {
                            vec![c]
                        }
                    })
                    .collect::<String>();
                attributed_nodes(
                    rule,
                    &format!("{path}.{escaped}"),
                    value,
                    &format!("{apply_path}.{escaped}"),
                    out,
                );
            }
        }
        Value::Array(items) => {
            for (i, value) in items.iter().enumerate() {
                attributed_nodes(
                    rule,
                    &format!("{path}[{i}]"),
                    value,
                    &format!("{apply_path}[{i}]"),
                    out,
                );
            }
        }
        _ => {}
    }
}
fn authored_path(source: &iac_syntax::Node, path: &str) -> String {
    use plugness_ir::key_path::Segment;
    let Ok(parts) = plugness_ir::key_path::parse(path) else {
        return path.into();
    };
    let mut node = source;
    let mut output = Vec::new();
    for part in parts {
        match &part {
            Segment::Key(key) => {
                if let Some(next) = field(node, key) {
                    node = next;
                } else {
                    output.push(part);
                    break;
                }
            }
            Segment::Selector(index) => {
                if let Ok(mut index) = index.parse::<usize>() {
                    if let iac_syntax::Value::Mapping(_) = &node.value {
                        let before = field(node, "$prepend")
                            .and_then(|n| {
                                if let iac_syntax::Value::Sequence(v) = &n.value {
                                    Some(v.len())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        let key = if index < before {
                            "$prepend"
                        } else {
                            index -= before;
                            "$append"
                        };
                        if let Some(list) = field(node, key) {
                            output.push(Segment::Key(key.into()));
                            output.push(Segment::Selector(index.to_string()));
                            if let iac_syntax::Value::Sequence(items) = &list.value {
                                if let Some(item) = items.get(index) {
                                    node = item;
                                    continue;
                                }
                            }
                            break;
                        }
                    }
                    if let iac_syntax::Value::Sequence(items) = &node.value {
                        if let Some(item) = items.get(index) {
                            node = item;
                        }
                    }
                }
            }
        }
        output.push(part);
    }
    plugness_ir::key_path::render(&output).unwrap_or_else(|_| path.into())
}
pub(crate) fn fail(
    rule: &Rule,
    code: &'static str,
    path: &str,
    message: impl Into<String>,
) -> MergeError {
    MergeError {
        code,
        key_path: origin(rule, path).key_path.expect("rule origin path"),
        message: message.into(),
        origins: vec![origin(rule, path)],
    }
}
fn bare(code: &'static str, path: &str, message: impl Into<String>) -> MergeError {
    MergeError {
        code,
        key_path: path.into(),
        message: message.into(),
        origins: Vec::new(),
    }
}
fn at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut v = value;
    for s in plugness_ir::key_path::parse(path).ok()?.into_iter().skip(1) {
        match s {
            plugness_ir::key_path::Segment::Key(k) => v = v.get(&k)?,
            plugness_ir::key_path::Segment::Selector(s) => {
                let a = v.as_array()?;
                v = if let Ok(i) = s.parse::<usize>() {
                    a.get(i)?
                } else {
                    a.iter().find(|v| {
                        v.as_str() == Some(&s)
                            || ["id", "name", "to"]
                                .iter()
                                .any(|k| v.get(k).and_then(Value::as_str) == Some(&s))
                    })?
                };
            }
        }
    }
    Some(v)
}
fn put(root: &mut Value, path: &str, value: Value) -> Result<(), MergeError> {
    let parts = plugness_ir::key_path::parse(path)
        .map_err(|_| bare("PLG-3104", path, "invalid mutation path"))?;
    let mut cursor = root;
    for (i, p) in parts.iter().enumerate().skip(1) {
        let plugness_ir::key_path::Segment::Key(k) = p else {
            return Err(bare("PLG-3104", path, "mutation path requires map keys"));
        };
        let map = cursor
            .as_object_mut()
            .ok_or_else(|| bare("PLG-3106", path, "mutation crosses non-map"))?;
        if i == parts.len() - 1 {
            map.insert(k.clone(), value);
            return Ok(());
        }
        cursor = map.entry(k.clone()).or_insert_with(|| json!({}));
    }
    Err(bare("PLG-3104", path, "mutation must target spec field"))
}
type ScalarWrites = BTreeMap<(String, String, String, String), (Value, String, Origin)>;
struct DeferredReference {
    kind: String,
    name: String,
    path: String,
    origin: Origin,
}
pub(crate) struct Context {
    pub resources: Resources,
    pub warnings: Vec<Warning>,
    pub generated_policies: BTreeSet<String>,
    references: Vec<DeferredReference>,
    original: Resources,
    scalar_writes: ScalarWrites,
}
impl Context {
    pub fn reference(&mut self, rule: &Rule, kind: &str, name: &str, path: &str) {
        self.references.push(DeferredReference {
            kind: kind.into(),
            name: name.into(),
            path: format!("rules[{}].apply.{path}", rule.index),
            origin: origin(rule, path),
        });
    }
    pub fn get(&self, kind: &str, name: &str, path: &str) -> Option<&Value> {
        self.resources
            .get(&(kind.into(), name.into()))
            .and_then(|t| at(&t.value, path))
    }
    fn attributed(rule: &Rule, path: &str, value: Value, apply_path: &str) -> Tracked {
        let mut map = BTreeMap::new();
        attributed_nodes(rule, path, &value, apply_path, &mut map);
        Tracked {
            value,
            origins: map,
        }
    }
    fn replace(
        &mut self,
        kind: &str,
        name: &str,
        path: &str,
        tracked: Tracked,
    ) -> Result<(), MergeError> {
        let target = self
            .resources
            .get_mut(&(kind.into(), name.into()))
            .ok_or_else(|| {
                bare(
                    "PLG-4001",
                    path,
                    format!("{kind} \"{name}\" does not exist"),
                )
            })?;
        put(&mut target.value, path, tracked.value)?;
        target.origins.retain(|p, _| !origins::under(p, path));
        target.origins.extend(tracked.origins);
        Ok(())
    }
    pub fn set(
        &mut self,
        rule: &Rule,
        kind: &str,
        name: &str,
        path: &str,
        value: Value,
        apply_path: &str,
    ) -> Result<(), MergeError> {
        let tracked = iac_merge::kernel::merge_at(
            kind,
            path,
            None,
            &Self::attributed(rule, path, value, apply_path),
        )?;
        let value = &tracked.value;
        let id = (kind.into(), name.into(), path.into(), rule.layer.clone());
        if let Some((previous, previous_rule, previous_origin)) = self.scalar_writes.get(&id) {
            if previous != value {
                return Err(MergeError {
                    code: "PLG-5003",
                    key_path: path.into(),
                    message: format!(
                        "rules {previous_rule} and {} conflict for target {kind}/{name}:{path}: {previous} against {value}",
                        rule.id
                    ),
                    origins: vec![previous_origin.clone(), origin(rule, apply_path)],
                });
            }
        }
        if let Some(original) = self.original.get(&(kind.into(), name.into())) {
            if let (Some(previous), Some(o)) = (
                at(&original.value, path),
                origins::lookup(&original.origins, path),
            ) {
                if matches!(o.layer.as_str(), "project" | "blueprint") && previous != value {
                    return Err(MergeError {
                        code: "PLG-5003",
                        key_path: path.into(),
                        message: format!(
                            "rules explicit {}:{} and {} conflict for target {kind}/{name}:{path}: {previous} against {value}",
                            o.source,
                            o.line.unwrap_or(1),
                            rule.id
                        ),
                        origins: vec![o.clone(), origin(rule, apply_path)],
                    });
                }
            }
        }
        self.scalar_writes
            .entry(id)
            .or_insert_with(|| (value.clone(), rule.id.clone(), origin(rule, apply_path)));
        // Source order is global rule-id order; a lower layer cannot undo a higher one.
        if rule.layer == "project"
            && self.scalar_writes.contains_key(&(
                kind.into(),
                name.into(),
                path.into(),
                "blueprint".into(),
            ))
        {
            return Ok(());
        }
        self.replace(kind, name, path, tracked)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn union(
        &mut self,
        rule: &Rule,
        kind: &str,
        name: &str,
        path: &str,
        value: Value,
        apply_path: &str,
        identity: Option<&str>,
    ) -> Result<(), MergeError> {
        let incoming = value
            .as_array()
            .ok_or_else(|| fail(rule, "PLG-3106", apply_path, "union requires array"))?;
        let existing = self.get(kind, name, path).cloned();
        if existing.as_ref().is_some_and(|v| !v.is_array()) {
            return Err(fail(
                rule,
                "PLG-3106",
                apply_path,
                "union target is not array",
            ));
        }
        let mut seen = existing
            .as_ref()
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut additions = Vec::new();
        let mut original_indexes = Vec::new();
        for (i, item) in incoming.iter().enumerate() {
            let key = identity.and_then(|k| item.get(k)).unwrap_or(item);
            if let Some(old) = seen
                .iter()
                .find(|v| identity.and_then(|k| v.get(k)).unwrap_or(v) == key)
            {
                if old != item {
                    return Err(fail(
                        rule,
                        "PLG-3107",
                        apply_path,
                        format!(
                            "value {key} violates unique {}",
                            identity.unwrap_or("value")
                        ),
                    ));
                }
                continue;
            }
            seen.push(item.clone());
            additions.push(item.clone());
            original_indexes.push(i);
        }
        if additions.is_empty() {
            return Ok(());
        }
        // Ordered URI lists need first-writer de-dup before the generic append operation.
        let op = json!({"$append":additions});
        let op_path = format!("{path}.$append");
        let mut overlay = Self::attributed(rule, path, op, apply_path);
        for (i, original_index) in original_indexes.iter().enumerate() {
            attributed_nodes(
                rule,
                &format!("{op_path}[{i}]"),
                &incoming[*original_index],
                &format!("{apply_path}[{original_index}]"),
                &mut overlay.origins,
            );
        }
        let base = self
            .resources
            .get(&(kind.into(), name.into()))
            .and_then(|t| {
                at(&t.value, path).map(|v| Tracked {
                    value: v.clone(),
                    origins: t.origins.clone(),
                })
            });
        let empty = Tracked {
            value: json!([]),
            origins: BTreeMap::new(),
        };
        let result = iac_merge::kernel::merge_at(
            kind,
            path,
            Some(base.as_ref().unwrap_or(&empty)),
            &overlay,
        )?;
        self.replace(kind, name, path, result)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn append_indexed(
        &mut self,
        rule: &Rule,
        kind: &str,
        name: &str,
        path: &str,
        value: Value,
        apply_path: &str,
        prepend: bool,
        source_indexes: Option<&[usize]>,
    ) -> Result<(), MergeError> {
        let op = if prepend { "$prepend" } else { "$append" };
        let mut map = serde_json::Map::new();
        map.insert(op.into(), value.clone());
        let mut overlay = Self::attributed(rule, path, Value::Object(map), apply_path);
        if let Some(items) = value.as_array() {
            for (i, value) in items.iter().enumerate() {
                let source = source_indexes
                    .and_then(|indexes| indexes.get(i))
                    .map(|index| format!("{apply_path}[{index}]"))
                    .unwrap_or_else(|| apply_path.into());
                attributed_nodes(
                    rule,
                    &format!("{path}.{op}[{i}]"),
                    value,
                    &source,
                    &mut overlay.origins,
                );
            }
        }
        let base = self
            .resources
            .get(&(kind.into(), name.into()))
            .and_then(|t| {
                at(&t.value, path).map(|v| Tracked {
                    value: v.clone(),
                    origins: t.origins.clone(),
                })
            });
        let empty = Tracked {
            value: json!([]),
            origins: BTreeMap::new(),
        };
        let result = iac_merge::kernel::merge_at(
            kind,
            path,
            Some(base.as_ref().unwrap_or(&empty)),
            &overlay,
        )?;
        self.replace(kind, name, path, result)
    }
    pub fn max_level(
        &mut self,
        rule: &Rule,
        kind: &str,
        name: &str,
        path: &str,
        value: &str,
        apply_path: &str,
    ) -> Result<(), MergeError> {
        let rank = |s: &str| match s {
            "L1" => 1,
            "L2" | "required" => 2,
            "L3" => 3,
            _ => 0,
        };
        let value = if value == "required" { "L2" } else { value };
        if self
            .get(kind, name, path)
            .and_then(Value::as_str)
            .is_some_and(|old| rank(old) >= rank(value))
        {
            return Ok(());
        }
        self.replace(
            kind,
            name,
            path,
            Self::attributed(rule, path, json!(value), apply_path),
        )
    }
    pub fn generated(
        &mut self,
        rule: &Rule,
        kind: &str,
        name: &str,
        spec: Value,
        apply_path: &str,
    ) -> Result<(), MergeError> {
        if name.is_empty()
            || name.len() > 64
            || !name.as_bytes()[0].is_ascii_alphanumeric()
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(fail(
                rule,
                "PLG-3108",
                apply_path,
                format!("generated name \"{name}\" is invalid"),
            ));
        }
        let parsed = iac_syntax::parse(spec.to_string().as_bytes());
        if !parsed.is_valid() {
            return Err(fail(rule, "PLG-3107", apply_path, "invalid generated spec"));
        }
        let spec = iac_model::contribution::validate_contribution(
            kind,
            name,
            &parsed.documents[0],
            &rule.source.file,
        )
        .map_err(|ds| fail(rule, ds[0].code, apply_path, &ds[0].message))?;
        let overlay = Self::attributed(rule, "spec", spec, apply_path);
        let id = (kind.into(), name.into());
        let empty = Tracked {
            value: json!({}),
            origins: BTreeMap::new(),
        };
        let base = self.resources.get(&id).unwrap_or(&empty);
        let result = iac_merge::kernel::merge(kind, base, &overlay)?;
        self.resources.insert(id, result);
        Ok(())
    }
    pub fn ordered_attach(
        &mut self,
        rule: &Rule,
        bp: &str,
        policy: &str,
        prepend: bool,
        apply_path: &str,
    ) -> Result<(), MergeError> {
        let id = ("Blueprint".into(), bp.into());
        let target = self
            .resources
            .get(&id)
            .ok_or_else(|| fail(rule, "PLG-4001", apply_path, "Blueprint missing"))?;
        let old = target
            .value
            .get("policy")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut next = Vec::new();
        let mut item_origins = Vec::new();
        let existing = old.iter().position(|v| v.as_str() == Some(policy));
        let o = existing
            .and_then(|i| origins::lookup(&target.origins, &format!("spec.policy[{i}]")))
            .cloned()
            .unwrap_or_else(|| origin(rule, apply_path));
        if prepend {
            next.push(json!(policy));
            item_origins.push(o.clone());
        }
        for (i, v) in old.iter().enumerate() {
            if v.as_str() != Some(policy) {
                next.push(v.clone());
                item_origins.push(
                    origins::lookup(&target.origins, &format!("spec.policy[{i}]"))
                        .cloned()
                        .unwrap_or_else(|| origin(rule, apply_path)),
                );
            }
        }
        if !prepend {
            next.push(json!(policy));
            item_origins.push(o);
        }
        let mut origins = BTreeMap::from([("spec.policy".into(), origin(rule, apply_path))]);
        for (i, o) in item_origins.into_iter().enumerate() {
            origins.insert(format!("spec.policy[{i}]"), o);
        }
        self.replace(
            "Blueprint",
            bp,
            "spec.policy",
            Tracked {
                value: Value::Array(next),
                origins,
            },
        )
    }
    pub fn warn_shared(&mut self, rule: &Rule, kind: &str, name: &str, field: &str) {
        let mut names: Vec<_> = self
            .resources
            .iter()
            .filter(|((k, n), t)| {
                k == "Blueprint"
                    && n != &rule.target
                    && t.value.get(field).and_then(Value::as_str) == Some(name)
            })
            .map(|((_, n), _)| n.clone())
            .collect();
        names.sort();
        if !names.is_empty() {
            self.warnings.push(Warning {
                code: "PLG-5004",
                message: format!(
                    "rule {} edits {kind} \"{name}\", which Blueprints {} also use",
                    rule.id,
                    names.join(", ")
                ),
                origin: origin(rule, "output.required_fields"),
            });
        }
    }
}
fn expand_operations(value: &Value) -> Value {
    match value {
        Value::Object(map)
            if !map.is_empty()
                && map
                    .keys()
                    .all(|k| matches!(k.as_str(), "$append" | "$prepend")) =>
        {
            let mut list = Vec::new();
            for k in ["$prepend", "$append"] {
                if let Some(a) = map.get(k).and_then(Value::as_array) {
                    list.extend(a.iter().map(expand_operations));
                }
            }
            Value::Array(list)
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), expand_operations(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(expand_operations).collect()),
        _ => value.clone(),
    }
}
fn doc_name(source: &SourceDocument) -> &str {
    field(&source.node, "metadata")
        .and_then(|m| field(m, "name"))
        .and_then(scalar_text)
        .unwrap_or("")
}
fn phase(rule: &Rule, when: &str) -> Result<(), MergeError> {
    let allowed: &[&str] = match when {
        "before_assignment" => &["guardrails", "context", "tools", "output"],
        "before_tool" => &["guardrails", "policy"],
        "before_turn" => &["budget"],
        "on_input" | "after_tool" => &["shield"],
        "on_complete" => &["output", "check"],
        "on_period" => &["watch"],
        _ => return Err(fail(rule, "PLG-3111", "when", "unknown when")),
    };
    let Some(apply) = rule.apply.as_object() else {
        return Err(fail(rule, "PLG-3106", "apply", "apply must be mapping"));
    };
    for (key, value) in apply {
        if !allowed.contains(&key.as_str()) {
            return Err(fail(
                rule,
                "PLG-3114",
                key,
                format!("key \"{key}\" is not valid for when {when}"),
            ));
        }
        if key == "shield" {
            for k in value.as_object().into_iter().flat_map(|m| m.keys()) {
                if (k == "input" && when != "on_input") || (k == "output" && when != "after_tool") {
                    return Err(fail(
                        rule,
                        "PLG-3114",
                        &format!("shield.{k}"),
                        format!("key shield.{k} is not valid for when {when}"),
                    ));
                }
            }
        }
    }
    Ok(())
}
fn document_error(
    document: &PendingRules,
    code: &'static str,
    path: &str,
    message: impl Into<String>,
) -> MergeError {
    let canonical = if path.starts_with("spec.") {
        path.to_owned()
    } else {
        format!("spec.{path}")
    };
    let actual = authored_path(&document.source.node, &canonical);
    let position = iac_model::position_at(&document.source.node, &actual, true);
    MergeError {
        code,
        key_path: path.into(),
        message: message.into(),
        origins: vec![Origin {
            layer: if field(&document.source.node, "kind").and_then(scalar_text) == Some("Project")
            {
                "project"
            } else {
                "blueprint"
            }
            .into(),
            source: document.source.file.clone(),
            key_path: Some(canonical.trim_start_matches("spec.").into()),
            line: Some(position.line),
            column: Some(position.column),
        }],
    }
}
fn surface_error(document: &PendingRules, d: &iac_model::Diagnostic) -> MergeError {
    let message = if let Some(hint) = &d.hint {
        format!("{}; {hint}", d.message)
    } else {
        d.message.clone()
    };
    document_error(document, d.code, &d.key_path, message)
}
pub fn compile(resources: &Resources, pending: &[PendingRules]) -> Result<Compilation, MergeError> {
    let mut rules = Vec::new();
    let mut ids = BTreeSet::new();
    for document in pending {
        let kind = field(&document.source.node, "kind")
            .and_then(scalar_text)
            .unwrap_or("");
        if !matches!(kind, "Project" | "Blueprint") {
            return Err(document_error(
                document,
                "PLG-3114",
                "spec.rules",
                "rules owner must be Project or Blueprint",
            ));
        }
        let raw_projected = json!({"rules":document.rules});
        let raw = iac_syntax::parse(raw_projected.to_string().as_bytes());
        if let Some(d) = raw.diagnostics.first() {
            return Err(document_error(document, d.code, "spec.rules", &d.message));
        }
        let diagnostics =
            iac_model::surface::validate_additions(kind, &raw.documents[0], &document.source.file);
        if let Some(d) = diagnostics.first() {
            return Err(surface_error(document, d));
        }
        let value = expand_operations(&document.rules);
        let projected = json!({"rules":value});
        let parsed = iac_syntax::parse(projected.to_string().as_bytes());
        if let Some(d) = parsed.diagnostics.first() {
            return Err(document_error(document, d.code, "spec.rules", &d.message));
        }
        let diagnostics = iac_model::surface::validate_additions(
            kind,
            &parsed.documents[0],
            &document.source.file,
        );
        if let Some(d) = diagnostics.first() {
            return Err(surface_error(document, d));
        }
        let items = value.as_array().ok_or_else(|| {
            document_error(document, "PLG-3106", "spec.rules", "rules must be list")
        })?;
        let shared_source = Arc::new(document.source.clone());
        for (index, item) in items.iter().enumerate() {
            let id = item["id"].as_str().expect("validated rule id");
            if !ids.insert(id.to_owned()) {
                return Err(document_error(
                    document,
                    "PLG-3109",
                    &format!("rules[{index}].id"),
                    format!("Rule \"{id}\" is defined twice"),
                ));
            }
            let target = if let Some(t) = item.get("target") {
                let map = t.as_object().expect("validated target");
                let (key, text) = map.iter().next().expect("validated one target");
                let text = text.as_str().expect("validated targettext");
                match key.as_str() {
                    "blueprint" => text.to_owned(),
                    "role" => text.replace('_', "-"),
                    "handle" => {
                        let matches: Vec<_> = resources
                            .iter()
                            .filter(|((kind, _), r)| {
                                kind == "Blueprint"
                                    && r.value.get("handle").and_then(Value::as_str) == Some(text)
                            })
                            .map(|((_, name), _)| name.clone())
                            .collect();
                        if matches.len() != 1 {
                            return Err(document_error(
                                document,
                                "PLG-4001",
                                &format!("rules[{index}].target.handle"),
                                format!(
                                    "Blueprint handle \"{text}\" does not identify one Blueprint"
                                ),
                            ));
                        }
                        matches[0].clone()
                    }
                    _ => unreachable!(),
                }
            } else {
                doc_name(&document.source).into()
            };
            if !resources.contains_key(&("Blueprint".into(), target.clone())) {
                return Err(document_error(
                    document,
                    "PLG-4001",
                    &format!("rules[{index}].target"),
                    format!(
                        "Blueprint \"{target}\" referenced at rules[{index}].target does not exist"
                    ),
                ));
            }
            if kind == "Blueprint" && target != doc_name(&document.source) {
                return Err(document_error(
                    document,
                    "PLG-3114",
                    &format!("rules[{index}].target"),
                    format!(
                        "a rule in Blueprint \"{}\" targets \"{target}\"",
                        doc_name(&document.source)
                    ),
                ));
            }
            let source_path = if document.rules.is_array() {
                format!("spec.rules[{index}]")
            } else {
                let before = document
                    .rules
                    .get("$prepend")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                if index < before {
                    format!("spec.rules.$prepend[{index}]")
                } else {
                    format!("spec.rules.$append[{}]", index - before)
                }
            };
            let rule = Rule {
                id: id.into(),
                target,
                layer: if kind == "Project" {
                    "project"
                } else {
                    "blueprint"
                }
                .into(),
                source: Arc::clone(&shared_source),
                index,
                apply: item["apply"].clone(),
                on_unavailable: item.get("on_unavailable").cloned(),
                source_path,
            };
            phase(&rule, item["when"].as_str().expect("validatedwhen"))?;
            rules.push(rule);
        }
    }
    rules.sort_by(|a, b| {
        iac_loader::utf16_cmp(&a.target, &b.target)
            .then_with(|| iac_loader::utf16_cmp(&a.id, &b.id))
    });
    let mut ctx = Context {
        resources: resources.clone(),
        warnings: Vec::new(),
        generated_policies: BTreeSet::new(),
        references: Vec::new(),
        original: resources.clone(),
        scalar_writes: BTreeMap::new(),
    };
    for rule in &rules {
        crate::effects::apply(&mut ctx, rule)?;
        if let Some(value) = &rule.on_unavailable {
            ctx.set(
                rule,
                "Blueprint",
                &rule.target,
                "spec.on_unavailable",
                value.clone(),
                "on_unavailable",
            )?;
        }
    }
    for reference in &ctx.references {
        if !ctx
            .resources
            .contains_key(&(reference.kind.clone(), reference.name.clone()))
        {
            return Err(MergeError {
                code: "PLG-4001",
                key_path: reference.path.clone(),
                message: format!(
                    "{} \"{}\" referenced at {} does not exist",
                    reference.kind, reference.name, reference.path
                ),
                origins: vec![reference.origin.clone()],
            });
        }
    }
    for ((kind, _), resource) in &mut ctx.resources {
        iac_merge::kernel::canonicalize(kind, resource)?;
    }
    Ok(Compilation {
        resources: ctx.resources,
        warnings: ctx.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tracked(value: Value, layer: &str) -> Tracked {
        Tracked {
            value,
            origins: BTreeMap::from([(
                "spec".into(),
                Origin {
                    layer: layer.into(),
                    source: if layer == "pack" {
                        "plugness:pack/p@1"
                    } else {
                        "explicit.yaml"
                    }
                    .into(),
                    key_path: None,
                    line: Some(1),
                    column: Some(1),
                },
            )]),
        }
    }
    fn resources() -> Resources {
        BTreeMap::from([
            (
                ("Blueprint".into(), "document-reviewer".into()),
                tracked(
                    json!({"handle":"reviewer@docs","tools":["Read"],"instructions":"hi","fence":{"fs":"read_only"}}),
                    "pack",
                ),
            ),
            (
                ("Blueprint".into(), "other".into()),
                tracked(json!({"tools":["Read"],"instructions":"other"}), "pack"),
            ),
        ])
    }
    fn pending(kind: &str, name: &str, file: &str, rules: Value) -> PendingRules {
        let envelope = json!({"apiVersion":"plugness/v1alpha1","kind":kind,"metadata":{"name":name},"spec":{"rules":rules}});
        let source = iac_syntax::parse(envelope.to_string().as_bytes());
        assert!(source.is_valid());
        PendingRules {
            source: SourceDocument {
                file: file.into(),
                node: source.documents[0].clone(),
                layer: iac_model::Layer::Project,
            },
            rules,
        }
    }
    fn rule(id: &str, apply: Value) -> Value {
        json!({"id":id,"when":"before_assignment","apply":apply})
    }
    #[test]
    fn yf_rul_02_03_04_target_forms_global_ids_and_implicit_ownership() {
        for target in [
            json!({"blueprint":"document-reviewer"}),
            json!({"role":"document_reviewer"}),
            json!({"handle":"reviewer@docs"}),
        ] {
            let mut r = rule("one", json!({"tools":{"references":["Grep"]}}));
            r["target"] = target;
            let out = compile(
                &resources(),
                &[pending("Project", "p", "plugness.yaml", json!([r]))],
            )
            .unwrap();
            assert_eq!(
                out.resources[&("Blueprint".into(), "document-reviewer".into())].value["tools"],
                json!(["Grep", "Read"])
            );
        }
        let implicit = pending(
            "Blueprint",
            "document-reviewer",
            "a.yaml",
            json!([rule("same", json!({"tools":{"references":["Grep"]}}))]),
        );
        assert!(compile(&resources(), std::slice::from_ref(&implicit)).is_ok());
        assert_eq!(
            compile(
                &resources(),
                &[
                    implicit.clone(),
                    pending("Blueprint", "other", "b.yaml", implicit.rules.clone())
                ]
            )
            .unwrap_err()
            .code,
            "PLG-3109"
        );
        let mut foreign = rule("x", json!({"tools":{"references":["Read"]}}));
        foreign["target"] = json!({"blueprint":"other"});
        assert_eq!(
            compile(
                &resources(),
                &[pending(
                    "Blueprint",
                    "document-reviewer",
                    "a.yaml",
                    json!([foreign])
                )]
            )
            .unwrap_err()
            .code,
            "PLG-3114"
        );
        let mut missing = rule("x", json!({"tools":{"references":["Read"]}}));
        missing["target"] = json!({"role":"nobody"});
        assert_eq!(
            compile(
                &resources(),
                &[pending("Project", "p", "plugness.yaml", json!([missing]))]
            )
            .unwrap_err()
            .code,
            "PLG-4001"
        );
    }
    // verifies: YF-RUL-18
    #[test]
    fn yf_rul_01_05_06_18_closed_rules_when_phase_and_expression_rejection() {
        let valid = rule("x", json!({"tools":{"references":["Read"]}}));
        let mut typo = valid.clone();
        typo["when"] = json!("before_tools");
        let error = compile(
            &resources(),
            &[pending(
                "Blueprint",
                "document-reviewer",
                "a.yaml",
                json!([typo]),
            )],
        )
        .unwrap_err();
        assert!(error.message.contains("before_tool"));
        assert_eq!(error.origins[0].source, "a.yaml");
        for (key, value, code) in [
            ("if", json!("tool == 'Bash'"), "PLG-3104"),
            ("when", json!("before_tools"), "PLG-3111"),
            ("when", json!("before_turn"), "PLG-3114"),
            ("id", json!("x".repeat(41)), "PLG-3107"),
        ] {
            let mut r = valid.clone();
            r[key] = value;
            assert_eq!(
                compile(
                    &resources(),
                    &[pending(
                        "Blueprint",
                        "document-reviewer",
                        "a.yaml",
                        json!([r])
                    )]
                )
                .unwrap_err()
                .code,
                code
            );
        }
        let mut r = valid.clone();
        r.as_object_mut().unwrap().remove("apply");
        assert_eq!(
            compile(
                &resources(),
                &[pending(
                    "Blueprint",
                    "document-reviewer",
                    "a.yaml",
                    json!([r])
                )]
            )
            .unwrap_err()
            .code,
            "PLG-3105"
        );
        let bad = json!({"id":"x","when":"on_input","apply":{"shield":{"output":{"pii":{"patterns":[]}}}}});
        assert_eq!(
            compile(
                &resources(),
                &[pending(
                    "Blueprint",
                    "document-reviewer",
                    "a.yaml",
                    json!([bad])
                )]
            )
            .unwrap_err()
            .code,
            "PLG-3114"
        );
        let bad = json!({"id":"x","when":"before_tool","apply":{"policy":{"rules":[{"id":"r","tool":"Bash","decide":"deny","match":"tool == Bash"}]}}});
        assert!(
            compile(
                &resources(),
                &[pending(
                    "Blueprint",
                    "document-reviewer",
                    "a.yaml",
                    json!([bad])
                )]
            )
            .is_err()
        );
    }
    #[test]
    fn yf_rul_13_16_scalar_conflicts_sorted_ids_layer_precedence_and_no_default() {
        let no = compile(
            &resources(),
            &[pending(
                "Blueprint",
                "document-reviewer",
                "a.yaml",
                json!([rule("x", json!({"tools":{"references":["Read"]}}))]),
            )],
        )
        .unwrap();
        assert!(
            no.resources[&("Blueprint".into(), "document-reviewer".into())]
                .value
                .get("on_unavailable")
                .is_none()
        );
        let mut a = rule("a", json!({"tools":{"references":["Read"]}}));
        a["on_unavailable"] = json!("warn");
        let mut z = a.clone();
        z["id"] = json!("z");
        z["on_unavailable"] = json!("reject_assignment");
        let error = compile(
            &resources(),
            &[pending(
                "Blueprint",
                "document-reviewer",
                "a.yaml",
                json!([z.clone(), a.clone()]),
            )],
        )
        .unwrap_err();
        assert_eq!(error.code, "PLG-5003");
        assert!(error.message.contains("rules a and z"));
        assert_eq!(
            error.origins[1].key_path.as_deref(),
            Some("rules[0].on_unavailable")
        );
        z["target"] = json!({"blueprint":"document-reviewer"});
        let out = compile(
            &resources(),
            &[
                pending("Project", "p", "plugness.yaml", json!([z])),
                pending("Blueprint", "document-reviewer", "a.yaml", json!([a])),
            ],
        )
        .unwrap();
        assert_eq!(
            out.resources[&("Blueprint".into(), "document-reviewer".into())].value["on_unavailable"],
            "warn"
        );
        let mut explicit = resources();
        explicit.insert(
            ("Blueprint".into(), "document-reviewer".into()),
            tracked(
                json!({"tools":["Read"],"instructions":"hi","web":"off"}),
                "blueprint",
            ),
        );
        assert_eq!(
            compile(
                &explicit,
                &[pending(
                    "Blueprint",
                    "document-reviewer",
                    "a.yaml",
                    json!([rule("x", json!({"guardrails":{"web":"on"}}))])
                )]
            )
            .unwrap_err()
            .code,
            "PLG-5003"
        );
    }
    #[test]
    fn yf_rul_16_17_equal_scalar_is_rule_write_and_union_retains_first_origin() {
        let mut a = rule(
            "a",
            json!({"guardrails":{"file_access":"read_only"},"tools":{"references":["Read","Grep"]}}),
        );
        let mut b = rule("b", json!({"tools":{"references":["Grep","Glob"]}}));
        a["target"] = json!({"role":"document_reviewer"});
        b["target"] = a["target"].clone();
        let first = pending("Project", "p", "plugness.yaml", json!([a]));
        let second = pending("Blueprint", "document-reviewer", "a.yaml", json!([b]));
        let out = compile(&resources(), &[second.clone(), first.clone()]).unwrap();
        let bp = &out.resources[&("Blueprint".into(), "document-reviewer".into())];
        assert_eq!(
            bp.origins["spec.fence.fs"].key_path.as_deref(),
            Some("rules[0].apply.guardrails.file_access")
        );
        assert_eq!(bp.origins["spec.fence.fs"].source, "plugness.yaml");
        assert_eq!(bp.origins["spec.tools[Read]"].source, "plugness:pack/p@1");
        assert_eq!(bp.origins["spec.tools[Grep]"].source, "plugness.yaml");
        let reversed = compile(&resources(), &[first, second]).unwrap();
        assert_eq!(out.resources, reversed.resources);
    }
    #[test]
    fn yf_rul_07_17_surface_operations_validate_and_preserve_nested_positions() {
        let r = rule(
            "x",
            json!({"tools":{"references":{"$prepend":["Grep"],"$append":["Glob"]}}}),
        );
        let p = pending(
            "Blueprint",
            "document-reviewer",
            "a.yaml",
            json!({"$append":[r]}),
        );
        let out = compile(&resources(), &[p]).unwrap();
        assert_eq!(
            out.resources[&("Blueprint".into(), "document-reviewer".into())].value["tools"],
            json!(["Glob", "Grep", "Read"])
        );
        let bad = rule("x", json!({"tools":{"references":{"$append":42}}}));
        assert!(
            compile(
                &resources(),
                &[pending(
                    "Blueprint",
                    "document-reviewer",
                    "a.yaml",
                    json!([bad])
                )]
            )
            .is_err()
        );
        let no_defaults =
            json!({"id":"x","when":"on_input","apply":{"shield":{"references":["custom"]}}});
        let mut r = resources();
        r.insert(
            ("Shield".into(), "custom".into()),
            tracked(json!({}), "project"),
        );
        let out = compile(
            &r,
            &[pending(
                "Blueprint",
                "document-reviewer",
                "a.yaml",
                json!([no_defaults]),
            )],
        )
        .unwrap();
        assert_eq!(
            out.resources[&("Blueprint".into(), "document-reviewer".into())].value["shield"],
            json!(["custom"])
        );
    }
}

#[cfg(test)]
mod bounds_tests {
    use super::*;
    #[test]
    fn yf_rul_01_02_rule_count_id_bounds_and_positioned_target_failure() {
        let resources = BTreeMap::from([(
            ("Blueprint".into(), "a".into()),
            Tracked {
                value: json!({"tools":["Read"],"instructions":"hi"}),
                origins: BTreeMap::new(),
            },
        )]);
        let pending = |rules: Value| {
            let text = format!(
                "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {{name: a}}\nspec:\n  rules: {}\n",
                rules
            );
            PendingRules {
                source: SourceDocument {
                    file: "a.yaml".into(),
                    node: iac_syntax::parse(text.as_bytes()).documents.remove(0),
                    layer: iac_model::Layer::Project,
                },
                rules,
            }
        };
        let make = |id: String| json!({"id":id,"when":"before_assignment","apply":{"tools":{"references":["Read"]}}});
        assert!(compile(&resources, &[pending(json!([make("a".repeat(40))]))]).is_ok());
        assert_eq!(
            compile(&resources, &[pending(json!([make("a".repeat(41))]))])
                .unwrap_err()
                .code,
            "PLG-3107"
        );
        let rules: Vec<_> = (0..256).map(|i| make(format!("r{i}"))).collect();
        assert!(compile(&resources, &[pending(json!(rules))]).is_ok());
        let rules: Vec<_> = (0..257).map(|i| make(format!("r{i}"))).collect();
        assert_eq!(
            compile(&resources, &[pending(json!(rules))])
                .unwrap_err()
                .code,
            "PLG-3107"
        );
        let mut r = make("a".into());
        r["target"] = json!({"blueprint":"missing"});
        let error = compile(&resources, &[pending(json!([r]))]).unwrap_err();
        assert_eq!(error.code, "PLG-4001");
        assert_eq!(error.origins[0].source, "a.yaml");
        assert_eq!(error.origins[0].line, Some(5));
    }
}

#[cfg(test)]
mod forward_reference_tests {
    use super::*;
    fn input(name: &str, rules: Value) -> PendingRules {
        let source = json!({"apiVersion":"plugness/v1alpha1","kind":"Blueprint","metadata":{"name":name},"spec":{"rules":rules}});
        PendingRules {
            source: SourceDocument {
                file: format!("{name}.yaml"),
                node: iac_syntax::parse(source.to_string().as_bytes())
                    .documents
                    .remove(0),
                layer: iac_model::Layer::Project,
            },
            rules,
        }
    }
    fn resources() -> Resources {
        ["a", "z"]
            .into_iter()
            .map(|name| {
                (
                    ("Blueprint".into(), name.into()),
                    Tracked {
                        value: json!({"tools":["Read"],"instructions":"hi"}),
                        origins: BTreeMap::new(),
                    },
                )
            })
            .collect()
    }
    #[test]
    fn yf_rul_14_generated_resources_support_forward_reference_only_effects() {
        let first = input(
            "a",
            json!([
             {"id":"first-shield","when":"on_input","apply":{"shield":{"references":["z-rules"]}}},
             {"id":"first-check","when":"on_complete","apply":{"check":{"reference":"z-output"}}}
            ]),
        );
        let later = input(
            "z",
            json!([
             {"id":"later-shield","when":"on_input","apply":{"shield":{"input":{"patterns":[{"id":"secret","regex":"secret","action":"block"}]}}}},
             {"id":"later-check","when":"on_complete","apply":{"output":{"required_fields":["report"]}}}
            ]),
        );
        let out = compile(&resources(), &[first.clone(), later.clone()]).unwrap();
        let a = &out.resources[&("Blueprint".into(), "a".into())];
        assert_eq!(a.value["shield"], json!(["z-rules"]));
        assert_eq!(a.value["check"], "z-output");
        assert_eq!(a.origins["spec.check"].source, "a.yaml");
        assert_eq!(
            out.resources,
            compile(&resources(), &[later, first]).unwrap().resources
        );
    }
    #[test]
    fn yf_rul_14_deferred_missing_references_still_fail_with_source() {
        for (when, apply) in [
            ("on_input", json!({"shield":{"references":["absent"]}})),
            ("on_complete", json!({"check":{"reference":"absent"}})),
            ("before_turn", json!({"budget":{"reference":"absent"}})),
        ] {
            let error = compile(
                &resources(),
                &[input(
                    "a",
                    json!([{"id":"missing","when":when,"apply":apply}]),
                )],
            )
            .unwrap_err();
            assert_eq!(error.code, "PLG-4001");
            assert_eq!(error.origins[0].source, "a.yaml");
        }
        let error=compile(&resources(),&[input("a",json!([{"id":"mutation","when":"on_complete","apply":{"check":{"reference":"absent"},"output":{"required_fields":["field"]}}}]))]).unwrap_err();
        assert_eq!(error.code, "PLG-4001");
        assert!(error.key_path.contains("output.required_fields"));
    }
}

#[cfg(test)]
mod copied_origin_tests {
    use super::*;
    #[test]
    fn yf_rul_17_copied_pattern_leaves_use_exact_authored_keys() {
        let text = "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a}\nspec:\n  rules:\n    - id: copied\n      when: on_input\n      apply:\n        shield:\n          input:\n            patterns:\n              - id: secret\n                regex: secret\n                action: block\n";
        let rules = json!([{"id":"copied","when":"on_input","apply":{"shield":{"input":{"patterns":[{"id":"secret","regex":"secret","action":"block"}]}}}}]);
        let pending = PendingRules {
            source: SourceDocument {
                file: "a.yaml".into(),
                node: iac_syntax::parse(text.as_bytes()).documents.remove(0),
                layer: iac_model::Layer::Project,
            },
            rules,
        };
        let resources = BTreeMap::from([(
            ("Blueprint".into(), "a".into()),
            Tracked {
                value: json!({"tools":["Read"],"instructions":"hi"}),
                origins: BTreeMap::new(),
            },
        )]);
        let out = compile(&resources, &[pending]).unwrap();
        let shield = &out.resources[&("Shield".into(), "a-rules".into())];
        let o = &shield.origins["spec.input.patterns[secret].regex"];
        assert_eq!(
            o.key_path.as_deref(),
            Some("rules[0].apply.shield.input.patterns[0].regex")
        );
        assert_eq!((o.line, o.column), (Some(13), Some(17)));
        let action = &shield.origins["spec.input.patterns[secret].action"];
        assert_eq!(
            action.key_path.as_deref(),
            Some("rules[0].apply.shield.input.patterns[0].action")
        );
        assert_eq!(action.line, Some(14));
    }
}
