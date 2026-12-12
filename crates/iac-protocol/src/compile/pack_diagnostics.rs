//! Positioned pack diagnostics. Catalog resolution remains owned by iac-packs.
use iac_diagnostics::{WireDiagnostic, from_message, origin_json};
use iac_merge::kernel::Origin;
use iac_model::{Resource, position_at};
use iac_packs::{
    catalog::{Catalog, PackError},
    resolver::{PackId, Scope, parse_reference},
};
use iac_syntax::Position;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

struct Use<'a> {
    resource: &'a Resource,
    index: usize,
    text: &'a str,
    position: Position,
}
impl Use<'_> {
    fn path(&self) -> String {
        format!("spec.use[{}]", self.index)
    }
    fn diagnostic(&self, code: &str, message: &str, args: &BTreeMap<&str, &str>) -> WireDiagnostic {
        let path = self.path();
        let mut d = from_message(code, message, &path, Some(self.resource), args)
            .at(&self.resource.file, Some(self.position));
        d.resource = Some(json!({"kind":self.resource.kind,"name":self.resource.name}));
        d.key_path = Some(path.clone());
        d.origin = Some(origin_json(&Origin {
            layer: if self.resource.kind == "Blueprint" {
                "blueprint"
            } else {
                "project"
            }
            .into(),
            source: self.resource.file.clone(),
            key_path: Some(path),
            line: Some(self.position.line),
            column: Some(self.position.column),
        }));
        d
    }
}
fn uses(resources: &[Resource]) -> Vec<Use<'_>> {
    let mut resources: Vec<_> = resources
        .iter()
        .filter(|r| matches!(r.kind.as_str(), "Project" | "Blueprint"))
        .collect();
    resources.sort_by(|a, b| {
        (a.kind != "Project")
            .cmp(&(b.kind != "Project"))
            .then_with(|| iac_loader::utf16_cmp(&a.name, &b.name))
            .then_with(|| iac_loader::utf16_cmp(&a.file, &b.file))
    });
    let mut result = Vec::new();
    for r in resources {
        if let Some(values) = r.spec.get("use").and_then(|v| v.as_array()) {
            for (index, value) in values.iter().enumerate() {
                if let Some(text) = value.as_str() {
                    result.push(Use {
                        resource: r,
                        index,
                        text,
                        position: position_at(&r.source, &format!("spec.use[{index}]"), false),
                    });
                }
            }
        }
    }
    result
}
pub fn preflight(resources: &[Resource]) -> Vec<WireDiagnostic> {
    preflight_with(iac_packs::bundled(), resources)
}
fn preflight_with(catalog: &Catalog, resources: &[Resource]) -> Vec<WireDiagnostic> {
    let all = uses(resources);
    let mut diagnostics = Vec::new();
    let mut versions: BTreeMap<&str, (u64, &Use<'_>)> = BTreeMap::new();
    for u in &all {
        let id = match parse_reference(u.text) {
            Ok(id) => id,
            Err(error) => {
                let name = u
                    .text
                    .strip_prefix("plugness:pack/")
                    .unwrap_or(u.text)
                    .split('@')
                    .next()
                    .unwrap_or(u.text);
                diagnostics.push(u.diagnostic(
                    error.code,
                    &error.message,
                    &BTreeMap::from([
                        ("ref", u.text),
                        ("iri", u.text),
                        ("name", name),
                        ("value", u.text),
                        ("constraint", "versioned local pack reference"),
                        ("constraintHint", "write plugness:pack/<name>@<integer>"),
                    ]),
                ));
                continue;
            }
        };
        let pack = match catalog.get(&id.name, Some(id.version)) {
            Ok(pack) => pack,
            Err(_) => {
                let available = catalog
                    .packs
                    .iter()
                    .filter(|p| p.descriptor.id.name == id.name)
                    .map(|p| p.descriptor.id.version.to_string())
                    .collect::<Vec<_>>();
                let version = id.version.to_string();
                let list = available.join(", ");
                let code = if available.is_empty() {
                    "PLG-1102"
                } else {
                    "PLG-1103"
                };
                diagnostics.push(u.diagnostic(
                    code,
                    "",
                    &BTreeMap::from([
                        ("name", id.name.as_str()),
                        ("version", version.as_str()),
                        ("list", list.as_str()),
                    ]),
                ));
                continue;
            }
        };
        if u.resource.kind == "Blueprint" && pack.descriptor.scope == Scope::Project {
            let condition = format!("pack {}@{} has scope project", id.name, id.version);
            diagnostics.push(u.diagnostic(
                "PLG-3114",
                &condition,
                &BTreeMap::from([("condition", condition.as_str())]),
            ));
        }
        let key = pack.descriptor.id.name.as_str();
        if let Some((version, first)) = versions.get(key) {
            if *version != id.version {
                let rule = format!(
                    "pack {} requested in versions {} and {}",
                    id.name, version, id.version
                );
                diagnostics.push(
                    u.diagnostic(
                        "PLG-3115",
                        &rule,
                        &BTreeMap::from([("rule", rule.as_str())]),
                    )
                    .related_place(
                        &first.resource.file,
                        first.position.line,
                        first.position.column,
                    ),
                );
            } else if std::ptr::eq(u.resource, first.resource) {
                diagnostics.push(
                    u.diagnostic(
                        "PLG-3107",
                        "duplicate pack reference",
                        &BTreeMap::from([
                            ("value", u.text),
                            ("constraint", "unique pack references"),
                            ("constraintHint", "remove the duplicate use entry"),
                        ]),
                    )
                    .related_place(
                        &first.resource.file,
                        first.position.line,
                        first.position.column,
                    ),
                );
            }
        } else {
            versions.insert(key, (id.version, u));
        }
    }
    diagnostics
}
fn includes(catalog: &Catalog, root: &PackId, target: &PackId) -> bool {
    let mut pending = vec![root.clone()];
    let mut seen = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if id == *target {
            return true;
        }
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Ok(pack) = catalog.get(&id.name, Some(id.version)) {
            pending.extend(
                pack.descriptor
                    .uses
                    .iter()
                    .filter_map(|r| parse_reference(r).ok()),
            );
        }
    }
    false
}
pub fn at_pack_origin(
    diag: WireDiagnostic,
    origin: &Origin,
    resources: &[Resource],
) -> WireDiagnostic {
    let Ok(target) = parse_reference(&origin.source) else {
        return diag;
    };
    if let Some(u) = uses(resources).iter().find(|u| {
        parse_reference(u.text).is_ok_and(|id| includes(iac_packs::bundled(), &id, &target))
    }) {
        diag.at_pack_use(&u.resource.file, u.position)
    } else {
        diag
    }
}
pub fn warnings(
    warnings: &[iac_packs::lock::LockWarning],
    resources: &[Resource],
) -> Vec<WireDiagnostic> {
    warnings
        .iter()
        .map(|w| {
            let target = PackId {
                name: w.name.clone(),
                version: w.version,
            };
            let mut d = iac_diagnostics::lock_warning(w);
            if let Some(u) = uses(resources).iter().find(|u| {
                parse_reference(u.text).is_ok_and(|id| includes(iac_packs::bundled(), &id, &target))
            }) {
                d = d.at(&u.resource.file, Some(u.position));
                d.resource = Some(json!({"kind":u.resource.kind,"name":u.resource.name}));
                d.key_path = Some(u.path());
                d.origin = Some(origin_json(&Origin {
                    layer: "pack".into(),
                    source: target.reference(),
                    key_path: Some("contentSha256".into()),
                    line: None,
                    column: None,
                }));
            }
            d
        })
        .collect()
}
fn lock_diagnostic(error: &iac_packs::lock::LockError) -> WireDiagnostic {
    let mut d = from_message(
        error.code,
        &error.message,
        &error.key_path,
        None,
        &BTreeMap::new(),
    )
    .at(".plugness/packs.lock", Some(error.position));
    // packs.lock is an input document, not an IR resource.
    d.resource = None;
    d.key_path = None;
    d.origin = None;
    d
}
pub fn lock_errors(bytes: &[u8]) -> Vec<WireDiagnostic> {
    match iac_packs::lock::parse(bytes) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.iter().map(lock_diagnostic).collect(),
    }
}
pub fn adapt_errors(errors: &[PackError], resources: &[Resource]) -> Vec<WireDiagnostic> {
    let all = uses(resources);
    errors
        .iter()
        .map(|error| {
            if let Some(tail) = error.message.strip_prefix(".plugness/packs.lock:") {
                let mut parts = tail.splitn(3, ':');
                let line = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let rest = parts.collect::<Vec<_>>().join(":");
                if let Some((column, message)) = rest.split_once(' ') {
                    if let Ok(column) = column.parse() {
                        let path = message.split(':').next().unwrap_or("");
                        return lock_diagnostic(&iac_packs::lock::LockError {
                            code: error.code,
                            key_path: path.into(),
                            message: message.into(),
                            position: Position {
                                line,
                                column,
                                offset: 0,
                            },
                        });
                    }
                }
            }
            let first = all
                .iter()
                .find(|u| {
                    error.message.contains(u.text)
                        || parse_reference(u.text).is_ok_and(|id| error.message.contains(&id.name))
                })
                .or_else(|| all.first());
            if let Some(u) = first {
                let args = if error.code == "PLG-2006" && error.message.contains("pack_depth") {
                    BTreeMap::from([("limitName", "pack_depth"), ("value", "9"), ("limit", "8")])
                } else {
                    BTreeMap::new()
                };
                u.diagnostic(error.code, &error.message, &args)
            } else {
                iac_diagnostics::from_pack(error).at(
                    "plugness.yaml",
                    Some(Position {
                        line: 1,
                        column: 1,
                        offset: 0,
                    }),
                )
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resource(kind: &str, name: &str, references: &[&str]) -> Resource {
        let text = format!(
            "kind: {kind}\nmetadata: {{name: {name}}}\nspec:\n  use:\n{}",
            references
                .iter()
                .map(|s| format!("    - {s}\n"))
                .collect::<String>()
        );
        let source = iac_syntax::parse(text.as_bytes()).documents.remove(0);
        Resource {
            kind: kind.into(),
            name: name.into(),
            spec: json!({"use":references}),
            file: if kind == "Project" {
                "plugness.yaml".into()
            } else {
                format!(".plugness/blueprints/{name}.yaml")
            },
            position: source.position,
            source,
            layer: iac_model::Layer::Project,
        }
    }
    #[test]
    fn yf_dgn_02_03_07_pack_preflight_aggregates_positioned_catalog_errors() {
        let resources = [
            resource(
                "Project",
                "app",
                &[
                    "plugness:pack/nope@1",
                    "plugness:pack/starter@9",
                    "plugness:pack/starter",
                    "https://example.test/p",
                ],
            ),
            resource("Blueprint", "worker", &["plugness:pack/starter@1"]),
        ];
        let diagnostics = preflight(&resources);
        assert_eq!(diagnostics.len(), 5);
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["PLG-1102", "PLG-1103", "PLG-1101", "PLG-1401", "PLG-3114"]
        );
        for (i, d) in diagnostics.iter().take(4).enumerate() {
            assert_eq!(d.line, Some(i + 5));
            assert_eq!(d.column, Some(7));
            assert!(d.resource.is_some());
            assert!(d.origin.is_some());
            assert!(!d.to_json().to_string().contains("<unavailable>"), "{d:?}");
        }
        assert_eq!(diagnostics[0].message, "unknown pack \"nope\"");
        assert_eq!(
            diagnostics[1].message,
            "pack \"starter\" has no version 9; available: 1"
        );
    }
    #[test]
    fn yf_dgn_02_08_pack_versions_duplicates_and_transitive_origin() {
        let mut catalog = iac_packs::bundled().clone();
        let mut second = catalog.get("code-worker", Some(1)).unwrap().clone();
        second.descriptor.id.version = 2;
        catalog.packs.push(second);
        let resources = [
            resource("Project", "app", &["plugness:pack/code-worker@1"]),
            resource("Blueprint", "worker", &["plugness:pack/code-worker@2"]),
        ];
        let diagnostics = preflight_with(&catalog, &resources);
        assert!(
            diagnostics.iter().any(|d| d.code == "PLG-3115"
                && d.message.contains("first defined at plugness.yaml:5:7"))
        );
        let duplicate = preflight(&[resource(
            "Project",
            "app",
            &["plugness:pack/code-worker@1", "plugness:pack/code-worker@1"],
        )]);
        assert_eq!(duplicate.len(), 1);
        assert_eq!(duplicate[0].line, Some(6));
        assert!(
            duplicate[0]
                .message
                .contains("first defined at plugness.yaml:5:7")
        );
        let origin = Origin {
            layer: "pack".into(),
            source: "plugness:pack/code-worker@1".into(),
            key_path: None,
            line: None,
            column: None,
        };
        let d = iac_diagnostics::from_catalog("PLG-2004", &BTreeMap::new()).unwrap();
        let d = at_pack_origin(d, &origin, &resources);
        assert_eq!(d.file.as_deref(), Some("plugness.yaml"));
        assert_eq!(d.line, Some(5));
    }
    #[test]
    fn yf_dgn_02_09_pack_warning_points_to_use_and_lock_errors_stay_inputs() {
        let resources = [resource("Project", "app", &["plugness:pack/starter@1"])];
        let d = warnings(
            &[iac_packs::lock::LockWarning {
                code: "PLG-1201",
                name: "starter".into(),
                version: 1,
                message: String::new(),
                hint: String::new(),
            }],
            &resources,
        )
        .remove(0);
        assert_eq!(d.severity, "warning");
        assert_eq!(d.file.as_deref(), Some("plugness.yaml"));
        assert_eq!(d.column, Some(7));
        assert_eq!(d.origin.as_ref().unwrap()["keyPath"], "contentSha256");
        assert!(plugness_core::frontend_result::diagnostics(&json!([d.to_json()]), "yaml").is_ok());
        assert_eq!(
            d.origin.as_ref().unwrap()["source"],
            "plugness:pack/starter@1"
        );
        let errors = lock_errors(b"version: wrong\npacks: wrong\n");
        assert!(!errors.is_empty());
        assert!(
            errors
                .iter()
                .all(|d| d.file.as_deref() == Some(".plugness/packs.lock") && d.resource.is_none())
        );
        let adapted = adapt_errors(
            &[PackError::new(
                "PLG-3107",
                ".plugness/packs.lock:4:8 packs[0].version: value violates version",
            )],
            &resources,
        );
        assert_eq!(adapted[0].line, Some(4));
        assert_eq!(adapted[0].column, Some(8));
    }
}
