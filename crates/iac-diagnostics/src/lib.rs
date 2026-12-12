//! YAML wire diagnostics: catalog messages, provenance, redaction and stable bounds.
use iac_merge::kernel::{MergeError, Origin};
use iac_model::Resource;
use iac_syntax::Position;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const MAX_DIAGNOSTICS: usize = 1000;
#[derive(Clone, Debug, PartialEq)]
pub struct WireDiagnostic {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub hint: Option<String>,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub resource: Option<Value>,
    pub key_path: Option<String>,
    pub origin: Option<Value>,
}

fn redact(text: &str, secrets: &[&str]) -> String {
    plugness_ir::secret_scan::redact(text, secrets)
        .replace("[redacted private-key content]", "<redacted>")
        .replace("[redacted]", "<redacted>")
}
/// Redact before truncating: truncation must not hide a known secret signature.
pub fn display_value(text: &str, secret_ref: bool) -> String {
    let text = if secret_ref {
        "<redacted>".into()
    } else {
        redact(text, &[])
    };
    if text.chars().count() > 80 {
        format!("{}...", text.chars().take(77).collect::<String>())
    } else {
        text
    }
}
impl WireDiagnostic {
    pub fn related_place(mut self, file: &str, line: usize, column: usize) -> Self {
        self.message.push_str(&format!(
            "; first defined at {}:{}:{}",
            redact(file, &[]),
            line,
            column
        ));
        self
    }
    pub fn to_json(&self) -> Value {
        let mut output = json!({"code":self.code,"severity":self.severity,"message":redact(&self.message,&[]),"hint":self.hint.as_ref().map(|s|redact(s,&[])),"file":self.file,"line":self.line,"column":self.column,"frontend":"yaml","more":format!("plugness explain {}",self.code),"resource":self.resource,"keyPath":self.key_path,"origin":self.origin});
        // Known credentials may occur in an invalid resource name/path as well.
        for key in ["file", "resource", "keyPath", "origin"] {
            if plugness_ir::secret_scan::known_form(&output[key].to_string()).is_some() {
                output[key] = Value::Null;
                if key == "file" {
                    output["line"] = Value::Null;
                    output["column"] = Value::Null;
                }
            }
        }
        output
    }
    pub fn at(mut self, file: &str, position: Option<Position>) -> Self {
        if !file.contains(':') && !file.starts_with(['/', '\\']) {
            self.file = Some(file.replace('\\', "/"));
            self.line = position.map(|p| p.line.max(1));
            self.column = position.map(|p| p.column.max(1));
        }
        self
    }
    pub fn redact_values(&mut self, secrets: &[&str]) {
        self.message = redact(&self.message, secrets);
        self.hint = self.hint.as_ref().map(|s| redact(s, secrets));
        for value in [&mut self.resource, &mut self.origin] {
            if value.as_ref().is_some_and(|v| {
                secrets
                    .iter()
                    .any(|s| !s.is_empty() && v.to_string().contains(s))
            }) {
                *value = None;
            }
        }
        if self
            .file
            .as_ref()
            .is_some_and(|v| secrets.iter().any(|s| !s.is_empty() && v.contains(s)))
        {
            self.file = None;
            self.line = None;
            self.column = None;
        }
        if self
            .key_path
            .as_ref()
            .is_some_and(|v| secrets.iter().any(|s| !s.is_empty() && v.contains(s)))
        {
            self.key_path = None;
        }
    }
    /// The project `use:` token is the user-facing location of a pack value.
    pub fn at_pack_use(mut self, file: &str, position: Position) -> Self {
        self.file = None;
        self.line = None;
        self.column = None;
        self.at(file, Some(position))
    }
}

fn template(text: &str, args: &BTreeMap<&str, String>) -> Result<String, String> {
    let mut result = String::new();
    let mut tail = text;
    while let Some(start) = tail.find('{') {
        result.push_str(&tail[..start]);
        let Some(end) = tail[start + 1..].find('}') else {
            return Err("unterminated catalog placeholder".into());
        };
        let end = start + 1 + end;
        let key = &tail[start + 1..end];
        result.push_str(
            args.get(key)
                .ok_or_else(|| format!("missing diagnostic argument: {key}"))?,
        );
        tail = &tail[end + 1..];
    }
    result.push_str(tail);
    Ok(result)
}
pub fn from_catalog(code: &str, args: &BTreeMap<&str, &str>) -> Result<WireDiagnostic, String> {
    let definition = plugness_types::errors::lookup(code)
        .ok_or_else(|| format!("unknown diagnostic code: {code}"))?;
    let args = args
        .iter()
        .map(|(k, v)| (*k, display_value(v, false)))
        .collect();
    Ok(WireDiagnostic {
        code: code.into(),
        severity: match definition.severity {
            plugness_types::errors::Severity::Warning => "warning",
            _ => "error",
        }
        .into(),
        message: template(definition.message, &args)?,
        hint: definition.hint.map(|s| template(s, &args)).transpose()?,
        file: None,
        line: None,
        column: None,
        resource: None,
        key_path: None,
        origin: None,
    })
}

