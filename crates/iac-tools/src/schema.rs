//! Deterministic authoring schemas composed from the embedded core schemas.
use serde_json::{Map, Value, json};
fn annotations(from: &Value, to: &mut Value) {
    for key in [
        "x-plugness-mutability",
        "x-plugness-apply",
        "x-plugness-merge",
    ] {
        if let Some(v) = from.get(key) {
            to[key] = v.clone();
        }
    }
}
fn choice(original: Value, other: Value) -> Value {
    let mut result = json!({"oneOf":[original.clone(),other]});
    annotations(&original, &mut result);
    result
}
fn surface(v: &mut Value, path: &str) {
    if let Some(o) = v.as_object_mut() {
        o.remove("$id");
    }
    for key in ["properties", "patternProperties", "$defs"] {
        if let Some(properties) = v.get_mut(key).and_then(Value::as_object_mut) {
            for (name, child) in properties {
                surface(child, &format!("{path}.{name}"));
            }
        }
    }
    for key in ["items", "additionalProperties", "not", "if", "then", "else"] {
        if let Some(child) = v.get_mut(key) {
            surface(child, &format!("{path}.{key}"));
        }
    }
    for key in ["allOf", "anyOf", "oneOf", "prefixItems"] {
        if let Some(items) = v.get_mut(key).and_then(Value::as_array_mut) {
            for child in items {
                surface(child, path);
            }
        }
    }
    if v["x-plugness-type"] == "UsdAmount" {
        *v = choice(v.clone(), json!({"type":"number","minimum":0}));
        return;
    }
    if v["type"] == "array" {
        if path.ends_with(".domains") {
            v["items"] = choice(
                v["items"].clone(),
                json!({"type":"string","pattern":"^[a-z][a-z0-9-]{0,31}$"}),
            );
        }
        let original = v.clone();
        let array = if path.ends_with(".glob") {
            choice(original.clone(), json!({"type":"string","minLength":1}))
        } else {
            original.clone()
        };
        let operation = json!({"type":"object","additionalProperties":false,"minProperties":1,"properties":{"$append":original.clone(),"$prepend":original}});
        *v = choice(array, operation);
    }
}
fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","additionalProperties":false,"properties":properties,"required":required})
}
fn array(item: Value) -> Value {
    json!({"type":"array","items":item})
}
fn name() -> Value {
    json!({"type":"string","pattern":"^[a-z0-9][a-z0-9-]{0,63}$"})
}
fn shorthand() -> Value {
    let reference = object(json!({"reference":name()}), &["reference"]);
    let mut apply = object(
        json!({
            "guardrails":object(json!({"file_access":{"enum":["read_only","workcell","paths"]},"paths":array(json!({"type":"string"})),"network":{"enum":["off","egress"]},"shell":{"enum":["off","on"]},"web":{"enum":["off","on"]},"egress":name(),"enforcement":{"enum":["required","L1","L2","L3"]}}),&[]),
            "context":object(json!({"brief":name(),"references":array(json!({"type":"string","pattern":"^file://.+$"}))}),&[]),
            "tools":object(json!({"references":array(json!({"type":"string"}))}),&["references"]),
            "output":object(json!({"required_fields":array(json!({"type":"string"}))}),&["required_fields"]),
            "check":reference.clone(),"budget":reference,
            "policy":object(json!({"rules":array(plugness_ir::schema::schema_document("Policy").unwrap()["properties"]["rules"]["items"].clone())}),&["rules"]),
            "shield":object(json!({"references":array(name()),"input":plugness_ir::schema::schema_document("Shield").unwrap()["properties"]["input"].clone(),"output":plugness_ir::schema::schema_document("Shield").unwrap()["properties"]["output"].clone()}),&[]),
            "watch":object(json!({"alarms":plugness_ir::schema::schema_document("Watch").unwrap()["properties"]["alarms"].clone()}),&["alarms"])
        }),
        &[],
    );
    apply["minProperties"] = json!(1);
    object(
        json!({"id":{"type":"string","pattern":"^[a-z0-9][a-z0-9_-]{0,39}$"},"target":{"oneOf":[object(json!({"role":{"type":"string"}}),&["role"]),object(json!({"blueprint":name()}),&["blueprint"]),object(json!({"handle":{"type":"string"}}),&["handle"])]},"when":{"enum":["before_assignment","before_turn","on_input","before_tool","after_tool","on_complete","on_period"]},"apply":apply,"on_unavailable":{"enum":["reject_assignment","warn"]}}),
        &["id", "when", "apply"],
    )
}
pub fn kind(kind: &str) -> Option<Value> {
    let mut spec = plugness_ir::schema::schema_document(kind).ok()?;
    let mut defs = spec
        .as_object_mut()?
        .remove("$defs")
        .unwrap_or_else(|| json!({}));
    spec.as_object_mut()?.remove("$schema");
    spec.as_object_mut()?.remove("$id");
    if kind == "Project" {
        let original=spec["properties"]["default_domain"].clone();
        spec["properties"]["default_domain"]=json!({"anyOf":[original.clone(),{"type":"null"}],"description":"Null explicitly preserves absence in emitted IR; omission derives the sole domain."});
        for (key,value) in original.as_object().unwrap(){if key.starts_with("x-plugness-"){spec["properties"]["default_domain"][key]=value.clone();}}
    }
    if matches!(kind, "Project" | "Blueprint") {
        spec["properties"]["use"] = array(
            json!({"type":"string","pattern":"^plugness:pack/[a-z0-9][a-z0-9-]*@[1-9][0-9]*$"}),
        );
        spec["properties"]["rules"] = array(shorthand());
        let policy = plugness_ir::schema::schema_document("Policy").unwrap();
        if let Some(other) = policy["$defs"].as_object() {
            for (k, v) in other {
                defs[k] = v.clone();
            }
        }
    }
    if kind == "Project" {
        spec["properties"]["include"] = array(json!({"type":"string","minLength":1}));
    }
    for (k, field) in [
        ("Blueprint", "instructions"),
        ("Brief", "template"),
        ("Check", "schema"),
        ("Budget", "pricing"),
    ] {
        if kind == k {
            let original = spec["properties"][field].clone();
            let mut replacement =
                json!({"anyOf":[original.clone(),{"type":"string","pattern":"^file://.+$"}]});
            annotations(&original, &mut replacement);
            spec["properties"][field] = replacement;
        }
    }
    // A condition mapping can combine atom keys; nesting remains local and bounded by compiler.
    if let Some(branches) = defs["condition"]["oneOf"].as_array() {
        let mut properties = Map::new();
        for branch in branches {
            if let Some(p) = branch["properties"].as_object() {
                properties.extend(p.clone());
            }
        }
        defs["condition"] = json!({"type":"object","additionalProperties":false,"minProperties":1,"properties":properties});
    }
    surface(&mut spec, "spec");
    surface(&mut defs, "$defs");
    let mut result = object(
        json!({"apiVersion":{"const":"plugness/v1alpha1"},"kind":{"const":kind},"metadata":object(json!({"name":name(),"description":{"type":"string"}}),&["name"]),"spec":spec}),
        &["apiVersion", "kind", "metadata", "spec"],
    );
    result["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
    result["$defs"] = defs;
    Some(result)
}
pub fn bundle() -> Value {
    let mut schemas = Vec::new();
    let mut variants = Vec::new();
    for k in plugness_ir::document::KINDS {
        let mut schema = kind(k).unwrap();
        let key = k.to_lowercase();
        schemas.push(json!({"kind":k,"file":format!("{key}.schema.json"),"schema":schema}));
        // Isolate local definition namespaces for the union schema.
        fn refs(v: &mut Value, prefix: &str) {
            match v {
                Value::Object(o) => {
                    for (k, v) in o {
                        if k == "$ref" {
                            if let Some(s) = v.as_str().and_then(|s| s.strip_prefix("#/$defs/")) {
                                *v = json!(format!("#/$defs/{prefix}/$defs/{s}"));
                            }
                        } else {
                            refs(v, prefix);
                        }
                    }
                }
                Value::Array(a) => {
                    for v in a {
                        refs(v, prefix)
                    }
                }
                _ => {}
            }
        }
        refs(&mut schema, &key);
        variants.push((key, schema));
    }
    let defs: Map<String, Value> = variants.iter().cloned().collect();
    schemas.push(json!({"kind":"*","file":"resource.schema.json","schema":{"$schema":"https://json-schema.org/draft/2020-12/schema","$defs":defs,"oneOf":variants.iter().map(|(k,_)|json!({"$ref":format!("#/$defs/{k}")})).collect::<Vec<_>>()}}));
    schemas.push(json!({"kind":"PackMeta","file":"pack-meta.schema.json","schema":object(json!({"apiVersion":{"const":"plugness/v1alpha1"},"kind":{"const":"PackMeta"},"name":name(),"version":{"type":"integer","minimum":1},"description":{"type":"string"},"scope":{"enum":["project","any"]},"uses":array(json!({"type":"string"})),"contentSha256":{"type":"string","pattern":"^[0-9a-f]{64}$"}}),&["apiVersion","kind","name","version","description","scope","uses","contentSha256"])}));
    json!({"schemas":schemas})
}
pub fn bytes(value: &Value) -> Vec<u8> {
    let mut result = serde_json::to_vec_pretty(value).expect("schema serializes");
    result.push(b'\n');
    result
}
#[cfg(test)]
mod tests {
    #[test]
    fn bundle_is_complete_local_and_retains_annotations() {
        let all = super::bundle();
        assert_eq!(all["schemas"].as_array().unwrap().len(), 17);
        let blueprint = super::kind("Blueprint").unwrap();
        assert!(
            blueprint["properties"]["spec"]["properties"]["use"]
                .get("oneOf")
                .is_some()
        );
        let core = plugness_ir::schema::schema_document("Blueprint").unwrap();
        for (k, v) in core["properties"].as_object().unwrap() {
            for a in [
                "x-plugness-mutability",
                "x-plugness-apply",
                "x-plugness-merge",
            ] {
                if let Some(expected) = v.get(a) {
                    assert_eq!(
                        &blueprint["properties"]["spec"]["properties"][k][a], expected,
                        "{k}.{a}"
                    );
                }
            }
        }
        assert_eq!(super::bytes(&all), super::bytes(&super::bundle()));
    }
}
