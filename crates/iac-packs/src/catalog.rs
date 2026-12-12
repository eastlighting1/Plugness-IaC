//! Immutable bundled pack catalog and normalized content hashing.
use crate::resolver::{PackDescriptor, PackId, Scope, parse_reference};
use iac_model::{Layer, SourceDocument, field, scalar_text};
use iac_syntax::{Node, ScalarKind, Value};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackError {
    pub code: &'static str,
    pub message: String,
}
impl PackError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub content: String,
}
#[derive(Clone, Debug)]
pub struct Pack {
    pub descriptor: PackDescriptor,
    pub description: String,
    pub files: Vec<File>,
    pub documents: Vec<SourceDocument>,
}
#[derive(Clone, Debug)]
pub struct Catalog {
    pub packs: Vec<Pack>,
}
pub fn normalize(bytes: &[u8]) -> Result<String, PackError> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    std::str::from_utf8(bytes)
        .map(|s| s.replace("\r\n", "\n"))
        .map_err(|_| PackError::new("PLG-2007", "invalid UTF-8"))
}
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn content_hash(
    name: &str,
    version: u64,
    scope: &Scope,
    uses: &[String],
    files: &[File],
) -> Result<String, PackError> {
    let mut files: Vec<_> = files
        .iter()
        .filter(|f| f.path != "pack.meta.yaml")
        .collect();
    files.sort_by(|a, b| iac_loader::utf16_cmp(&a.path, &b.path));
    let entries: Vec<_> = files
        .iter()
        .map(|f| json!({"path":f.path,"sha256":sha256(f.content.as_bytes())}))
        .collect();
    let value = json!({"name":name,"version":version,"scope":if *scope==Scope::Project{"project"}else{"any"},"uses":uses,"files":entries});
    let bytes = plugness_ir::canonical::to_vec(&value)
        .map_err(|e| PackError::new("PLG-3107", e.to_string()))?;
    Ok(sha256(&bytes))
}
pub(crate) fn parse_one(content: &str) -> Result<Node, PackError> {
    let p = iac_syntax::parse(content.as_bytes());
    if let Some(d) = p.diagnostics.first() {
        return Err(PackError::new(d.code, &d.message));
    }
    if p.documents.len() != 1 {
        return Err(PackError::new("PLG-3107", "expected exactly one document"));
    }
    Ok(p.documents.into_iter().next().unwrap())
}
fn text<'a>(node: &'a Node, key: &str) -> Result<&'a str, PackError> {
    let n = field(node, key).ok_or_else(|| PackError::new("PLG-3105", format!("missing {key}")))?;
    match &n.value {
        Value::Scalar(s) if s.kind == ScalarKind::String => Ok(&s.text),
        _ => Err(PackError::new(
            "PLG-3106",
            format!("{key}: expected string"),
        )),
    }
}
fn meta(files: &[File]) -> Result<(PackDescriptor, String), PackError> {
    let f = files
        .iter()
        .find(|f| f.path == "pack.meta.yaml")
        .ok_or_else(|| PackError::new("PLG-3105", "missing pack.meta.yaml"))?;
    let node = parse_one(&f.content)?;
    let Value::Mapping(entries) = &node.value else {
        return Err(PackError::new("PLG-3106", "PackMeta must be mapping"));
    };
    let keys = [
        "apiVersion",
        "kind",
        "name",
        "version",
        "description",
        "scope",
        "uses",
        "contentSha256",
    ];
    for (k, _) in entries {
        if !keys.contains(&scalar_text(k).unwrap_or("")) {
            return Err(PackError::new("PLG-3104", "unknown PackMeta key"));
        }
    }
    for k in keys {
        if field(&node, k).is_none() {
            return Err(PackError::new("PLG-3105", format!("missing {k}")));
        }
    }
    if text(&node, "apiVersion")? != "plugness/v1alpha1" || text(&node, "kind")? != "PackMeta" {
        return Err(PackError::new("PLG-3107", "invalid PackMeta envelope"));
    }
    let name = text(&node, "name")?.to_owned();
    let version = match &field(&node, "version").unwrap().value {
        Value::Scalar(s) => match s.kind {
            ScalarKind::Integer(v) if v > 0 => v as u64,
            _ => {
                return Err(PackError::new(
                    "PLG-3106",
                    "version must be positive integer",
                ));
            }
        },
        _ => return Err(PackError::new("PLG-3106", "version must be integer")),
    };
    parse_reference(&format!("plugness:pack/{name}@{version}"))
        .map_err(|e| PackError::new(e.code, e.message))?;
    let description = text(&node, "description")?.to_owned();
    if !(1..=256).contains(&description.chars().count()) {
        return Err(PackError::new("PLG-3107", "description length"));
    }
    let scope = match text(&node, "scope")? {
        "project" => Scope::Project,
        "any" => Scope::Any,
        _ => return Err(PackError::new("PLG-3107", "invalid scope")),
    };
    let Value::Sequence(items) = &field(&node, "uses").unwrap().value else {
        return Err(PackError::new("PLG-3106", "uses must be sequence"));
    };
    let mut uses = Vec::new();
    let mut seen = BTreeSet::new();
    for item in items {
        let Value::Scalar(s) = &item.value else {
            return Err(PackError::new("PLG-3106", "uses item must be string"));
        };
        if s.kind != ScalarKind::String {
            return Err(PackError::new("PLG-3106", "uses item must be string"));
        }
        parse_reference(&s.text).map_err(|e| PackError::new(e.code, e.message))?;
        if !seen.insert(s.text.clone()) {
            return Err(PackError::new("PLG-3107", "duplicate uses"));
        }
        uses.push(s.text.clone());
    }
    let hash = text(&node, "contentSha256")?.to_owned();
    if hash.len() != 64
        || !hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(PackError::new("PLG-3107", "invalid contentSha256"));
    }
    Ok((
        PackDescriptor {
            id: PackId { name, version },
            scope,
            uses,
            content_sha256: hash,
        },
        description,
    ))
}
impl Catalog {
    /// Paths are pack-relative names prefixed by name/version; probe files are excluded by build inventory.
    pub fn from_files(raw: &[(String, Vec<u8>)]) -> Result<Self, PackError> {
        let mut groups: BTreeMap<(String, u64), Vec<File>> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (path, bytes) in raw {
            if !seen.insert(path) {
                return Err(PackError::new("PLG-3107", "duplicate file path"));
            }
            let parts: Vec<_> = path.split('/').collect();
            if parts.len() != 3
                || !parts[2].ends_with(".yaml")
                || parts
                    .iter()
                    .any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains('\\'))
            {
                return Err(PackError::new(
                    "PLG-3107",
                    format!("invalid pack file {path}"),
                ));
            }
            let version = parts[1]
                .parse::<u64>()
                .map_err(|_| PackError::new("PLG-3107", "invalid version directory"))?;
            if version.to_string() != parts[1] {
                return Err(PackError::new("PLG-3107", "noncanonical version directory"));
            }
            groups
                .entry((parts[0].into(), version))
                .or_default()
                .push(File {
                    path: parts[2].into(),
                    content: normalize(bytes)?,
                });
        }
        let mut packs = Vec::new();
        for ((name, version), mut files) in groups {
            files.sort_by(|a, b| iac_loader::utf16_cmp(&a.path, &b.path));
            let (descriptor, description) = meta(&files)?;
            if descriptor.id.name != name || descriptor.id.version != version {
                return Err(PackError::new(
                    "PLG-3107",
                    "directory and metadata identity differ",
                ));
            }
            if content_hash(&name, version, &descriptor.scope, &descriptor.uses, &files)?
                != descriptor.content_sha256
            {
                return Err(PackError::new("PLG-1201", "sealed content hash differs"));
            }
            let mut documents = Vec::new();
            let mut identities = BTreeSet::new();
            for file in files.iter().filter(|f| f.path != "pack.meta.yaml") {
                let parsed = iac_syntax::parse(file.content.as_bytes());
                if let Some(d) = parsed.diagnostics.first() {
                    return Err(PackError::new(d.code, &d.message));
                }
                for node in parsed.documents {
                    let kind = text(&node, "kind")?;
                    let metadata = field(&node, "metadata")
                        .ok_or_else(|| PackError::new("PLG-3105", "missing metadata"))?;
                    let resource_name = text(metadata, "name")?;
                    if !iac_model::KINDS.contains(&kind)
                        || text(&node, "apiVersion")? != "plugness/v1alpha1"
                    {
                        return Err(PackError::new("PLG-3107", "invalid resource envelope"));
                    }
                    if resource_name == "pack-defaults" && !matches!(kind, "Project" | "Blueprint")
                    {
                        return Err(PackError::new("PLG-3108", "invalid fragment kind"));
                    }
                    if kind == "Project" && resource_name != "pack-defaults" {
                        return Err(PackError::new("PLG-3114", "pack Project must be fragment"));
                    }
                    parse_reference(&format!("plugness:pack/{resource_name}@1"))
                        .map_err(|_| PackError::new("PLG-3108", "invalid resource name"))?;
                    if !identities.insert((kind.to_string(), resource_name.to_string())) {
                        return Err(PackError::new(
                            "PLG-3109",
                            "duplicate pack resource/fragment",
                        ));
                    }
                    for (container, allowed) in [
                        (&node, &["apiVersion", "kind", "metadata", "spec"][..]),
                        (metadata, &["name", "description"][..]),
                    ] {
                        let Value::Mapping(entries) = &container.value else {
                            return Err(PackError::new("PLG-3106", "expected mapping"));
                        };
                        for (k, _) in entries {
                            if !allowed.contains(&scalar_text(k).unwrap_or("")) {
                                return Err(PackError::new("PLG-3104", "unknown envelope key"));
                            }
                        }
                    }
                    if let Some(description) = field(metadata, "description") {
                        match &description.value {
                            Value::Scalar(s)
                                if s.kind == ScalarKind::String
                                    && (1..=512).contains(&s.text.chars().count()) => {}
                            _ => {
                                return Err(PackError::new(
                                    "PLG-3107",
                                    "metadata.description must be string of 1..512 characters",
                                ));
                            }
                        }
                    }
                    let spec = field(&node, "spec")
                        .ok_or_else(|| PackError::new("PLG-3105", "missing spec"))?;
                    if ["use", "include", "rules"].iter().any(|k| {
                        field(spec, k).is_some()
                            && (*k != "rules" || matches!(kind, "Project" | "Blueprint"))
                    }) {
                        return Err(PackError::new(
                            "PLG-3107",
                            "pack contains surface shorthand",
                        ));
                    }
                    iac_model::validation::validate_named_spec(
                        kind,
                        resource_name,
                        spec,
                        &file.path,
                        resource_name == "pack-defaults",
                    )
                    .map_err(|ds| PackError::new(ds[0].code, ds[0].message.clone()))?;
                    documents.push(SourceDocument {
                        file: format!("plugness:pack/{name}@{version}/{}", file.path),
                        node,
                        layer: Layer::Pack(format!("plugness:pack/{name}@{version}")),
                    });
                }
            }
            if documents.is_empty() {
                return Err(PackError::new("PLG-3105", "pack has no resource documents"));
            }
            packs.push(Pack {
                descriptor,
                description,
                files,
                documents,
            });
        }
        Ok(Self { packs })
    }
    pub fn descriptors(&self) -> Vec<PackDescriptor> {
        self.packs.iter().map(|p| p.descriptor.clone()).collect()
    }
    pub fn get(&self, name: &str, version: Option<u64>) -> Result<&Pack, PackError> {
        self.packs
            .iter()
            .filter(|p| {
                p.descriptor.id.name == name && version.is_none_or(|v| p.descriptor.id.version == v)
            })
            .max_by_key(|p| p.descriptor.id.version)
            .ok_or_else(|| PackError::new("unknown_pack", "unknown_pack"))
    }
}
