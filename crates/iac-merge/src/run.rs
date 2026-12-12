//! Layer-five run arguments; parsed as strict flow YAML and applied atomically.
use crate::kernel::{self, MergeError, Origin, Tracked};
use iac_syntax::{Node, Position, Scalar, ScalarKind, Style, Value as Ast};
use plugness_ir::key_path::{self, Segment};
use serde_json::Value;
use std::collections::BTreeMap;

fn error(code: &'static str, path: &str, message: impl Into<String>) -> MergeError {
    MergeError {
        code,
        key_path: path.into(),
        message: message.into(),
        origins: Vec::new(),
    }
}
fn rendered(segments: &[Segment]) -> String {
    key_path::render(segments).expect("validated path")
}
fn synthetic(value: Ast) -> Node {
    Node {
        position: Position {
            line: 1,
            column: 1,
            offset: 0,
        },
        style: Style::Flow,
        value,
    }
}
fn key(value: &str) -> Node {
    synthetic(Ast::Scalar(Scalar {
        kind: ScalarKind::String,
        text: value.into(),
        source_segments: Vec::new(),
    }))
}
fn envelope(mut value: Node, path: &[Segment]) -> Node {
    for segment in path.iter().rev() {
        value = match segment {
            Segment::Key(k) => synthetic(Ast::Mapping(vec![(key(k), value)])),
            Segment::Selector(_) => synthetic(Ast::Sequence(vec![value])),
        };
    }
    value
}
fn unwrapped<'a>(mut value: &'a Value, path: &[Segment]) -> Option<&'a Value> {
    for segment in path {
        value = match segment {
            Segment::Key(k) => value.get(k)?,
            Segment::Selector(_) => value.get(0)?,
        };
    }
    Some(value)
}
fn resolve<'a>(mut schema: &'a Value, root: &'a Value) -> &'a Value {
    for _ in 0..32 {
        let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
            break;
        };
        let Some(target) = reference.strip_prefix('#').and_then(|p| root.pointer(p)) else {
            break;
        };
        schema = target;
    }
    schema
}
fn choose<'a>(schema: &'a Value, current: Option<&Value>, root: &'a Value) -> &'a Value {
    let schema = resolve(schema, root);
    if let Some(branches) = schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(Value::as_array)
    {
        for branch in branches {
            let branch = resolve(branch, root);
            if let Some(tag) = branch.pointer("/properties/type/const") {
                if current.and_then(|v| v.get("type")) == Some(tag) {
                    return branch;
                }
                continue;
            }
            if let Some(required) = branch.get("required").and_then(Value::as_array) {
                if !required.is_empty() {
                    if current.is_some_and(|v| {
                        required
                            .iter()
                            .all(|k| k.as_str().is_some_and(|k| v.get(k).is_some()))
                    }) {
                        return branch;
                    }
                    continue;
                }
            }
            if let Some(t) = branch.get("type").and_then(Value::as_str) {
                let matching = current.is_some_and(|v| match t {
                    "object" => v.is_object(),
                    "array" => v.is_array(),
                    "string" => v.is_string(),
                    "integer" | "number" => v.is_number(),
                    "boolean" => v.is_boolean(),
                    _ => false,
                });
                if matching {
                    return branch;
                }
            }
        }
    }
    schema
}
fn child_schema<'a>(
    schema: &'a Value,
    key: &str,
    current: Option<&Value>,
    root: &'a Value,
) -> Option<&'a Value> {
    let schema = choose(schema, current, root);
    if let Some(s) = schema.get("properties").and_then(|v| v.get(key)) {
        return Some(s);
    }
    if let Some(s) = schema.get("additionalProperties").filter(|s| s.is_object()) {
        return Some(s);
    }
    // Core free-key maps use one uniform value contract; contribution validation
    // remains responsible for checking the actual property-name pattern.
    if let Some(s) = schema
        .get("patternProperties")
        .and_then(Value::as_object)
        .and_then(|m| m.values().next())
    {
        return Some(s);
    }
    if let Some(branches) = schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(Value::as_array)
    {
        for b in branches {
            if let Some(s) = child_schema(b, key, current, root) {
                return Some(s);
            }
        }
    }
    None
}
fn selector_index(array: &[Value], selector: &str, schema: &Value) -> Option<usize> {
    let set = schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set");
    if !set {
        return selector
            .parse::<usize>()
            .ok()
            .filter(|i| i.to_string() == selector && *i < array.len());
    }
    let identity = schema.get("x-plugness-unique-key").and_then(Value::as_str);
    array.iter().position(|v| {
        let v = identity.and_then(|k| v.get(k)).unwrap_or(v);
        v.as_str().map_or_else(
            || serde_json::from_str::<Value>(selector).ok().as_ref() == Some(v),
            |s| s == selector,
        )
    })
}
/// Validate a target path, resolving named set selectors to concrete indexes.
fn locate(kind: &str, spec: &Value, path: &[Segment]) -> Result<(Vec<Segment>, Value), MergeError> {
    let root = iac_model::assets::schema(kind)
        .ok_or_else(|| error("PLG-3104", "spec", "unknown resource kind"))?;
    let mut schema = root;
    let mut value = Some(spec);
    let mut concrete = Vec::new();
    for (i, segment) in path.iter().enumerate() {
        schema = choose(schema, value, root);
        match segment {
            Segment::Key(k) => {
                let Some(next) = child_schema(schema, k, value, root) else {
                    return Err(error(
                        "PLG-3104",
                        &rendered(&path[..=i]),
                        format!("unknown key {k}"),
                    ));
                };
                if value.is_some_and(|v| !v.is_object()) {
                    return Err(error(
                        "PLG-3106",
                        &rendered(&path[..=i]),
                        "parent is not a mapping",
                    ));
                }
                value = value.and_then(|v| v.get(k));
                schema = next;
                concrete.push(segment.clone());
            }
            Segment::Selector(s) => {
                let array = value
                    .and_then(Value::as_array)
                    .ok_or_else(|| error("PLG-3107", "spec", "selector has no existing array"))?;
                let index = selector_index(array, s, schema).ok_or_else(|| {
                    error(
                        "PLG-3107",
                        "spec",
                        format!("selector [{s}] does not name an element"),
                    )
                })?;
                schema = schema
                    .get("items")
                    .ok_or_else(|| error("PLG-3104", "spec", "array has no item schema"))?;
                value = Some(&array[index]);
                concrete.push(Segment::Selector(index.to_string()));
            }
        }
    }
    Ok((concrete, resolve(schema, root).clone()))
}
fn get<'a>(mut value: &'a Value, path: &[Segment]) -> Option<&'a Value> {
    for s in path {
        value = match s {
            Segment::Key(k) => value.get(k)?,
            Segment::Selector(i) => value.get(i.parse::<usize>().ok()?)?,
        };
    }
    Some(value)
}
fn assign(value: &mut Value, path: &[Segment], new: Value) -> Result<(), MergeError> {
    let Some((first, rest)) = path.split_first() else {
        *value = new;
        return Ok(());
    };
    match first {
        Segment::Key(k) => {
            let object = value
                .as_object_mut()
                .ok_or_else(|| error("PLG-3106", "spec", "target parent is not map"))?;
            let slot = object
                .entry(k.clone())
                .or_insert_with(|| serde_json::json!({}));
            assign(slot, rest, new)
        }
        Segment::Selector(i) => {
            let slot = value
                .get_mut(
                    i.parse::<usize>()
                        .map_err(|_| error("PLG-3107", "spec", "invalid index"))?,
                )
                .ok_or_else(|| error("PLG-3107", "spec", "missing element"))?;
            assign(slot, rest, new)
        }
    }
}
fn is_below(path: &str, ancestor: &[Segment]) -> bool {
    key_path::parse(path).is_ok_and(|p| p.starts_with(ancestor))
}
fn rekey_changed_set_elements(
    kind: &str,
    resource: &mut Tracked,
    authored: &[Segment],
    concrete: &[Segment],
) {
    let root = iac_model::assets::schema(kind).expect("validated kind");
    let mut schema = root;
    let mut value = &resource.value;
    let mut prefix = vec![Segment::Key("spec".into())];
    for (index, segment) in concrete.iter().enumerate() {
        schema = choose(schema, Some(value), root);
        match segment {
            Segment::Key(k) => {
                schema = child_schema(schema, k, Some(value), root).unwrap_or(&Value::Null);
                value = &value[k];
                prefix.push(Segment::Key(k.clone()));
            }
            Segment::Selector(i) => {
                let item = &value[i.parse::<usize>().expect("concrete index")];
                let mut selected = authored[index + 1].clone();
                if schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set") {
                    let identity = schema
                        .get("x-plugness-unique-key")
                        .and_then(Value::as_str)
                        .and_then(|k| item.get(k))
                        .unwrap_or(item);
                    let label = identity
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| identity.to_string());
                    let replacement = Segment::Selector(label);
                    if replacement != selected {
                        let mut old = prefix.clone();
                        old.push(selected.clone());
                        let mut new = prefix.clone();
                        new.push(replacement.clone());
                        resource.origins = std::mem::take(&mut resource.origins)
                            .into_iter()
                            .map(|(p, mut o)| {
                                let mut path = key_path::parse(&p).expect("tracked origin path");
                                if path.starts_with(&old) {
                                    path.splice(..old.len(), new.clone());
                                    let p = rendered(&path);
                                    if o.layer == "run" {
                                        o.key_path = Some(p.clone());
                                    }
                                    (p, o)
                                } else {
                                    (p, o)
                                }
                            })
                            .collect();
                        selected = replacement;
                    }
                }
                prefix.push(selected);
                schema = schema.get("items").unwrap_or(&Value::Null);
                value = item;
            }
        }
    }
}
fn origin(path: &str) -> Origin {
    Origin {
        layer: "run".into(),
        source: "run:--set".into(),
        key_path: Some(path.into()),
        line: None,
        column: None,
    }
}
fn origins(
    value: &Value,
    schema: &Value,
    root: &Value,
    path: &[Segment],
    out: &mut BTreeMap<String, Origin>,
) {
    let p = rendered(path);
    out.insert(p.clone(), origin(&p));
    let schema = choose(schema, Some(value), root);
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let mut child = path.to_vec();
                child.push(Segment::Key(k.clone()));
                let next = child_schema(schema, k, Some(value), root).unwrap_or(&Value::Null);
                origins(v, next, root, &child, out)
            }
        }
        Value::Array(items) => {
            let set = schema.get("x-plugness-collection").and_then(Value::as_str) == Some("set");
            let id = schema.get("x-plugness-unique-key").and_then(Value::as_str);
            for (i, v) in items.iter().enumerate() {
                let key = if set {
                    let v = id.and_then(|k| v.get(k)).unwrap_or(v);
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                } else {
                    i.to_string()
                };
                let mut child = path.to_vec();
                child.push(Segment::Selector(key));
                origins(
                    v,
                    schema.get("items").unwrap_or(&Value::Null),
                    root,
                    &child,
                    out,
                )
            }
        }
        _ => {}
    }
}
/// Apply all arguments transactionally. A failure leaves every resource unchanged.
pub fn apply(
    resources: &mut BTreeMap<(String, String), Tracked>,
    selector: Option<&str>,
    args: &[String],
) -> Result<(), MergeError> {
    if args.len() > 256 {
        return Err(error("PLG-2006", "", "set_args exceeds 256"));
    }
    let mut staged = resources.clone();
    for (argument_index, arg) in args.iter().enumerate() {
        let result = (|| -> Result<(), MergeError> {
            let (lhs, text) = arg.split_once('=').ok_or_else(|| {
                error(
                    "PLG-3107",
                    "",
                    format!("argument {argument_index} requires key=value"),
                )
            })?;
            let (kind, name, path) = if let Some((target, path)) = lhs.split_once(':') {
                let (kind, name) = target
                    .split_once('/')
                    .ok_or_else(|| error("PLG-3107", path, "target must be Kind/name"))?;
                (kind, name, path)
            } else {
                (
                    "Blueprint",
                    selector.ok_or_else(|| error("PLG-3114", lhs, "no target Blueprint"))?,
                    lhs,
                )
            };
            let mut segments =
                key_path::parse(path).map_err(|_| error("PLG-3107", path, "invalid key path"))?;
            if segments.first() != Some(&Segment::Key("spec".into())) || segments.len() < 2 {
                return Err(error(
                    "PLG-3104",
                    path,
                    "run arguments must target spec keys",
                ));
            }
            if let Some(Segment::Key(first)) = segments.get(1) {
                if matches!(first.as_str(), "use" | "include")
                    || (first == "limits" && matches!(kind, "Project" | "Blueprint"))
                    || (first == "rules" && matches!(kind, "Project" | "Blueprint"))
                {
                    return Err(error(
                        "PLG-3114",
                        path,
                        "run argument cannot target surface control or limits",
                    ));
                }
            }
            let operation = segments.last().and_then(|s| match s {
                Segment::Key(k) if matches!(k.as_str(), "$append" | "$prepend") => Some(k.clone()),
                _ => None,
            });
            if operation.is_some() {
                segments.pop();
                if segments.len() < 2 {
                    return Err(error("PLG-3104", path, "list operation requires a field"));
                }
            }
            if segments
                .iter()
                .any(|s| matches!(s,Segment::Key(k) if k.starts_with('$')))
            {
                return Err(error(
                    "PLG-3104",
                    path,
                    "list operation must be final path segment",
                ));
            }
            let resource = staged
                .get_mut(&(kind.to_string(), name.to_string()))
                .ok_or_else(|| {
                    error(
                        "PLG-3114",
                        path,
                        format!("no target resource {kind}/{name}"),
                    )
                })?;
            let (concrete, schema) = locate(kind, &resource.value, &segments[1..])?;
            let parsed = iac_syntax::parse(text.as_bytes());
            if let Some(d) = parsed.diagnostics.first() {
                return Err(error(
                    "PLG-3107",
                    path,
                    format!("argument {argument_index}: {}", d.message),
                ));
            }
            if parsed.documents.len() != 1 {
                return Err(error("PLG-3107", path, "value must be one flow node"));
            }
            let mut node = parsed.documents.into_iter().next().unwrap();
            if matches!(node.style, Style::Block | Style::Literal | Style::Folded) {
                return Err(error("PLG-3107", path, "value must be one flow node"));
            }
            if let Some(op) = &operation {
                node = synthetic(Ast::Mapping(vec![(key(op), node)]));
            }
            let wrapped = envelope(node, &segments[1..]);
            let converted =
                iac_model::contribution::validate_contribution(kind, name, &wrapped, "run:--set")
                    .map_err(|ds| {
                    let d = &ds[0];
                    error(
                        d.code,
                        &d.key_path,
                        format!("argument {argument_index}: {}", d.message),
                    )
                })?;
            let converted = unwrapped(&converted, &segments[1..])
                .ok_or_else(|| {
                    error(
                        "PLG-3107",
                        path,
                        "surface transform removed argument target",
                    )
                })?
                .clone();
            let absolute = rendered(&segments);
            let mut overlay = Tracked {
                value: converted,
                origins: BTreeMap::new(),
            };
            origins(
                &overlay.value,
                &schema,
                iac_model::assets::schema(kind).unwrap(),
                &segments,
                &mut overlay.origins,
            );
            let base = get(&resource.value, &concrete).map(|value| {
                let mut relevant: BTreeMap<_, _> = resource
                    .origins
                    .iter()
                    .filter(|(p, _)| is_below(p, &segments))
                    .map(|(p, o)| (p.clone(), o.clone()))
                    .collect();
                if !relevant.contains_key(&absolute) {
                    for n in (1..segments.len()).rev() {
                        if let Some(o) = resource.origins.get(&rendered(&segments[..n])) {
                            relevant.insert(absolute.clone(), o.clone());
                            break;
                        }
                    }
                }
                Tracked {
                    value: value.clone(),
                    origins: relevant,
                }
            });
            let mut merged = kernel::merge_at(kind, &absolute, base.as_ref(), &overlay)?;
            for (path, origin) in &mut merged.origins {
                if origin.layer == "run"
                    && origin
                        .key_path
                        .as_ref()
                        .is_some_and(|p| p.contains(".$append") || p.contains(".$prepend"))
                {
                    origin.key_path = Some(path.clone());
                }
            }
            assign(&mut resource.value, &concrete, merged.value)?;
            resource.origins.retain(|p, _| !is_below(p, &segments));
            resource.origins.extend(merged.origins);
            rekey_changed_set_elements(kind, resource, &segments, &concrete);
            Ok(())
        })();
        if let Err(mut e) = result {
            if !e.message.contains(&format!("argument {argument_index}")) {
                e.message = format!("argument {argument_index}: {}", e.message);
            }
            if !e.origins.iter().any(|o| o.layer == "run") {
                e.origins.push(Origin {
                    layer: "run".into(),
                    source: "run:--set".into(),
                    key_path: key_path::parse(&e.key_path)
                        .ok()
                        .map(|_| e.key_path.clone()),
                    line: None,
                    column: None,
                });
            }
            return Err(e);
        }
    }
    *resources = staged;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn resources() -> BTreeMap<(String, String), Tracked> {
        BTreeMap::from([
            (
                ("Blueprint".into(), "coder".into()),
                Tracked {
                    value: json!({"tools":["Read"],"instructions":"do","fence":{"fs":"workcell","net":"off","shell":"off"}}),
                    origins: BTreeMap::from([(
                        "spec".into(),
                        Origin {
                            layer: "blueprint".into(),
                            source: "coder.yaml".into(),
                            key_path: None,
                            line: Some(1),
                            column: Some(1),
                        },
                    )]),
                },
            ),
            (
                ("Project".into(), "app".into()),
                Tracked {
                    value: json!({"domains":[{"id":"default","paths":["."]}],"classes":{"standard":{"model":"sonnet","effort":"medium","max_turns":40}}}),
                    origins: BTreeMap::new(),
                },
            ),
        ])
    }
    #[test]
    fn yf_mrg_15_run_order_flow_types_and_target_selection() {
        let mut r = resources();
        apply(
            &mut r,
            Some("coder"),
            &[
                "spec.class=fast".into(),
                "spec.class=deep".into(),
                "spec.tools.$append=[Grep]".into(),
                "Project/app:spec.classes.standard.max_turns=60".into(),
                "spec.web=on".into(),
            ],
        )
        .unwrap();
        let b = &r[&("Blueprint".into(), "coder".into())];
        assert_eq!(b.value["class"], "deep");
        assert_eq!(b.value["web"], "on");
        assert_eq!(b.value["tools"], json!(["Grep", "Read"]));
        assert_eq!(
            b.origins["spec.tools[Grep]"].key_path.as_deref(),
            Some("spec.tools[Grep]")
        );
        assert_eq!(b.origins["spec.class"].layer, "run");
        assert_eq!(
            b.origins["spec.class"].key_path.as_deref(),
            Some("spec.class")
        );
        assert_eq!(
            r[&("Project".into(), "app".into())].value["classes"]["standard"]["max_turns"],
            60
        );
    }
    #[test]
    fn yf_mrg_15_run_rejects_restricted_unknown_malformed_and_rolls_back() {
        for (arg, code) in [
            ("spec.use=[plugness:pack/readonly@1]", "PLG-3114"),
            ("spec.rules=[]", "PLG-3114"),
            ("spec.limits.tools=[Bash]", "PLG-3114"),
            ("Project/app:spec.limits={}", "PLG-3114"),
            ("spec.unknown=true", "PLG-3104"),
            ("spec.tools=Read", "PLG-3106"),
            ("spec.tools=[Read]\n---\n[Write]", "PLG-3107"),
            ("spec.class=|\n  deep", "PLG-3107"),
            ("metadata.name=else", "PLG-3104"),
            ("spec.tools.$append.extra=[]", "PLG-3104"),
        ] {
            let mut r = resources();
            let before = r[&("Blueprint".into(), "coder".into())].value.clone();
            let e = apply(
                &mut r,
                Some("coder"),
                &["spec.class=deep".into(), arg.into()],
            )
            .unwrap_err();
            assert_eq!(e.code, code, "{arg}: {}", e.message);
            assert_eq!(r[&("Blueprint".into(), "coder".into())].value, before);
        }
        assert_eq!(
            apply(&mut resources(), None, &["spec.class=deep".into()])
                .unwrap_err()
                .code,
            "PLG-3114"
        );
        assert_eq!(
            apply(
                &mut resources(),
                Some("missing"),
                &["spec.class=deep".into()]
            )
            .unwrap_err()
            .code,
            "PLG-3114"
        );
        assert_eq!(
            apply(
                &mut resources(),
                Some("coder"),
                &vec!["spec.class=deep".into(); 257]
            )
            .unwrap_err()
            .code,
            "PLG-2006"
        );
        assert!(
            apply(
                &mut resources(),
                Some("coder"),
                &vec!["spec.class=deep".into(); 256]
            )
            .is_ok()
        );
    }
    #[test]
    fn yf_mrg_15_run_selectors_partial_maps_and_schema_default_operations() {
        let mut r = resources();
        apply(
            &mut r,
            Some("coder"),
            &[
                "spec.fence={shell: on}".into(),
                "spec.shield.$append=[mine]".into(),
                "Project/app:spec.domains[default].paths=[src/]".into(),
            ],
        )
        .unwrap();
        let b = &r[&("Blueprint".into(), "coder".into())];
        assert_eq!(b.value["fence"]["fs"], "workcell");
        assert_eq!(b.value["fence"]["shell"], "on");
        assert_eq!(b.value["shield"], json!(["mine", "shield-basic"]));
        assert_eq!(
            r[&("Project".into(), "app".into())].value["domains"][0]["paths"],
            json!(["src"])
        );
        assert_eq!(
            apply(&mut r, Some("coder"), &["spec.tools[Missing]=Write".into()])
                .unwrap_err()
                .code,
            "PLG-3107"
        );
    }

    #[test]
    fn yf_mrg_15_run_indexed_policy_and_exact_amounts() {
        let mut r = resources();
        r.insert(("Policy".into(),"p".into()),Tracked {value:json!({"rules":[{"id":"first","tool":"Bash","decide":"allow","match":{"argv":["git"]}}]}),origins:BTreeMap::new()});
        r.insert(
            ("Budget".into(), "budget".into()),
            Tracked {
                value: json!({"limits":{"task_usd":"1"}}),
                origins: BTreeMap::new(),
            },
        );
        apply(
            &mut r,
            None,
            &[
                "Policy/p:spec.rules[0].decide=deny".into(),
                "Policy/p:spec.rules[0].match.argv.$append=[status]".into(),
                "Budget/budget:spec.limits.task_usd=123456789.123456".into(),
            ],
        )
        .unwrap();
        assert_eq!(
            r[&("Policy".into(), "p".into())].value["rules"][0]["decide"],
            "deny"
        );
        assert_eq!(
            r[&("Policy".into(), "p".into())].value["rules"][0]["match"]["argv"],
            json!(["git", "status"])
        );
        assert_eq!(
            r[&("Budget".into(), "budget".into())].value["limits"]["task_usd"],
            "123456789.123456"
        );
    }
    #[test]
    fn yf_mrg_15_run_rekeys_changed_set_identity_origins() {
        let mut r = resources();
        apply(
            &mut r,
            Some("coder"),
            &[
                "spec.tools[Read]=Write".into(),
                "Project/app:spec.domains[default].id=renamed".into(),
            ],
        )
        .unwrap();
        assert_eq!(
            r[&("Blueprint".into(), "coder".into())].origins["spec.tools[Write]"]
                .key_path
                .as_deref(),
            Some("spec.tools[Write]")
        );
        assert_eq!(
            r[&("Project".into(), "app".into())].origins["spec.domains[renamed].id"].layer,
            "run"
        );
    }
}
