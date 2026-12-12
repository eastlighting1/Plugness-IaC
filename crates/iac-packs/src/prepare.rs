//! Pre-merge pack preparation. Does not invent merged IR or apply defaults.
use crate::{
    catalog::{Catalog, PackError},
    lock, resolver,
};
use iac_model::{Layer, SourceDocument, field, scalar_text};
use iac_syntax::{ScalarKind, Value};
use std::collections::BTreeMap;
#[derive(Debug)]
pub struct Prepared {
    pub resolution: resolver::Resolution,
    pub project_documents: Vec<SourceDocument>,
    pub resource_documents: Vec<SourceDocument>,
    pub project_fragments: Vec<SourceDocument>,
    pub blueprint_fragments: BTreeMap<String, Vec<SourceDocument>>,
    pub inputs: Vec<iac_loader::Input>,
    pub warnings: Vec<lock::LockWarning>,
}
fn uses(node: &iac_syntax::Node) -> Result<Vec<String>, PackError> {
    let Some(spec) = field(node, "spec") else {
        return Ok(Vec::new());
    };
    let Some(list) = field(spec, "use") else {
        return Ok(Vec::new());
    };
    let Value::Sequence(items) = &list.value else {
        return Err(PackError::new("PLG-3106", "spec.use must be array"));
    };
    if !(1..=64).contains(&items.len()) {
        return Err(PackError::new(
            "PLG-3107",
            "spec.use requires 1..64 references",
        ));
    }
    items
        .iter()
        .map(|item| match &item.value {
            Value::Scalar(s) if s.kind == ScalarKind::String => Ok(s.text.clone()),
            _ => Err(PackError::new("PLG-3106", "spec.use item must be string")),
        })
        .collect()
}
fn kind(node: &iac_syntax::Node) -> &str {
    field(node, "kind").and_then(scalar_text).unwrap_or("")
}
fn name(node: &iac_syntax::Node) -> &str {
    field(node, "metadata")
        .and_then(|m| field(m, "name"))
        .and_then(scalar_text)
        .unwrap_or("")
}
/// Full envelope/schema validation follows merge; pack-supplied required fields may be absent here.
pub fn prepare(
    catalog: &Catalog,
    loaded: &iac_loader::LoadedProject,
) -> Result<Prepared, Vec<PackError>> {
    prepare_inner(catalog, loaded).map_err(|e| vec![e])
}
fn prepare_inner(
    catalog: &Catalog,
    loaded: &iac_loader::LoadedProject,
) -> Result<Prepared, PackError> {
    let mut project = Vec::new();
    let mut blueprints = BTreeMap::new();
    let mut project_seen = false;
    let mut blueprint_paths = BTreeMap::new();
    for d in &loaded.documents {
        match kind(&d.node) {
            "Project" => {
                if project_seen || d.path != "plugness.yaml" {
                    return Err(PackError::new(
                        "PLG-3114",
                        "Project must occur once in plugness.yaml",
                    ));
                }
                project_seen = true;
                project = uses(&d.node)?;
            }
            "Blueprint" => {
                let n = name(&d.node);
                if let Some(previous) = blueprint_paths.insert(n.to_string(), d.path.clone()) {
                    return Err(PackError::new(
                        if previous == d.path {
                            "PLG-3109"
                        } else {
                            "PLG-4002"
                        },
                        "duplicate Blueprint",
                    ));
                }
                blueprints.insert(n.to_string(), uses(&d.node)?);
            }
            _ => {}
        }
    }
    if !project_seen {
        return Err(PackError::new("PLG-3114", "missing Project"));
    }
    let resolution = resolver::resolve(&catalog.descriptors(), &project, &blueprints)
        .map_err(|e| PackError::new(e.code, e.message))?;
    let lock = loaded
        .packs_lock
        .as_ref()
        .map(|bytes| lock::parse(bytes))
        .transpose()
        .map_err(|e| {
            PackError::new(
                e[0].code,
                format!(
                    ".plugness/packs.lock:{}:{} {}",
                    e[0].position.line, e[0].position.column, e[0].message
                ),
            )
        })?;
    let effective: Vec<_> = resolution
        .resources
        .iter()
        .map(|id| {
            let p = catalog
                .get(&id.name, Some(id.version))
                .expect("resolved catalog");
            lock::LockEntry {
                name: id.name.clone(),
                version: id.version,
                content_sha256: p.descriptor.content_sha256.clone(),
            }
        })
        .collect();
    let warnings = lock::compare(&effective, lock.as_ref());
    let mut resource_documents = Vec::new();
    for id in &resolution.resources {
        resource_documents.extend(
            catalog
                .get(&id.name, Some(id.version))?
                .documents
                .iter()
                .filter(|d| name(&d.node) != "pack-defaults")
                .cloned(),
        );
    }
    let mut project_fragments = Vec::new();
    let mut common_blueprint = Vec::new();
    for id in &resolution.project {
        for d in &catalog.get(&id.name, Some(id.version))?.documents {
            if name(&d.node) == "pack-defaults" {
                if kind(&d.node) == "Project" {
                    project_fragments.push(d.clone())
                } else {
                    common_blueprint.push(d.clone())
                }
            }
        }
    }
    let mut blueprint_fragments = BTreeMap::new();
    for (name, ids) in &resolution.blueprints {
        let mut fragments = common_blueprint.clone();
        for id in ids {
            fragments.extend(
                catalog
                    .get(&id.name, Some(id.version))?
                    .documents
                    .iter()
                    .filter(|d| {
                        kind(&d.node) == "Blueprint" && self::name(&d.node) == "pack-defaults"
                    })
                    .cloned(),
            );
        }
        blueprint_fragments.insert(name.clone(), fragments);
    }
    let mut inputs = loaded.inputs.clone();
    inputs.extend(resolution.inputs.iter().map(|i| iac_loader::Input {
        path: i.path.clone(),
        sha256: i.sha256.clone(),
    }));
    inputs.sort_by(|a, b| iac_loader::utf16_cmp(&a.path, &b.path));
    Ok(Prepared {
        resolution,
        project_documents: loaded
            .documents
            .iter()
            .map(|d| SourceDocument {
                file: d.path.clone(),
                node: d.node.clone(),
                layer: Layer::Project,
            })
            .collect(),
        resource_documents,
        project_fragments,
        blueprint_fragments,
        inputs,
        warnings,
    })
}