fn quoted(message: &str) -> Option<&str> {
    let start = message.find('"')? + 1;
    let end = message[start..].find('"')? + start;
    Some(&message[start..end])
}
fn last_key(path: &str) -> String {
    plugness_ir::key_path::parse(path)
        .ok()
        .and_then(|p| p.last().cloned())
        .map(|s| match s {
            plugness_ir::key_path::Segment::Key(k)
            | plugness_ir::key_path::Segment::Selector(k) => k,
        })
        .unwrap_or_else(|| path.into())
}
fn value_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => "<missing>".into(),
    }
}
fn value_type(value: Option<&Value>) -> &'static str {
    match value {
        Some(Value::String(_)) => "string",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "integer",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
        _ => "null",
    }
}
fn raw_value_at<'a>(resource: &'a Resource, path: &str) -> Option<&'a Value> {
    use plugness_ir::key_path::Segment;
    let parts = plugness_ir::key_path::parse(path).ok()?;
    let mut value = &resource.spec;
    if parts.first() != Some(&Segment::Key("spec".into())) {
        return None;
    }
    for part in &parts[1..] {
        value = match part {
            Segment::Key(key) => value.get(key)?,
            Segment::Selector(key) => {
                if let Some(map) = value.as_object() {
                    map.get(key)?
                } else {
                    let items = value.as_array()?;
                    key.parse::<usize>()
                        .ok()
                        .and_then(|i| items.get(i))
                        .or_else(|| {
                            items.iter().find(|v| {
                                v.as_str() == Some(key)
                                    || ["id", "name", "to", "from"]
                                        .iter()
                                        .any(|k| v.get(k).and_then(Value::as_str) == Some(key))
                            })
                        })?
                }
            }
        };
    }
    Some(value)
}
fn secret_refs(resource: &Resource) -> Vec<&str> {
    fn walk<'a>(schema: &Value, value: &'a Value, result: &mut Vec<&'a str>, depth: usize) {
        if depth > 32 {
            return;
        }
        if schema["x-plugness-type"] == "SecretRef" {
            if let Some(s) = value.as_str() {
                result.push(s);
            }
            return;
        }
        for key in ["oneOf", "anyOf", "allOf"] {
            if let Some(branches) = schema[key].as_array() {
                for branch in branches {
                    walk(branch, value, result, depth + 1);
                }
            }
        }
        if let Some(map) = value.as_object() {
            for (key, v) in map {
                let child = schema["properties"]
                    .get(key)
                    .unwrap_or(&schema["additionalProperties"]);
                walk(child, v, result, depth + 1);
                if let Some(patterns) = schema["patternProperties"].as_object() {
                    for child in patterns.values() {
                        walk(child, v, result, depth + 1);
                    }
                }
            }
        }
        if let Some(items) = value.as_array() {
            for item in items {
                walk(&schema["items"], item, result, depth + 1);
            }
        }
    }
    let mut result = Vec::new();
    if let Some(schema) = iac_model::assets::schema(&resource.kind) {
        walk(schema, &resource.spec, &mut result, 0);
    }
    result
}
fn extract<'a>(pattern: &'a str, message: &str) -> Option<BTreeMap<&'a str, String>> {
    let mut args = BTreeMap::new();
    let mut pattern = pattern;
    let mut message = message;
    while let Some(start) = pattern.find('{') {
        message = message.strip_prefix(&pattern[..start])?;
        let end = pattern[start + 1..].find('}')? + start + 1;
        let key = &pattern[start + 1..end];
        pattern = &pattern[end + 1..];
        let literal_end = pattern.find('{').unwrap_or(pattern.len());
        let literal = &pattern[..literal_end];
        let length = if literal.is_empty() {
            message.len()
        } else {
            message.find(literal)?
        };
        args.insert(key, message[..length].into());
        message = &message[length..];
    }
    message.strip_prefix(pattern)?;
    Some(args)
}
fn catalog_arguments<'a>(
    code: &str,
    message: &str,
    path: &str,
    resource: Option<&Resource>,
) -> BTreeMap<&'a str, String> {
    let kind = resource.map(|r| r.kind.as_str()).unwrap_or("resource");
    let descriptor = plugness_ir::schema::resource_schema(kind);
    let actual = resource.and_then(|r| {
        descriptor
            .as_ref()
            .and_then(|s| s.value_at_path(&r.spec, path))
            .or_else(|| raw_value_at(r, path))
    });
    let first = quoted(message).unwrap_or(path);
    let mut a = BTreeMap::from([
        ("keyPath", path.into()),
        ("key", last_key(path)),
        ("Kind", kind.into()),
        ("kind", first.into()),
        ("name", first.into()),
        ("member", path.into()),
        ("value", value_text(actual)),
        (
            "detail",
            message
                .strip_prefix("syntax error: ")
                .unwrap_or(message)
                .into(),
        ),
        ("path", path.into()),
        ("directory", path.into()),
        ("ref", first.into()),
        ("iri", first.into()),
        ("resolved", path.into()),
        ("rule", message.into()),
        ("reason", message.into()),
        (
            "constraint",
            message
                .split_once("violates ")
                .map(|(_, s)| s)
                .unwrap_or(message)
                .into(),
        ),
        ("constraintHint", "check the declared constraint".into()),
        ("condition", message.into()),
        (
            "expected",
            descriptor
                .as_ref()
                .and_then(|d| resource.and_then(|r| d.expected_type_at_path(&r.spec, path)))
                .unwrap_or("the declared schema type")
                .into(),
        ),
        ("actual", value_type(actual).into()),
        ("kinds", iac_model::KINDS.join(", ")),
        (
            "allowed",
            descriptor
                .as_ref()
                .and_then(|d| resource.and_then(|r| d.allowed_values_at_path(&r.spec, path)))
                .map(|v| v.join(", "))
                .unwrap_or_else(|| "the declared enumeration".into()),
        ),
    ]);
    if let Some((_, v)) = message.split_once("must be of type ") {
        a.insert("expected", v.into());
    }
    match code {
        "PLG-1002" => {
            a.insert("resolved", first.into());
        }
        "PLG-1004" | "PLG-1005" | "PLG-1006" | "PLG-1007" | "PLG-1301" => {
            a.insert("path", first.into());
        }
        "PLG-1101" => {
            a.insert(
                "name",
                first.strip_prefix("plugness:pack/").unwrap_or(first).into(),
            );
        }
        "PLG-2001" => {
            a.insert("key", first.into());
            if let Some(tail) = message.split_once("first defined at line ").map(|(_, s)| s) {
                a.insert(
                    "line",
                    tail.chars().take_while(char::is_ascii_digit).collect(),
                );
            }
        }
        "PLG-2002" => {
            a.insert("name", first.into());
        }
        "PLG-2003" => {
            a.insert("tag", first.into());
        }
        "PLG-2006" => {
            let p: Vec<_> = message.split_whitespace().collect();
            if p.len() >= 6 {
                a.insert("limitName", p[0].into());
                a.insert("value", p[1].into());
                a.insert("limit", p[p.len() - 1].into());
            }
        }
        "PLG-2007" => {
            a.insert(
                "offset",
                message.split_whitespace().last().unwrap_or("0").into(),
            );
        }
        "PLG-3102" => {
            a.insert("value", first.into());
        }
        _ => {}
    }
    a
}
/// Catalog-first rendering with explicit context overrides. Unknown placeholder
/// evidence is represented honestly rather than fabricating a value.
pub fn from_message(
    code: &str,
    message: &str,
    path: &str,
    resource: Option<&Resource>,
    arguments: &BTreeMap<&str, &str>,
) -> WireDiagnostic {
    let mut args = catalog_arguments(code, message, path, resource);
    let definition = plugness_types::errors::lookup(code);
    if let Some(definition) = definition {
        if let Some(extracted) = extract(definition.message, message) {
            args.extend(extracted);
        }
    }
    for (key, value) in arguments {
        args.insert(*key, (*value).into());
    }
    if let Some(resource) = resource {
        let refs = secret_refs(resource);
        for value in args.values_mut() {
            *value = redact(value, &refs);
        }
    }
    if let Some(definition) = definition {
        for text in [Some(definition.message), definition.hint]
            .into_iter()
            .flatten()
        {
            let mut tail = text;
            while let Some(start) = tail.find('{') {
                let Some(end) = tail[start + 1..].find('}') else {
                    break;
                };
                let end = start + 1 + end;
                let key = &tail[start + 1..end];
                args.entry(key).or_insert_with(|| "<unavailable>".into());
                tail = &tail[end + 1..];
            }
        }
    }
    let refs = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut diagnostic = from_catalog(code, &refs).unwrap_or_else(|_| WireDiagnostic {
        code: "PLG-3107".into(),
        severity: "error".into(),
        message: format!(
            "{path}: value \"<unavailable>\" violates {}",
            display_value(message, false)
        ),
        hint: None,
        file: None,
        line: None,
        column: None,
        resource: None,
        key_path: None,
        origin: None,
    });
    if code == "PLG-3104" && !arguments.contains_key("suggestion") {
        diagnostic.hint = None;
    }
    diagnostic
}

