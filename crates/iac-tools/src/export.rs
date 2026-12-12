//! Files for the expanded YAML representation of a core IR document.
use serde_json::{Value, json};

fn origin_text(o: &Value) -> String {
    let source = o["source"].as_str().unwrap_or("");
    match o["layer"].as_str().unwrap_or("") {
        "run" => "run:--set".into(),
        "default" => "plugness:default".into(),
        "inferred" => format!(
            "inferred {}{}",
            o["derivation"]["rule"].as_str().unwrap_or(""),
            o["subject"]
                .as_str()
                .map(|s| format!(" [{s}]"))
                .unwrap_or_default()
        ),
        "project" | "blueprint" => match (o["line"].as_u64(), o["column"].as_u64()) {
            (Some(l), Some(c)) => format!("{source}:{l}:{c}"),
            _ => source.into(),
        },
        _ => source.into(),
    }
    .replace(['\r', '\n'], " ")
}

fn origin<'a>(origins: &'a Value, path: &str) -> Option<&'a Value> {
    let mut p = path;
    loop {
        if let Some(o) = origins.get(p) {
            return Some(o);
        }
        if let Some((parent, _)) = p.rsplit_once('.') {
            p = parent;
        } else {
            return origins.get("spec").or_else(|| origins.get(""));
        }
    }
}
fn emit(
    value: &Value,
    kind: &str,
    path: &str,
    origins: &Value,
    indent: usize,
    prefix: &str,
    out: &mut String,
) {
    let pad = " ".repeat(indent);
    if path.starts_with("spec") {
        if let Some(o) = origin(origins, path) {
            out.push_str(&format!("{pad}# from: {}\n", origin_text(o)));
        }
    }
    match value {
        Value::Object(m) if !m.is_empty() => {
            if !prefix.is_empty() {
                out.push_str(&format!("{pad}{}\n", prefix.trim_end()));
            }
            let next = indent + if prefix.is_empty() { 0 } else { 2 };
            let keys: Vec<_> = crate::yaml::order(kind, path).split_whitespace().collect();
            let mut entries: Vec<_> = m.iter().collect();
            entries.sort_by(|(a, _), (b, _)| {
                keys.iter()
                    .position(|k| k == a)
                    .unwrap_or(keys.len())
                    .cmp(&keys.iter().position(|k| k == b).unwrap_or(keys.len()))
                    .then_with(|| a.encode_utf16().cmp(b.encode_utf16()))
            });
            for (k, v) in entries {
                emit(
                    v,
                    kind,
                    &if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    },
                    origins,
                    next,
                    &format!("{}: ", crate::yaml::quoted(k)),
                    out,
                );
            }
        }
        Value::Array(a) if !a.is_empty() => {
            out.push_str(&format!("{pad}{}\n", prefix.trim_end()));
            for (i, v) in a.iter().enumerate() {
                emit(
                    v,
                    kind,
                    &format!("{path}[{i}]"),
                    origins,
                    indent + 2,
                    "- ",
                    out,
                );
            }
        }
        Value::String(s)
            if s.contains('\n')
                || (s.starts_with("file://")
                    && ["instructions", "template", "reason"]
                        .iter()
                        .any(|key| path.ends_with(key))) =>
        {
            let chomp = if s.ends_with("\n\n") {
                "|+"
            } else if s.ends_with('\n') {
                "|"
            } else {
                "|-"
            };
            out.push_str(&format!("{pad}{prefix}{chomp}\n"));
            for line in s.split_terminator('\n') {
                out.push_str(&format!("{pad}  {line}\n"));
            }
        }
        _ => {
            let scalar = match value {
                Value::String(s) => crate::yaml::quoted(s),
                _ => value.to_string(),
            };
            out.push_str(&format!("{pad}{prefix}{scalar}\n"));
        }
    }
}
fn path(kind: &str, name: &str) -> String {
    if kind == "Project" {
        return "plugness.yaml".into();
    }
    if kind == "Extension" {
        return format!("plugness_ext/{name}/extension.yaml");
    }
    let folder = match kind {
        "Blueprint" => "blueprints",
        "Policy" => "policies",
        "Shield" => "shields",
        "Brief" => "briefs",
        "Check" => "checks",
        "Connector" => "connectors",
        "Egress" => "egress",
        "Routes" => "routes",
        "Budget" => "budgets",
        "Operations" => "operations",
        "Knowledge" => "knowledge",
        "Cache" => "caches",
        "Watch" => "watch",
        _ => unreachable!(),
    };
    let reserved = ["con", "prn", "aux", "nul"].contains(&name)
        || name
            .strip_prefix("com")
            .or_else(|| name.strip_prefix("lpt"))
            .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'));
    format!(
        ".plugness/{folder}/{}{name}.yaml",
        if reserved { "_" } else { "" }
    )
}
/// Validates the wire document; the protocol layer additionally recompiles these
/// files through the actual model/merge pipeline before returning them.
pub fn files(ir: &Value) -> Result<Vec<(String, String)>, String> {
    let errors = plugness_ir::document::schema_errors(ir);
    if !errors.is_empty() {
        return Err(format!("invalid IR: {errors:?}"));
    }
    let mut files = Vec::new();
    for r in ir["resources"].as_array().ok_or("resources is required")? {
        let kind = r["kind"].as_str().ok_or("kind is required")?;
        let name = r["name"].as_str().ok_or("name is required")?;
        let p = path(kind, name);
        let schema = if kind == "Project" {
            ".plugness/schema/"
        } else if kind == "Extension" {
            "../../.plugness/schema/"
        } else {
            "../schema/"
        };
        let mut content = format!(
            "# yaml-language-server: $schema={schema}{}.schema.json\n",
            kind.to_ascii_lowercase()
        );
        let mut doc = json!({"apiVersion":iac_model::API_VERSION,"kind":kind,"metadata":{"name":name},"spec":r["spec"]});
        if kind == "Project" && doc["spec"].get("default_domain").is_none() {
            doc["spec"]["default_domain"] = Value::Null;
        }
        emit(&doc, kind, "", &r["origin"], 0, "", &mut content);
        let content = crate::yaml::format(content.as_bytes())
            .map_err(|e| format!("cannot render YAML: {e:?}"))?;
        files.push((p, content));
    }
    files.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    Ok(files)
}
pub fn resource_values(ir: &Value) -> Value {
    let normalized = plugness_ir::document::normalize(ir).ok();
    let ir = normalized.as_ref().map_or(ir, |n| &n.value);
    let mut resources: Vec<_> = ir["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| json!({"kind":r["kind"],"name":r["name"],"spec":r["spec"]}))
        .collect();
    resources.sort_by_key(|r| (r["kind"].to_string(), r["name"].to_string()));
    Value::Array(resources)
}

#[cfg(test)]
mod origin_tests {
    #[test]
    fn ontology_inferred_origin_uses_ir_subject() {
        let origin = serde_json::json!({"layer":"inferred","source":"rules.ttl","subject":"https://example.org/#rule","derivation":{"rule":"R17","inputs":[]}});
        assert_eq!(
            super::origin_text(&origin),
            "inferred R17 [https://example.org/#rule]"
        );
    }
}
