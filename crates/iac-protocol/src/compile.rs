//! Whole-project compilation. File access belongs to Loader; assembly is pure.
use crate::{CompileParams, RpcError};
use iac_diagnostics::{WireDiagnostic, from_merge, from_model};
use iac_model::{Layer, Resource, SourceDocument, field, scalar_text};
use serde_json::{Value, json};
use std::collections::BTreeMap;
mod generated_references;
mod pack_diagnostics;

fn reference_inputs(
    prepared: &iac_packs::prepare::Prepared,
    authored: &[Resource],
) -> Vec<Resource> {
    let mut records = Vec::new();
    for source in prepared
        .resource_documents
        .iter()
        .chain(&prepared.project_fragments)
        .chain(prepared.blueprint_fragments.values().flatten())
    {
        if let Some(spec) = field(&source.node, "spec") {
            records.push(resource(source, source_value(spec)));
        }
    }
    records.extend_from_slice(authored);
    // Generated names are reserved only while rules are present. Their actual
    // creation and all effective references are checked again after expansion.
    generated_references::reserve(&mut records, prepared, authored);
    records
}

fn source_value(node: &iac_syntax::Node) -> Value {
    use iac_syntax::{ScalarKind, Value as Ast};
    match &node.value {
        Ast::Scalar(s) => match s.kind {
            ScalarKind::Null => Value::Null,
            ScalarKind::Boolean(v) => json!(v),
            ScalarKind::Integer(v) => json!(v),
            _ => json!(s.text),
        },
        Ast::Sequence(a) => Value::Array(a.iter().map(source_value).collect()),
        Ast::Mapping(m) => Value::Object(
            m.iter()
                .filter_map(|(k, v)| scalar_text(k).map(|k| (k.into(), source_value(v))))
                .collect(),
        ),
    }
}