pub fn origin_json(origin: &Origin) -> Value {
    let mut value = json!({"layer":origin.layer,"source":origin.source});
    if let Some(path) = origin
        .key_path
        .as_ref()
        .filter(|path| plugness_ir::key_path::parse(path).is_ok())
    {
        value["keyPath"] = json!(path);
    }
    if let Some(line) = origin.line {
        value["line"] = json!(line);
    }
    if let Some(column) = origin.column {
        value["column"] = json!(column);
    }
    value
}
fn attach(
    mut d: WireDiagnostic,
    path: &str,
    resource: Option<&Resource>,
    origin: Option<&Origin>,
) -> WireDiagnostic {
    if let Some(r) = resource.filter(|r| {
        iac_model::KINDS.contains(&r.kind.as_str())
            && r.name.parse::<plugness_types::Name>().is_ok()
    }) {
        d.resource = Some(json!({"kind":r.kind,"name":r.name}));
        d.key_path = Some(canonical_path(r, path));
    }
    if let Some(o) = origin {
        d.origin = Some(origin_json(o));
        d.key_path = Some(
            resource
                .map(|r| canonical_path(r, path))
                .unwrap_or_else(|| path.into()),
        );
        if o.layer == "run" || o.layer == "pack" {
            d.file = None;
            d.line = None;
            d.column = None;
        } else {
            d = d.at(
                &o.source,
                Some(Position {
                    line: o.line.unwrap_or(1),
                    column: o.column.unwrap_or(1),
                    offset: 0,
                }),
            );
        }
    }
    if d.key_path
        .as_ref()
        .is_some_and(|path| plugness_ir::key_path::parse(path).is_err())
    {
        d.key_path = None;
    }
    d
}
fn canonical_path(resource: &Resource, path: &str) -> String {
    use plugness_ir::key_path::{Segment, parse, render};
    let Ok(mut parts) = parse(path) else {
        return path.into();
    };
    let Some(schema) = plugness_ir::schema::resource_schema(&resource.kind) else {
        return path.into();
    };
    for i in 1..parts.len() {
        if let Segment::Selector(selector) = &parts[i] {
            if let Ok(index) = selector.parse::<usize>() {
                let parent = render(&parts[..i]).unwrap_or_default();
                if let Some(Value::Array(items)) = schema.value_at_path(&resource.spec, &parent) {
                    if let Some(Value::String(value)) = items.get(index) {
                        // Canonical string sets are known through the exported core asset.
                        let mut shape = iac_model::assets::schema(&resource.kind).unwrap();
                        for part in &parts[1..i] {
                            if let Segment::Key(key) = part {
                                shape = &shape["properties"][key];
                            } else {
                                shape = &shape["items"];
                            }
                        }
                        if shape["uniqueItems"] == true {
                            parts[i] = Segment::Selector(value.clone());
                        }
                    }
                }
            }
        }
    }
    render(&parts).unwrap_or_else(|_| path.into())
}

