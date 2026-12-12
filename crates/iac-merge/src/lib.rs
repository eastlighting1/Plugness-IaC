//! Pure five-layer merge orchestration; core normalization remains core-owned.
pub mod kernel;
pub mod origins;
pub mod rules;
pub mod run;
use iac_model::{Layer, SourceDocument, field, scalar_text};
use iac_packs::{catalog::Catalog, prepare::Prepared};
use kernel::{MergeError, Tracked};
use serde_json::{Value, json};
use std::collections::BTreeMap;
#[derive(Clone, Debug)]
pub struct ResolvedResource {
    pub kind: String,
    pub name: String,
    pub spec: Value,
    pub origins: BTreeMap<String, kernel::Origin>,
}
#[derive(Debug)]
pub struct MergeOutput {
    pub resources: Vec<ResolvedResource>,
    pub inputs: Vec<iac_loader::Input>,
    pub warnings: Vec<iac_packs::lock::LockWarning>,
    pub rule_warnings: Vec<RuleWarning>,
}
#[derive(Clone, Debug)]
pub struct RuleWarning {
    pub code: &'static str,
    pub message: String,
    pub origin: kernel::Origin,
}
pub struct RuleStage {
    pub resources: BTreeMap<(String, String), Tracked>,
    pub warnings: Vec<RuleWarning>,
}
#[derive(Clone, Debug)]
pub struct PendingRules {
    pub source: SourceDocument,
    pub rules: Value,
}
pub trait RuleCompiler {
    fn compile(
        &self,
        resources: &BTreeMap<(String, String), Tracked>,
        pending: &[PendingRules],
    ) -> Result<Vec<rules::RuleWrite>, MergeError> {
        let _ = (resources, pending);
        Err(error(
            "rules_stage_required",
            "spec.rules",
            "compiler must implement compile or compile_stage",
        ))
    }
    fn compile_stage(
        &self,
        resources: &BTreeMap<(String, String), Tracked>,
        pending: &[PendingRules],
    ) -> Result<RuleStage, MergeError> {
        let writes = self.compile(resources, pending)?;
        let mut resources = resources.clone();
        rules::apply(&mut resources, &writes)?;
        Ok(RuleStage {
            resources,
            warnings: Vec::new(),
        })
    }
}
fn error(code: &'static str, path: &str, message: impl Into<String>) -> MergeError {
    MergeError {
        code,
        key_path: path.into(),
        message: message.into(),
        origins: Vec::new(),
    }
}
fn doc_kind(d: &SourceDocument) -> &str {
    field(&d.node, "kind").and_then(scalar_text).unwrap_or("")
}
fn doc_name(d: &SourceDocument) -> &str {
    field(&d.node, "metadata")
        .and_then(|m| field(m, "name"))
        .and_then(scalar_text)
        .unwrap_or("")
}
fn model_error(d: &iac_model::Diagnostic, source: &SourceDocument) -> MergeError {
    let mut error = error(d.code, &d.key_path, &d.message);
    if let Some(hint) = &d.hint {
        error.message.push_str("; ");
        error.message.push_str(hint);
    }
    let (layer, file) = match &source.layer {
        Layer::Pack(uri) => ("pack", uri.clone()),
        Layer::Project => (
            if doc_kind(source) == "Blueprint" {
                "blueprint"
            } else {
                "project"
            },
            source.file.clone(),
        ),
    };
    error.origins.push(kernel::Origin {
        layer: layer.into(),
        source: file,
        key_path: Some(d.key_path.clone()),
        line: Some(d.position.line),
        column: Some(d.position.column),
    });
    error
}
fn convert(d: &SourceDocument) -> Result<Tracked, MergeError> {
    let (kind, name) = iac_model::validate_envelope(d).map_err(|ds| model_error(&ds[0], d))?;
    let spec = field(&d.node, "spec").expect("validated envelope");
    let converted =
        iac_model::contribution::convert_for_merge(&kind, &name, spec, &d.file)
            .map_err(|ds| model_error(&ds[0], d))?;
    Ok(origins::track_converted(&kind, d, converted))
}
/// Resolve all implemented stages. Rules require an explicit compiler; they are never ignored.
pub fn resolve(
    prepared: &Prepared,
    catalog: &Catalog,
    selector: Option<&str>,
    sets: &[String],
    compiler: Option<&dyn RuleCompiler>,
) -> Result<MergeOutput, Vec<MergeError>> {
    resolve_inner(prepared, catalog, selector, sets, compiler).map_err(|e| e.0)
}
struct Failures(Vec<MergeError>);
impl From<MergeError> for Failures {
    fn from(error: MergeError) -> Self {
        Self(vec![error])
    }
}
fn resolve_inner(
    prepared: &Prepared,
    catalog: &Catalog,
    selector: Option<&str>,
    sets: &[String],
    compiler: Option<&dyn RuleCompiler>,
) -> Result<MergeOutput, Failures> {
    let mut chains: BTreeMap<(String, String), Vec<SourceDocument>> = BTreeMap::new();
    for d in &prepared.resource_documents {
        chains
            .entry((doc_kind(d).into(), doc_name(d).into()))
            .or_default()
            .push(d.clone());
    }
    let mut project_count = 0;
    let mut seen = BTreeMap::new();
    let mut authored = BTreeMap::new();
    for d in &prepared.project_documents {
        let (kind, name) = iac_model::validate_envelope(d)
            .map_err(|ds| error(ds[0].code, &ds[0].key_path, &ds[0].message))?;
        if kind == "Project" {
            project_count += 1;
            if d.file != "plugness.yaml" {
                return Err(error("PLG-3114", "kind", "Project must be in plugness.yaml").into());
            }
        }
        let id = (kind, name);
        if let Some(first) = seen.insert(id.clone(), d.file.clone()) {
            return Err(error(
                if first == d.file {
                    "PLG-3109"
                } else {
                    "PLG-4002"
                },
                "metadata.name",
                "duplicate project resource",
            )
            .into());
        }
        authored.insert(id.clone(), d.clone());
        chains.entry(id).or_default();
    }
    if project_count != 1 {
        return Err(error("PLG-3114", "kind", "exactly one Project required").into());
    }
    let mut common = Vec::new();
    for id in &prepared.resolution.project {
        let pack = catalog
            .get(&id.name, Some(id.version))
            .map_err(|e| error(e.code, "spec.use", e.message))?;
        common.extend(
            pack.documents
                .iter()
                .filter(|d| doc_kind(d) == "Blueprint" && doc_name(d) == "pack-defaults")
                .cloned(),
        );
    }
    for ((kind, name), chain) in &mut chains {
        if kind == "Project" {
            chain.extend(prepared.project_fragments.iter().cloned());
        }
        if kind == "Blueprint" {
            chain.extend(
                prepared
                    .blueprint_fragments
                    .get(name)
                    .unwrap_or(&common)
                    .iter()
                    .cloned(),
            );
        }
        if let Some(d) = authored.get(&(kind.clone(), name.clone())) {
            chain.push(d.clone());
        }
    }
    let mut resources = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut pending = Vec::new();
    let mut chain_errors = Vec::new();
    for (id, chain) in chains {
        let mut result = Tracked {
            value: json!({}),
            origins: BTreeMap::new(),
        };
        for d in &chain {
            let mut overlay = match convert(d) {
                Ok(value) => value,
                Err(error) => {
                    chain_errors.push(error);
                    break;
                }
            };
            if matches!(id.0.as_str(), "Project" | "Blueprint") {
                if let Some(rules) = overlay.value.get("rules") {
                    pending.push(PendingRules {
                        source: d.clone(),
                        rules: rules.clone(),
                    });
                }
                for key in ["use", "include", "rules"] {
                    overlay.value.as_object_mut().unwrap().remove(key);
                    overlay
                        .origins
                        .retain(|p, _| !origins::under(p, &format!("spec.{key}")));
                }
            }
            result = match kernel::merge(&id.0, &result, &overlay) {
                Ok(value) => value,
                Err(error) => {
                    chain_errors.push(error);
                    break;
                }
            };
        }
        if let Some(last) = chain.last() {
            sources.insert(id.clone(), last.clone());
        }
        resources.insert(id, result);
    }
    if !chain_errors.is_empty() {
        return Err(Failures(chain_errors));
    }
    pending.sort_by(|a, b| {
        (doc_kind(&a.source) != "Project")
            .cmp(&(doc_kind(&b.source) != "Project"))
            .then_with(|| iac_loader::utf16_cmp(doc_name(&a.source), doc_name(&b.source)))
    });
    let mut rule_warnings = Vec::new();
    if !pending.is_empty() {
        let compiler = compiler.ok_or_else(|| {
            error(
                "rules_stage_required",
                "spec.rules",
                "rules compilation requires WBS4.6; merge does not discard rules",
            )
        })?;
        let stage = compiler.compile_stage(&resources, &pending)?;
        resources = stage.resources;
        rule_warnings = stage.warnings;
    }
    run::apply(&mut resources, selector, sets)?;
    let mut validation_errors = Vec::new();
    for ((kind, name), tracked) in &mut resources {
        if let Err(error) = kernel::canonicalize(kind, tracked) {
            validation_errors.push(error);
            continue;
        }
        let explicit_no_default = kind == "Project" && tracked.value.get("default_domain") == Some(&Value::Null);
        if explicit_no_default {
            tracked.value.as_object_mut().unwrap().remove("default_domain");
            tracked.origins.retain(|path, _| path != "spec.default_domain");
        }
        if kind == "Project" && !explicit_no_default && tracked.value.get("default_domain").is_none() {
            if let Some(domains) = tracked.value.get("domains").and_then(Value::as_array) {
                if domains.len() == 1 {
                    if let Some(id) = domains[0].get("id").and_then(Value::as_str) {
                        let id = id.to_string();
                        let source =
                            origins::lookup(&tracked.origins, &format!("spec.domains[{id}].id"))
                                .or_else(|| origins::lookup(&tracked.origins, "spec.domains[0].id"))
                                .cloned()
                                .ok_or_else(|| {
                                    error(
                                        "missing_origin",
                                        "spec.domains",
                                        "cannot derive without origin",
                                    )
                                })?;
                        tracked.value["default_domain"] = json!(id);
                        tracked.origins.insert("spec.default_domain".into(), source);
                    }
                }
            }
        }
        let source = sources
            .get(&(kind.clone(), name.clone()))
            .or_else(|| sources.values().next())
            .expect("Project source");
        let error_start = validation_errors.len();
        if kind == "Brief" {
            let spec_node = field(&source.node, "spec").unwrap_or(&source.node);
            for d in iac_model::brief::validate_spec(&tracked.value, &source.file, spec_node) {
                let mut error = model_error(&d, source);
                if let Some(origin) = origins::lookup(&tracked.origins, &d.key_path) {
                    error.origins = vec![origin.clone()];
                }
                validation_errors.push(error);
            }
        }
        let errors = plugness_ir::schema::validate_spec(kind, name, &tracked.value)
            .map_err(|_| error("PLG-3103", "kind", "unknown kind"))?;
        for e in errors {
            let code = if e.code == "PLG-3110"
                || (kind == "Brief" && e.code == "PLG-3115" && e.key_path == "spec.required")
            {
                "PLG-3107"
            } else {
                e.code
            };
            if validation_errors[error_start..]
                .iter()
                .any(|d| d.code == code && d.key_path == e.key_path)
            {
                continue;
            }
            let d = iac_model::Diagnostic::new(
                code,
                &source.file,
                &e.key_path,
                format!("merged {kind}/{name} violates schema at {}", e.key_path),
                iac_model::position_at(&source.node, &e.key_path, false),
            );
            let mut error = model_error(&d, source);
            if let Some(origin) = origins::lookup(&tracked.origins, &e.key_path) {
                error.origins = vec![origin.clone()];
            }
            validation_errors.push(error);
        }
        if validation_errors.len() == error_start {
            if let Err(error) =
                origins::ensure_resource_coverage(kind, &tracked.value, &tracked.origins)
            {
                validation_errors.push(error);
            }
        }
    }
    // C3/final schema failures suppress dependent missing-reference errors.
    if !validation_errors.is_empty() {
        return Err(Failures(validation_errors));
    }
    let mut reference_sources = BTreeMap::new();
    let reference_resources: Vec<_> = resources
        .iter()
        .map(|((kind, name), t)| {
            let source = sources
                .get(&(kind.clone(), name.clone()))
                .or_else(|| {
                    t.origins
                        .values()
                        .find_map(|o| sources.values().find(|d| d.file == o.source))
                })
                .or_else(|| sources.values().next())
                .expect("one Project is required");
            let identity = format!("{kind}/{name}");
            reference_sources.insert(identity.clone(), source);
            iac_model::Resource {
                kind: kind.clone(),
                name: name.clone(),
                spec: t.value.clone(),
                file: identity,
                position: source.node.position,
                source: source.node.clone(),
                layer: Layer::Project,
            }
        })
        .collect();
    let mut reference_errors = Vec::new();
    for d in iac_model::references::validate(&reference_resources) {
        let resource = reference_resources
            .iter()
            .find(|r| r.file == d.file)
            .expect("reference identity");
        let source = reference_sources[&d.file];
        let tracked = &resources[&(resource.kind.clone(), resource.name.clone())];
        let mut error = model_error(&d, source);
        let canonical = origins::diagnostic_path(&resource.kind, &tracked.value, &d.key_path)
            .unwrap_or_else(|| d.key_path.clone());
        if let Some(origin) = origins::lookup(&tracked.origins, &canonical) {
            error.origins = vec![origin.clone()];
        }
        error.message = format!(
            "merged {}/{}: {}",
            resource.kind, resource.name, error.message
        );
        reference_errors.push(error);
    }
    if !reference_errors.is_empty() {
        return Err(Failures(reference_errors));
    }
    for ((kind, _), tracked) in &mut resources {
        kernel::compact_origins(kind, tracked);
    }
    let mut output: Vec<_> = resources
        .into_iter()
        .map(|((kind, name), t)| ResolvedResource {
            kind,
            name,
            spec: t.value,
            origins: t.origins,
        })
        .collect();
    output.sort_by(|a, b| {
        iac_loader::utf16_cmp(&a.kind, &b.kind)
            .then_with(|| iac_loader::utf16_cmp(&a.name, &b.name))
    });
    Ok(MergeOutput {
        resources: output,
        inputs: prepared.inputs.clone(),
        warnings: prepared.warnings.clone(),
        rule_warnings,
    })
}