fn response(ir: Option<Value>, diagnostics: Vec<WireDiagnostic>) -> Value {
    let diagnostics = iac_diagnostics::finish(diagnostics);
    let ir = if iac_diagnostics::has_errors(&diagnostics) {
        None
    } else {
        ir
    };
    json!({"ir":ir,"diagnostics":diagnostics.iter().map(WireDiagnostic::to_json).collect::<Vec<_>>()})
}
fn resource(source: &SourceDocument, spec: Value) -> Resource {
    Resource {
        kind: field(&source.node, "kind")
            .and_then(scalar_text)
            .unwrap_or("")
            .into(),
        name: field(&source.node, "metadata")
            .and_then(|n| field(n, "name"))
            .and_then(scalar_text)
            .unwrap_or("")
            .into(),
        spec,
        file: source.file.clone(),
        position: source.node.position,
        source: source.node.clone(),
        layer: source.layer.clone(),
    }
}
fn context<'a>(resources: &'a [Resource], file: &str, line: usize) -> Option<&'a Resource> {
    resources
        .iter()
        .filter(|r| r.file == file && r.position.line <= line)
        .max_by_key(|r| r.position.line)
}
fn merge_context<'a>(
    error: &iac_merge::kernel::MergeError,
    resources: &'a [Resource],
    params: &CompileParams,
) -> Option<&'a Resource> {
    if let Some(id) = error
        .message
        .strip_prefix("merged ")
        .and_then(|s| s.split_once(':'))
        .map(|(s, _)| s)
    {
        if let Some((kind, name)) = id.split_once('/') {
            if let Some(r) = resources.iter().find(|r| r.kind == kind && r.name == name) {
                return Some(r);
            }
        }
    }
    if error.origins.last().is_some_and(|o| o.layer == "run") {
        let index = error
            .message
            .split("argument ")
            .nth(1)
            .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|s| s.parse::<usize>().ok());
        let arg = index.and_then(|n| params.sets.get(n));
        let target = arg
            .and_then(|s| s.split_once('='))
            .map(|(lhs, _)| lhs)
            .and_then(|lhs| lhs.split_once(':'))
            .and_then(|(target, _)| target.split_once('/'));
        let (kind, name) =
            target.unwrap_or(("Blueprint", params.blueprint.as_deref().unwrap_or("")));
        return resources.iter().find(|r| r.kind == kind && r.name == name);
    }
    error
        .origins
        .last()
        .and_then(|o| context(resources, &o.source, o.line.unwrap_or(1)))
}
/// Binary identity is supplied by the server's lazy executable hash cache.
pub fn compile(params: &CompileParams, binary_sha256: &str) -> Result<Value, RpcError> {
    let loaded = match iac_loader::load(&params.root) {
        Ok(v) => v,
        Err(mut e) => {
            if e.code == "PLG-1004" && e.path == "plugness.yaml" {
                e.code = "PLG-1001";
                e.message = "plugness.yaml was not found at the project root".into();
            }
            return Ok(response(None, iac_diagnostics::from_loader(&e)));
        }
    };
    compile_loaded(params, binary_sha256, loaded)
}
/// Shared compilation stages for secure Loader input and export's virtual files.
pub fn compile_loaded(
    params: &CompileParams,
    binary_sha256: &str,
    loaded: iac_loader::LoadedProject,
) -> Result<Value, RpcError> {
    let mut diagnostics = Vec::new();
    let mut resources = Vec::new();
    let mut identities = BTreeMap::new();
    let mut projects = 0;
    for document in &loaded.documents {
        let source = SourceDocument {
            file: document.path.clone(),
            node: document.node.clone(),
            layer: Layer::Project,
        };
        let placeholder = resource(
            &source,
            field(&source.node, "spec")
                .map(source_value)
                .unwrap_or(Value::Null),
        );
        match iac_model::validate_envelope(&source) {
            Err(errors) => {
                diagnostics.extend(errors.iter().map(|e| from_model(e, Some(&placeholder))));
                continue;
            }
            Ok((kind, name)) => {
                if kind == "Project" {
                    projects += 1;
                    if source.file != "plugness.yaml" || projects > 1 {
                        let e = iac_model::Diagnostic::new(
                            "PLG-3114",
                            &source.file,
                            "kind",
                            "Project is only allowed once in plugness.yaml",
                            source.node.position,
                        );
                        diagnostics.push(from_model(&e, Some(&placeholder)));
                    }
                }
                if let Some((file, position)) = identities.insert(
                    (kind.clone(), name.clone()),
                    (source.file.clone(), source.node.position),
                ) {
                    let e = iac_model::Diagnostic::new(
                        if file == source.file {
                            "PLG-3109"
                        } else {
                            "PLG-4002"
                        },
                        &source.file,
                        "metadata.name",
                        format!(
                            "duplicate {kind} {name}; first defined at {file}:{}:{}",
                            position.line, position.column
                        ),
                        iac_model::position_at(&source.node, "metadata.name", false),
                    );
                    diagnostics.push(from_model(&e, Some(&placeholder)));
                }
                let spec = field(&source.node, "spec").expect("validated envelope");
                match iac_model::contribution::convert_for_merge(
                    &kind,
                    &name,
                    spec,
                    &source.file,
                ) {
                    Ok(spec) => resources.push(resource(&source, spec.value)),
                    Err(errors) => {
                        diagnostics.extend(errors.iter().map(|e| from_model(e, Some(&placeholder))))
                    }
                }
            }
        }
    }
    if projects == 0 {
        diagnostics.push(
            iac_diagnostics::from_message(
                "PLG-3114",
                "exactly one Project is required",
                "kind",
                None,
                &BTreeMap::new(),
            )
            .at(
                "plugness.yaml",
                Some(iac_syntax::Position {
                    line: 1,
                    column: 1,
                    offset: 0,
                }),
            ),
        );
    }
    if iac_diagnostics::has_errors(&diagnostics) {
        return Ok(response(None, diagnostics));
    }
    diagnostics.extend(pack_diagnostics::preflight(&resources));
    if let Some(bytes) = &loaded.packs_lock {
        diagnostics.extend(pack_diagnostics::lock_errors(bytes));
    }
    if iac_diagnostics::has_errors(&diagnostics) {
        return Ok(response(None, diagnostics));
    }
    let prepared = match iac_packs::prepare::prepare(iac_packs::bundled(), &loaded) {
        Ok(v) => v,
        Err(errors) => {
            diagnostics.extend(pack_diagnostics::adapt_errors(&errors, &resources));
            return Ok(response(None, diagnostics));
        }
    };
    diagnostics.extend(pack_diagnostics::warnings(&prepared.warnings, &resources));
    let references = reference_inputs(&prepared, &resources);
    let reference_errors = iac_model::references::validate_contributions(&references);
    if !reference_errors.is_empty() {
        diagnostics.extend(
            reference_errors
                .iter()
                .map(|e| from_model(e, context(&references, &e.file, e.position.line))),
        );
        return Ok(response(None, diagnostics));
    }
    let merged = match iac_merge::resolve(
        &prepared,
        iac_packs::bundled(),
        params.blueprint.as_deref(),
        &params.sets,
        Some(&iac_rules::Compiler),
    ) {
        Ok(v) => v,
        Err(errors) => {
            diagnostics.extend(errors.iter().map(|e| {
                let r = merge_context(e, &resources, params);
                let mut d = from_merge(e, r);
                if let Some(o) = e.origins.last().filter(|o| o.layer == "pack") {
                    d = pack_diagnostics::at_pack_origin(d, o, &resources);
                }
                d
            }));
            return Ok(response(None, diagnostics));
        }
    };
    diagnostics.extend(merged.rule_warnings.iter().map(|w| {
        iac_diagnostics::rule_warning(
            w,
            context(&resources, &w.origin.source, w.origin.line.unwrap_or(1)),
        )
    }));
    let effective: Vec<_> = merged
        .resources
        .iter()
        .map(|r| {
            let mut result = resources
                .iter()
                .find(|x| x.kind == r.kind && x.name == r.name)
                .cloned()
                .unwrap_or_else(|| resources[0].clone());
            result.kind = r.kind.clone();
            result.name = r.name.clone();
            result.spec = r.spec.clone();
            result
        })
        .collect();
    if let Some(domain) = &params.domain {
        if let Some(e) = iac_model::references::validate_selector_domain(&effective, domain) {
            diagnostics.push(from_model(&e, None));
            return Ok(response(None, diagnostics));
        }
    }
    let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"yaml","version":env!("CARGO_PKG_VERSION"),"binarySha256":binary_sha256},"inputs":merged.inputs.iter().map(|i|json!({"path":i.path,"sha256":i.sha256})).collect::<Vec<_>>(),"resources":merged.resources.iter().map(|r|json!({"kind":r.kind,"name":r.name,"spec":r.spec,"origin":iac_merge::kernel::ir_origins(&r.kind, &r.spec, &r.origins).iter().map(|(p,o)|(p.clone(),iac_diagnostics::origin_json(o))).collect::<serde_json::Map<_,_>>()})).collect::<Vec<_>>()});
    if let Some((name, actual, limit)) = ir_limit(&ir) {
        diagnostics.push(
            iac_diagnostics::from_catalog(
                "PLG-2006",
                &BTreeMap::from([
                    ("limitName", name),
                    ("value", actual.to_string().as_str()),
                    ("limit", limit.to_string().as_str()),
                ]),
            )
            .map_err(RpcError::failure)?,
        );
        return Ok(response(None, diagnostics));
    }
    let structural_errors = plugness_ir::document::schema_errors(&ir);
    if !structural_errors.is_empty() {
        return Err(RpcError::failure(format!(
            "assembler produced invalid IR: {structural_errors:?}"
        )));
    }
    Ok(response(Some(ir), diagnostics))
}
fn depth(value: &Value) -> usize {
    match value {
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}
pub fn ir_limit(ir: &Value) -> Option<(&'static str, usize, usize)> {
    let count = ir["resources"].as_array().map_or(0, Vec::len);
    if count > 2048 {
        return Some(("ir_resources", count, 2048));
    }
    let depth = depth(ir);
    if depth > 32 {
        return Some(("ir_depth", depth, 32));
    }
    let bytes = plugness_ir::canonical::to_vec(ir).ok()?.len();
    if bytes > 8388608 {
        return Some(("ir_bytes", bytes, 8388608));
    }
    None
}
#[cfg(test)]
mod tests;