pub fn from_syntax(file: &str, error: &iac_syntax::Diagnostic) -> WireDiagnostic {
    duplicate_location(
        from_message(error.code, &error.message, "", None, &BTreeMap::new())
            .at(file, Some(error.position)),
        file,
        &error.message,
    )
}
fn duplicate_location(d: WireDiagnostic, file: &str, message: &str) -> WireDiagnostic {
    fn number(message: &str, marker: &str) -> Option<usize> {
        message
            .split_once(marker)?
            .1
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    }
    if d.code == "PLG-2001" {
        if let (Some(line), Some(column)) = (
            number(message, "first defined at line "),
            number(message, "first column "),
        ) {
            return d.related_place(file, line, column);
        }
    }
    d
}
pub fn from_loader(error: &iac_loader::LoadError) -> Vec<WireDiagnostic> {
    let mut result = Vec::new();
    let mut pending = vec![error];
    while let Some(e) = pending.pop() {
        let mut d = from_message(e.code, &e.message, &e.path, None, &BTreeMap::new()).at(
            &e.path,
            e.position.as_deref().copied().or(Some(Position {
                line: 1,
                column: 1,
                offset: 0,
            })),
        );
        if let Some(hint) = &e.hint {
            d.hint = Some(redact(hint, &[]));
        }
        result.push(duplicate_location(d, &e.path, &e.message));
        pending.extend(e.related.iter().rev());
    }
    result
}
pub fn from_model(error: &iac_model::Diagnostic, resource: Option<&Resource>) -> WireDiagnostic {
    let mut d = from_message(
        error.code,
        &error.message,
        &error.key_path,
        resource,
        &BTreeMap::new(),
    )
    .at(&error.file, Some(error.position));
    if let Some(hint) = &error.hint {
        d.hint = Some(redact(hint, &[]));
    }
    let origin = resource.map(|r| Origin {
        layer: match &r.layer {
            iac_model::Layer::Pack(_) => "pack",
            _ if r.kind == "Blueprint" => "blueprint",
            _ => "project",
        }
        .into(),
        source: match &r.layer {
            iac_model::Layer::Pack(pack) => {
                if pack.starts_with("plugness:pack/") {
                    pack.clone()
                } else {
                    format!("plugness:pack/{pack}")
                }
            }
            _ => r.file.clone(),
        },
        key_path: Some(error.key_path.clone()),
        line: Some(error.position.line),
        column: Some(error.position.column),
    });
    d = attach(d, &error.key_path, resource, origin.as_ref());
    if error.key_path.contains("secrets") {
        if let Some(r) = resource {
            if let Some(schema) = plugness_ir::schema::resource_schema(&r.kind) {
                if let Some(Value::String(value)) = schema.value_at_path(&r.spec, &error.key_path) {
                    d.redact_values(&[value]);
                }
            }
        }
    }
    d
}
pub fn from_merge(error: &MergeError, resource: Option<&Resource>) -> WireDiagnostic {
    let message = error
        .message
        .strip_prefix("merged ")
        .and_then(|s| s.split_once(": ").map(|(_, s)| s))
        .unwrap_or(&error.message);
    let (message, hint) = message
        .split_once("; ")
        .map_or((message, None), |(message, hint)| (message, Some(hint)));
    let mut d = from_message(
        error.code,
        message,
        &error.key_path,
        resource,
        &BTreeMap::new(),
    );
    if let Some(hint) = hint {
        d.hint = Some(redact(hint, &[]));
    }
    d = attach(d, &error.key_path, resource, error.origins.last());
    if error.origins.len() > 1 {
        let first = &error.origins[0];
        d.message.push_str(&format!(
            "; first defined at {}:{}:{}",
            redact(&first.source, &[]),
            first.line.unwrap_or(1),
            first.column.unwrap_or(1)
        ));
    }
    if error.origins.last().is_some_and(|o| o.layer == "run") {
        d.message
            .push_str(&format!("; {}", redact(&error.message, &[])));
    }
    d
}
pub fn from_pack(error: &iac_packs::catalog::PackError) -> WireDiagnostic {
    from_message(
        error.code,
        &error.message,
        "spec.use",
        None,
        &BTreeMap::new(),
    )
}
pub fn lock_warning(warning: &iac_packs::lock::LockWarning) -> WireDiagnostic {
    let mut diagnostic = from_catalog(
        warning.code,
        &BTreeMap::from([
            ("name", warning.name.as_str()),
            ("version", warning.version.to_string().as_str()),
        ]),
    )
    .expect("known lock warning");
    let missing = format!(
        "pack {}@{} is not recorded in packs.lock",
        warning.name, warning.version
    );
    if warning.message == missing {
        diagnostic.message = redact(&missing, &[]);
    }
    diagnostic
}
pub fn rule_warning(
    warning: &iac_merge::RuleWarning,
    resource: Option<&Resource>,
) -> WireDiagnostic {
    attach(
        from_message(
            warning.code,
            &warning.message,
            "spec",
            resource,
            &BTreeMap::new(),
        ),
        "spec",
        resource,
        Some(&warning.origin),
    )
}
/// Only a recognized deprecation may be downgraded; an unsupported apiVersion is an error.
pub fn deprecated_version(value: &str, file: &str, position: Position) -> WireDiagnostic {
    let mut d = from_catalog("PLG-3102", &BTreeMap::from([("value", value)]))
        .expect("catalog version")
        .at(file, Some(position));
    d.severity = "warning".into();
    d
}

