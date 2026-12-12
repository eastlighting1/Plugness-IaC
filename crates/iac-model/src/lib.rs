//! Positioned envelope and surface schema validation. No filesystem or defaults.
use iac_syntax::{Node, Position, ScalarKind, Value};
use std::collections::BTreeMap;
pub mod assets;
pub mod brief;
pub mod brief_template;
pub mod contribution;
pub mod hints;
pub mod references;
pub mod surface;
pub mod validation;
pub const API_VERSION: &str = "plugness/v1alpha1";
pub const KINDS: &[&str] = &[
    "Project",
    "Blueprint",
    "Policy",
    "Shield",
    "Brief",
    "Check",
    "Connector",
    "Egress",
    "Routes",
    "Budget",
    "Operations",
    "Knowledge",
    "Cache",
    "Watch",
    "Extension",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layer {
    Project,
    Pack(String),
}
#[derive(Clone, Debug)]
pub struct SourceDocument {
    pub file: String,
    pub node: Node,
    pub layer: Layer,
}
#[derive(Clone, Debug)]
pub struct Resource {
    pub kind: String,
    pub name: String,
    pub spec: serde_json::Value,
    pub file: String,
    pub position: Position,
    pub source: Node,
    pub layer: Layer,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub file: String,
    pub key_path: String,
    pub message: String,
    pub hint: Option<String>,
    pub position: Position,
}
impl Diagnostic {
    pub fn new(
        code: &'static str,
        file: impl Into<String>,
        key_path: impl Into<String>,
        message: impl Into<String>,
        position: Position,
    ) -> Self {
        Self {
            code,
            file: file.into(),
            key_path: key_path.into(),
            message: message.into(),
            hint: None,
            position,
        }
    }
}
#[derive(Debug)]
pub struct ValidationReport {
    pub resources: Vec<Resource>,
    pub diagnostics: Vec<Diagnostic>,
}
impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.diagnostics.is_empty()
    }
}
pub fn field<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    let Value::Mapping(entries) = &node.value else {
        return None;
    };
    entries
        .iter()
        .find_map(|(k, v)| (scalar_text(k) == Some(key)).then_some(v))
}
pub fn scalar_text(node: &Node) -> Option<&str> {
    if let Value::Scalar(s) = &node.value {
        Some(&s.text)
    } else {
        None
    }
}
fn string(node: &Node) -> Option<&str> {
    match &node.value {
        Value::Scalar(s) if s.kind == ScalarKind::String => Some(&s.text),
        _ => None,
    }
}
pub fn position_at(source: &Node, path: &str, key: bool) -> Position {
    use plugness_ir::key_path::{Segment, parse};
    let Ok(parts) = parse(path) else {
        return source.position;
    };
    let mut current = source;
    let mut last_key = source.position;
    for part in parts {
        match part {
            Segment::Key(name) => {
                let Value::Mapping(entries) = &current.value else {
                    return current.position;
                };
                let Some((k, v)) = entries
                    .iter()
                    .find(|(k, _)| scalar_text(k) == Some(name.as_str()))
                else {
                    return current.position;
                };
                last_key = k.position;
                current = v;
            }
            Segment::Selector(selector) => {
                if let Value::Mapping(entries) = &current.value {
                    if let Some((k, v)) = entries
                        .iter()
                        .find(|(k, _)| scalar_text(k) == Some(selector.as_str()))
                    {
                        last_key = k.position;
                        current = v;
                        continue;
                    }
                }
                let Value::Sequence(items) = &current.value else {
                    return current.position;
                };
                let item = selector
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| items.get(i))
                    .or_else(|| {
                        items.iter().find(|n| {
                            scalar_text(n) == Some(selector.as_str())
                                || ["id", "name", "to", "from"].iter().any(|k| {
                                    field(n, k).and_then(scalar_text) == Some(selector.as_str())
                                })
                        })
                    });
                let Some(item) = item else {
                    return current.position;
                };
                current = item;
                last_key = item.position;
            }
        }
    }
    if key { last_key } else { current.position }
}
fn diagnostic(
    source: &SourceDocument,
    code: &'static str,
    path: &str,
    message: impl Into<String>,
    key: bool,
) -> Diagnostic {
    Diagnostic::new(
        code,
        &source.file,
        path,
        message,
        position_at(&source.node, path, key),
    )
}
fn unknown_members(
    source: &SourceDocument,
    node: &Node,
    path: &str,
    allowed: &[&str],
    errors: &mut Vec<Diagnostic>,
) {
    if let Value::Mapping(entries) = &node.value {
        for (k, _) in entries {
            if let Some(name) = scalar_text(k) {
                if !allowed.contains(&name) {
                    let mut error = Diagnostic::new(
                        "PLG-3104",
                        &source.file,
                        if path.is_empty() {
                            name.into()
                        } else {
                            format!("{path}.{name}")
                        },
                        format!("unknown key \"{name}\" in envelope"),
                        k.position,
                    );
                    error.hint = Some(hints::unknown_key(
                        name,
                        &allowed.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
                    ));
                    errors.push(error);
                }
            }
        }
    }
}
fn envelope(source: &SourceDocument, errors: &mut Vec<Diagnostic>) -> Option<(String, String)> {
    let node = &source.node;
    if !matches!(node.value, Value::Mapping(_)) {
        errors.push(diagnostic(
            source,
            "PLG-3101",
            "",
            "envelope must be a mapping",
            false,
        ));
        return None;
    }
    unknown_members(
        source,
        node,
        "",
        &["apiVersion", "kind", "metadata", "spec"],
        errors,
    );
    let mut valid = true;
    for member in ["apiVersion", "kind", "metadata", "spec"] {
        let found = field(node, member);
        let matches = match (member, found) {
            ("metadata", Some(n)) => matches!(n.value, Value::Mapping(_)),
            ("spec", Some(_)) => true,
            (_, Some(n)) => string(n).is_some(),
            _ => false,
        };
        if !matches {
            valid = false;
            errors.push(Diagnostic::new(
                "PLG-3101",
                &source.file,
                member,
                format!("envelope member \"{member}\" is missing or invalid"),
                node.position,
            ));
        }
    }
    if let Some(version) = field(node, "apiVersion").and_then(string) {
        if version != API_VERSION {
            valid = false;
            let mut e = diagnostic(
                source,
                "PLG-3102",
                "apiVersion",
                format!("apiVersion \"{version}\" is not supported"),
                false,
            );
            e.hint = Some("run plugness migrate".into());
            errors.push(e)
        }
    }
    let kind = field(node, "kind").and_then(string).unwrap_or("");
    if field(node, "kind").and_then(string).is_some() && !KINDS.contains(&kind) {
        valid = false;
        let mut e = diagnostic(
            source,
            "PLG-3103",
            "kind",
            format!("unknown kind \"{kind}\""),
            false,
        );
        e.hint = Some(hints::kind_hint(
            kind,
            &KINDS.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
        ));
        errors.push(e)
    }
    let mut name = "";
    if let Some(metadata) = field(node, "metadata").filter(|m| matches!(m.value, Value::Mapping(_)))
    {
        unknown_members(
            source,
            metadata,
            "metadata",
            &["name", "description"],
            errors,
        );
        name = field(metadata, "name").and_then(string).unwrap_or("");
        if name.parse::<plugness_types::Name>().is_err()
            || (name == "pack-defaults" && source.layer == Layer::Project)
        {
            valid = false;
            errors.push(diagnostic(source,"PLG-3108","metadata.name",format!("name \"{name}\" is invalid; use lower-case letters, digits, and hyphens, at most 64{}",if name=="pack-defaults"{"; reserved for packs"}else{""}),false));
        }
        if let Some(description) = field(metadata, "description") {
            match string(description) {
                Some(s) if (1..=512).contains(&s.chars().count()) => (),
                Some(_) => errors.push(diagnostic(
                    source,
                    "PLG-3107",
                    "metadata.description",
                    "metadata.description length must be 1 to 512 characters",
                    false,
                )),
                None => errors.push(diagnostic(
                    source,
                    "PLG-3106",
                    "metadata.description",
                    "metadata.description must be of type string",
                    false,
                )),
            }
        }
    }
    if let Some(spec) = field(node, "spec") {
        if !matches!(spec.value, Value::Mapping(_)) {
            valid = false;
            errors.push(diagnostic(
                source,
                "PLG-3106",
                "spec",
                "spec must be of type object",
                false,
            ))
        }
    }
    valid.then(|| (kind.into(), name.into()))
}
/// Validate one envelope without requiring a complete project or references.
pub fn validate_envelope(source: &SourceDocument) -> Result<(String, String), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let identity = envelope(source, &mut diagnostics);
    if diagnostics.is_empty() {
        Ok(identity.expect("valid envelope has identity"))
    } else {
        Err(diagnostics)
    }
}
pub fn validate_documents(documents: &[SourceDocument]) -> ValidationReport {
    let mut diagnostics = Vec::new();
    let mut resources = Vec::new();
    let mut seen = BTreeMap::new();
    let mut project_count = 0;
    for document in documents {
        let Some((kind, name)) = envelope(document, &mut diagnostics) else {
            continue;
        };
        let fragment = name == "pack-defaults"
            && matches!(document.layer, Layer::Pack(_))
            && matches!(kind.as_str(), "Project" | "Blueprint");
        if kind == "Project" && !fragment {
            if document.layer == Layer::Project {
                project_count += 1;
            }
            if document.layer != Layer::Project
                || document.file != "plugness.yaml"
                || project_count > 1
            {
                diagnostics.push(diagnostic(
                    document,
                    "PLG-3114",
                    "kind",
                    "kind is not allowed here: Project is only allowed once in plugness.yaml",
                    false,
                ));
            }
        }
        if document.layer == Layer::Project {
            if let Some(first) = seen.insert((kind.clone(), name.clone()), document.file.clone()) {
                diagnostics.push(diagnostic(
                    document,
                    if first == document.file {
                        "PLG-3109"
                    } else {
                        "PLG-4002"
                    },
                    "metadata.name",
                    if first == document.file {
                        format!("{kind} \"{name}\" is defined twice")
                    } else {
                        format!(
                            "{kind} \"{name}\" is defined in {first} and {}",
                            document.file
                        )
                    },
                    false,
                ));
            }
        }
        let spec = field(&document.node, "spec").expect("validated envelope");
        match validation::validate_named_spec(&kind, &name, spec, &document.file, fragment) {
            Ok(spec) => resources.push(Resource {
                kind,
                name,
                spec,
                file: document.file.clone(),
                position: document.node.position,
                source: document.node.clone(),
                layer: document.layer.clone(),
            }),
            Err(errors) => diagnostics.extend(errors),
        }
    }
    if project_count == 0 {
        diagnostics.push(Diagnostic::new(
            "PLG-3114",
            "plugness.yaml",
            "kind",
            "kind is not allowed here: exactly one Project is required in plugness.yaml",
            Position {
                line: 1,
                column: 1,
                offset: 0,
            },
        ));
    }
    // Do not fabricate missing-target errors from resources rejected by schema.
    if diagnostics.is_empty() {
        diagnostics.extend(references::validate(&resources));
    }
    if !diagnostics.is_empty() {
        resources.clear()
    }
    ValidationReport {
        resources,
        diagnostics,
    }
}
pub fn validate_project(project: &iac_loader::LoadedProject) -> ValidationReport {
    validate_documents(
        &project
            .documents
            .iter()
            .map(|d| SourceDocument {
                file: d.path.clone(),
                node: d.node.clone(),
                layer: Layer::Project,
            })
            .collect::<Vec<_>>(),
    )
}
