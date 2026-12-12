//! Read-only frontend protocol adapters. All writes belong to the core.
use crate::{CompileParams, RpcError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
pub fn export(ir: &Value) -> Result<Value, RpcError> {
    let files = iac_tools::export::files(ir).map_err(|e| RpcError::new(-32602, e, "invalid_ir"))?;
    let mut loaded = iac_loader::LoadedProject {
        documents: vec![],
        packs_lock: None,
        inputs: vec![],
        read_order: vec![],
    };
    for (path, content) in &files {
        let parsed = iac_syntax::parse(content.as_bytes());
        if !parsed.is_valid() {
            return Err(RpcError::new(
                -32004,
                format!("export parse mismatch at {path}: {:?}", parsed.diagnostics),
                "export_roundtrip_mismatch",
            ));
        }
        loaded.inputs.push(iac_loader::Input {
            path: path.clone(),
            sha256: format!("{:x}", Sha256::digest(content.as_bytes())),
        });
        loaded.read_order.push(path.clone());
        loaded
            .documents
            .extend(
                parsed
                    .documents
                    .into_iter()
                    .enumerate()
                    .map(|(document_index, node)| iac_loader::LoadedDocument {
                        path: path.clone(),
                        document_index,
                        node,
                    }),
            );
    }
    let compiled = crate::compile::compile_loaded(
        &CompileParams {
            root: Default::default(),
            domain: None,
            blueprint: None,
            sets: vec![],
        },
        &"0".repeat(64),
        loaded,
    )?;
    if compiled["ir"].is_null()
        || iac_tools::export::resource_values(ir)
            != iac_tools::export::resource_values(&compiled["ir"])
    {
        let before = iac_tools::export::resource_values(ir);
        let after = iac_tools::export::resource_values(&compiled["ir"]);
        let paths: Vec<_> = before
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !after.as_array().unwrap().contains(r))
            .map(|r| {
                format!(
                    "{}/{}",
                    r["kind"].as_str().unwrap(),
                    r["name"].as_str().unwrap()
                )
            })
            .collect();
        return Err(RpcError::new(
            -32004,
            format!(
                "expanded YAML resources did not round-trip: {}",
                compiled["diagnostics"]
            ),
            "export_roundtrip_mismatch",
        )
        .detail("paths", json!(paths)));
    }
    Ok(
        json!({"files":files.into_iter().map(|(path,content)|json!({"path":path,"content":content})).collect::<Vec<_>>(),"diagnostics":[]}),
    )
}
fn files(
    root: &Path,
    params: &serde_json::Map<String, Value>,
) -> Result<(Vec<String>, Vec<iac_diagnostics::WireDiagnostic>), RpcError> {
    let paths = params
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| RpcError::params("files must be an array"))?;
    let mut files = paths
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| RpcError::params("files must contain strings"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut diagnostics = Vec::new();
    if files.is_empty() {
        let (found, error) =
            iac_loader::source_files(root).map_err(|e| RpcError::failure(e.to_string()))?;
        files = found;
        if let Some(e) = error {
            diagnostics = iac_diagnostics::from_loader(&e);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    files.retain(|p| seen.insert(p.clone()));
    Ok((files, diagnostics))
}
pub fn format(
    root: &Path,
    params: &serde_json::Map<String, Value>,
    migration: bool,
) -> Result<Value, RpcError> {
    if migration
        && params.get("targetVersion").and_then(Value::as_str) != Some(iac_model::API_VERSION)
    {
        return Err(RpcError::new(
            -32602,
            "unknown migration target",
            "unknown_target",
        ));
    }
    let (paths, mut diagnostics) = files(root, params)?;
    let mut context =
        iac_loader::Context::new(root).map_err(|e| RpcError::failure(e.to_string()))?;
    let mut changes = Vec::new();
    for path in paths {
        let bytes = match context.read(&path, iac_loader::MAX_FILE_BYTES) {
            Ok(b) => b,
            Err(e) => {
                diagnostics.extend(iac_diagnostics::from_loader(&e));
                continue;
            }
        };
        let parsed = iac_syntax::parse(&bytes);
        if !parsed.is_valid() {
            diagnostics.extend(
                parsed
                    .diagnostics
                    .iter()
                    .map(|d| iac_diagnostics::from_syntax(&path, d)),
            );
            if !migration {
                changes.push(json!({"path":path,"changed":false,"content":null}));
            }
            continue;
        }
        if migration {
            for doc in &parsed.documents {
                let api = iac_model::field(doc, "apiVersion");
                let version = api.and_then(iac_model::scalar_text).unwrap_or("");
                if iac_tools::migrate::release()
                    .plan(version, iac_model::API_VERSION, &parsed.source)
                    .is_err()
                {
                    let d = iac_model::Diagnostic::new(
                        "PLG-3102",
                        &path,
                        "apiVersion",
                        "unsupported apiVersion",
                        api.map_or(doc.position, |n| n.position),
                    );
                    diagnostics.push(iac_diagnostics::from_model(&d, None));
                }
            }
        } else {
            let content = iac_tools::yaml::format(&bytes).expect("already parsed");
            let changed = content.as_bytes() != bytes;
            changes.push(json!({"path":path,"changed":changed,"content":if changed{Some(content)}else{None}}));
        }
    }
    let mut diagnostics = iac_diagnostics::finish(diagnostics);
    diagnostics.dedup();
    let diagnostics: Vec<_> = diagnostics.iter().map(|d| d.to_json()).collect();
    Ok(if migration {
        json!({"plan":[],"diagnostics":diagnostics})
    } else {
        json!({"changes":changes,"diagnostics":diagnostics})
    })
}