/// Sort before applying the cap; the limit diagnostic is deliberately last.
pub fn finish(mut diagnostics: Vec<WireDiagnostic>) -> Vec<WireDiagnostic> {
    diagnostics.sort_by(|a, b| {
        match (&a.file, &b.file) {
            (Some(a), Some(b)) => iac_loader::utf16_cmp(a, b),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        }
        .then(a.line.cmp(&b.line))
        .then(a.column.cmp(&b.column))
        .then(a.code.cmp(&b.code))
        .then(a.message.cmp(&b.message))
    });
    if diagnostics.len() > MAX_DIAGNOSTICS {
        let count = diagnostics.len().to_string();
        diagnostics.truncate(MAX_DIAGNOSTICS - 1);
        diagnostics.push(
            from_catalog(
                "PLG-2006",
                &BTreeMap::from([
                    ("limitName", "diagnostics"),
                    ("value", count.as_str()),
                    ("limit", "1000"),
                ]),
            )
            .expect("limit template"),
        );
    }
    diagnostics
}
pub fn has_errors(diagnostics: &[WireDiagnostic]) -> bool {
    diagnostics.iter().any(|d| d.severity == "error")
}
/// Accumulate the current stage completely, then prevent later-stage diagnostics.
#[derive(Default)]
pub struct Stages {
    diagnostics: Vec<WireDiagnostic>,
    stopped: bool,
}
impl Stages {
    pub fn push(&mut self, stage: Vec<WireDiagnostic>) -> bool {
        if self.stopped {
            return false;
        }
        self.stopped = has_errors(&stage);
        self.diagnostics.extend(stage);
        !self.stopped
    }
    pub fn finish(self) -> Vec<WireDiagnostic> {
        finish(self.diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn position(line: usize, column: usize) -> Position {
        Position {
            line,
            column,
            offset: 0,
        }
    }
    fn resource(kind: &str, spec: Value) -> Resource {
        let text = json!({"kind":kind,"metadata":{"name":"worker"},"spec":spec}).to_string();
        let source = iac_syntax::parse(text.as_bytes()).documents.remove(0);
        Resource {
            kind: kind.into(),
            name: "worker".into(),
            spec,
            file: ".plugness/blueprints/worker.yaml".into(),
            position: source.position,
            source,
            layer: iac_model::Layer::Project,
        }
    }
    #[test]
    fn yf_dgn_01_03_catalog_shape_exact_hints_and_single_substitution() {
        let d = from_catalog(
            "PLG-3104",
            &BTreeMap::from([
                ("key", "toools"),
                ("Kind", "Blueprint"),
                ("suggestion", "tools"),
            ]),
        )
        .unwrap();
        assert_eq!(d.message, "unknown key \"toools\" in Blueprint.spec");
        assert_eq!(d.hint.as_deref(), Some("did you mean \"tools\"?"));
        let wire = d.to_json();
        assert_eq!(wire.as_object().unwrap().len(), 12);
        for key in [
            "code", "severity", "message", "hint", "file", "line", "column", "frontend", "more",
            "resource", "keyPath", "origin",
        ] {
            assert!(wire.get(key).is_some(), "{key}");
        }
        assert_eq!(wire["frontend"], "yaml");
        assert_eq!(wire["more"], "plugness explain PLG-3104");
        assert_eq!(
            from_catalog("PLG-2005", &BTreeMap::from([("detail", "{{inert}}")]))
                .unwrap()
                .message,
            "syntax error: {{inert}}"
        );
        assert!(from_catalog("PLG-3104", &BTreeMap::new()).is_err());
        let long = "한".repeat(81);
        let shortened = display_value(&long, false);
        assert_eq!(shortened.chars().count(), 80);
        assert!(shortened.ends_with("..."));
    }
    #[test]
    fn yf_dgn_03_brief_instance_chain_has_exact_target_kinds() {
        let values =
            json!({"task_id":"t-1","goal":"g","done_criteria":["ok"],"base_commit":"HEAD"});
        let mut template = resource("Brief", json!({"template":"{{goal}}"}));
        template.name = "template".into();
        let mut base = resource("Brief", json!({"from":"template","values":values}));
        base.name = "base".into();
        let child = resource("Brief", json!({"from":"base","values":values}));
        let resources = vec![template, base, child.clone()];
        let errors = iac_model::references::validate(&resources);
        let error = errors.iter().find(|e| e.code == "PLG-4003").unwrap();
        let d = from_model(error, Some(&child));
        assert_eq!(
            d.message,
            "\"base\" referenced at spec.from is a Brief instance, expected Brief template"
        );
        assert!(!d.to_json().to_string().contains("<unavailable>"));
    }
    #[test]
    fn yf_pck_14_missing_lock_entry_keeps_normative_alternate_message() {
        let missing = "pack starter@1 is not recorded in packs.lock";
        let mut warning = iac_packs::lock::LockWarning {
            code: "PLG-1201",
            name: "starter".into(),
            version: 1,
            message: missing.into(),
            hint: String::new(),
        };
        assert_eq!(lock_warning(&warning).message, missing);
        warning.message = "untrusted arbitrary prose".into();
        assert_eq!(
            lock_warning(&warning).message,
            "content of pack starter@1 differs from packs.lock"
        );
    }
    #[test]
    fn yf_dgn_02_10_positions_set_paths_and_origin_layers() {
        let r = resource(
            "Blueprint",
            json!({"tools":["Read","Write"],"instructions":"x"}),
        );
        let e = iac_model::Diagnostic::new(
            "PLG-3107",
            &r.file,
            "spec.tools[0]",
            "value violates tool constraint",
            position(4, 9),
        );
        let d = from_model(&e, Some(&r));
        let wire = d.to_json();
        assert_eq!(wire["keyPath"], "spec.tools[Read]");
        assert_eq!(
            wire["resource"],
            json!({"kind":"Blueprint","name":"worker"})
        );
        assert_eq!(wire["line"], 4);
        assert_eq!(wire["column"], 9);
        assert_eq!(wire["origin"]["layer"], "blueprint");
        let e = MergeError {
            code: "PLG-5002",
            key_path: "spec.tools".into(),
            message: "$append or $prepend at spec.tools needs a list".into(),
            origins: vec![Origin {
                layer: "run".into(),
                source: "run:--set".into(),
                key_path: Some("args.set[2]".into()),
                line: None,
                column: None,
            }],
        };
        let d = from_merge(&e, Some(&r));
        let wire = d.to_json();
        assert!(wire["file"].is_null() && wire["line"].is_null() && wire["column"].is_null());
        assert_eq!(wire["origin"]["source"], "run:--set");
        let mut pack = r.clone();
        pack.layer = iac_model::Layer::Pack("readonly@1".into());
        let wire = from_model(
            &iac_model::Diagnostic::new(
                "PLG-3107",
                "pack.yaml",
                "spec.tools[0]",
                "value violates tool constraint",
                position(2, 3),
            ),
            Some(&pack),
        )
        .at_pack_use("plugness.yaml", position(8, 7))
        .to_json();
        assert_eq!(wire["file"], "plugness.yaml");
        assert_eq!(wire["line"], 8);
        assert_eq!(wire["origin"]["source"], "plugness:pack/readonly@1");
    }
    #[test]
    fn yf_dgn_04_redaction_precedes_truncation_and_covers_secretref() {
        let secret = format!("ghp_{}", "x".repeat(100));
        let d = from_catalog("PLG-2005", &BTreeMap::from([("detail", secret.as_str())])).unwrap();
        assert_eq!(d.message, "syntax error: <redacted>");
        let literal = "vault:non-token-secret-value";
        let r = resource(
            "Blueprint",
            json!({"secrets":{"connector":{"password":literal}},"instructions":"x","tools":["Read"]}),
        );
        let d = from_model(
            &iac_model::Diagnostic::new(
                "PLG-3107",
                &r.file,
                "spec.secrets.connector.password",
                format!("value {literal} violates SecretRef"),
                position(4, 8),
            ),
            Some(&r),
        );
        let wire = d.to_json().to_string();
        assert!(!wire.contains(literal), "{wire}");
        assert!(wire.contains("<redacted>"));
        for i in 0..100 {
            let token = format!("sk-{}{:02}", "a".repeat(25), i);
            let mut d =
                from_catalog("PLG-2005", &BTreeMap::from([("detail", token.as_str())])).unwrap();
            d.file = Some(format!("{token}.yaml"));
            let wire = d.to_json();
            assert!(wire["file"].is_null());
            assert!(!wire.to_string().contains(&token));
        }
    }
    #[test]
    fn yf_dgn_05_06_sort_utf16_null_last_and_cap_after_sort() {
        let mut values = Vec::new();
        for i in (0..2000).rev() {
            values.push(
                from_catalog("PLG-2005", &BTreeMap::from([("detail", "x")]))
                    .unwrap()
                    .at("same.yaml", Some(position(i + 1, 1))),
            );
        }
        let capped = finish(values);
        assert_eq!(capped.len(), 1000);
        assert_eq!(capped[0].line, Some(1));
        assert_eq!(capped[998].line, Some(999));
        assert_eq!(
            capped[999].message,
            "diagnostics 2000 exceeds the limit 1000"
        );
        let input = vec![
            from_catalog("PLG-2004", &BTreeMap::new()).unwrap(),
            from_catalog("PLG-2004", &BTreeMap::new())
                .unwrap()
                .at("\u{e000}.yaml", Some(position(1, 1))),
            from_catalog("PLG-2004", &BTreeMap::new())
                .unwrap()
                .at("\u{10000}.yaml", Some(position(1, 1))),
        ];
        let first = finish(input.clone());
        let mut reversed = input;
        reversed.reverse();
        assert_eq!(first, finish(reversed));
        assert_eq!(first[0].file.as_deref(), Some("\u{10000}.yaml"));
        assert!(first.last().unwrap().file.is_none());
    }
    #[test]
    fn yf_dgn_07_09_failing_stage_aggregates_and_warnings_continue() {
        let mut stages = Stages::default();
        assert!(stages.push(vec![deprecated_version(
            "old",
            "plugness.yaml",
            position(1, 1)
        )]));
        let err = from_catalog("PLG-2005", &BTreeMap::from([("detail", "bad")])).unwrap();
        assert!(!stages.push(vec![err.clone(), err]));
        assert!(!stages.push(vec![from_catalog("PLG-2004", &BTreeMap::new()).unwrap()]));
        let all = stages.finish();
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|d| d.code != "PLG-2004"));
        assert_eq!(all.iter().filter(|d| d.severity == "warning").count(), 1);
        assert_eq!(
            from_catalog("PLG-3102", &BTreeMap::from([("value", "unsupported")]))
                .unwrap()
                .severity,
            "error"
        );
        assert_eq!(
            lock_warning(&iac_packs::lock::LockWarning {
                code: "PLG-1201",
                name: "base".into(),
                version: 2,
                message: String::new(),
                hint: String::new()
            })
            .severity,
            "warning"
        );
    }
    #[test]
    fn yf_dgn_02_08_related_sources_and_loader_aggregation() {
        let first = Origin {
            layer: "pack".into(),
            source: "plugness:pack/readonly@1".into(),
            key_path: Some("spec.tools".into()),
            line: Some(2),
            column: Some(4),
        };
        let second = Origin {
            layer: "blueprint".into(),
            source: ".plugness/blueprints/worker.yaml".into(),
            key_path: Some("spec.tools".into()),
            line: Some(7),
            column: Some(5),
        };
        let e = MergeError {
            code: "PLG-5001",
            key_path: "spec.tools".into(),
            message: "cannot merge string from pack with list from blueprint at spec.tools".into(),
            origins: vec![first, second],
        };
        let d = from_merge(&e, None);
        assert!(
            d.message
                .contains("first defined at plugness:pack/readonly@1:2:4")
        );
        assert_eq!(d.line, Some(7));
        assert!(!d.message.contains("<unavailable>"));
        let mut e = iac_loader::LoadError::new("PLG-2005", "a.yaml", "syntax error: one");
        e.position = Some(Box::new(position(3, 6)));
        e.related.push(iac_loader::LoadError::new(
            "PLG-2005",
            "b.yaml",
            "syntax error: two",
        ));
        let all = from_loader(&e);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].line, Some(3));
        assert_eq!(all[0].column, Some(6));
        assert!(
            all.iter()
                .all(|d| d.resource.is_none() && d.key_path.is_none() && d.origin.is_none())
        );
    }
}

#[cfg(test)]
mod duplicate_position_tests {
    use super::*;
    #[test]
    fn yf_dgn_02_08_duplicate_key_preserves_both_unicode_positions() {
        let parsed = iac_syntax::parse("m: {한: 1, 한: 2}\n".as_bytes());
        assert_eq!(parsed.diagnostics.len(), 1);
        let d = from_syntax("nested.yaml", &parsed.diagnostics[0]);
        assert_eq!(d.line, Some(1));
        assert_eq!(d.column, Some(11));
        assert_eq!(
            d.message,
            "duplicate key \"한\" (first defined at line 1); first defined at nested.yaml:1:5"
        );
        let mut load = iac_loader::LoadError::new(
            "PLG-2001",
            "nested.yaml",
            parsed.diagnostics[0].message.clone(),
        );
        load.position = Some(Box::new(parsed.diagnostics[0].position));
        assert_eq!(from_loader(&load)[0], d);
    }
}

#[cfg(test)]
mod adapter_regressions {
    use super::*;
    #[test]
    fn yf_dgn_04_10_long_secretref_and_invalid_run_paths_are_safe() {
        let secret = "sensitive-opaque-content-".repeat(10);
        let spec = json!({"instructions":"x","tools":["Read"],"secrets":{"service":[secret]}});
        let node = iac_syntax::parse(
            json!({"kind":"Blueprint","metadata":{"name":"worker"},"spec":spec})
                .to_string()
                .as_bytes(),
        )
        .documents
        .remove(0);
        let r = Resource {
            kind: "Blueprint".into(),
            name: "worker".into(),
            spec,
            file: "a.yaml".into(),
            position: node.position,
            source: node,
            layer: iac_model::Layer::Project,
        };
        let e = iac_model::Diagnostic::new(
            "PLG-3107",
            "a.yaml",
            "spec.secrets.service[0]",
            "value violates SecretRef",
            Position {
                line: 1,
                column: 1,
                offset: 0,
            },
        );
        let d = from_model(&e, Some(&r));
        assert!(!d.to_json().to_string().contains("sensitive-opaque-content"));
        assert!(d.message.contains("<redacted>"));
        let e = MergeError {
            code: "PLG-3107",
            key_path: "spec.[".into(),
            message: "invalid --set argument 2".into(),
            origins: vec![Origin {
                layer: "run".into(),
                source: "run:--set".into(),
                key_path: Some("spec.[".into()),
                line: None,
                column: None,
            }],
        };
        let d = from_merge(&e, Some(&r));
        let json = d.to_json();
        assert!(json["keyPath"].is_null());
        assert!(json["origin"].get("keyPath").is_none());
        assert!(json["file"].is_null());
        assert!(d.message.contains("argument 2"));
    }
    #[test]
    fn yf_dgn_03_10_merged_model_hint_and_values_survive_adapter() {
        let e = MergeError {
            code: "PLG-3104",
            key_path: "spec.values.gol".into(),
            message: "merged Brief/job: unknown key \"gol\" in Brief.spec; did you mean \"goal\"?"
                .into(),
            origins: vec![],
        };
        let d = from_merge(&e, None);
        assert_eq!(d.message, "unknown key \"gol\" in Brief.spec");
        assert_eq!(d.hint.as_deref(), Some("did you mean \"goal\"?"));
        assert!(!d.to_json().to_string().contains("<unavailable>"));
    }
}
