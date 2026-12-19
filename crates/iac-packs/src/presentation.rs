//! Pure pack inspection, eject plans, and preset file plans. No writes.
use crate::catalog::{Catalog, File, PackError};
use iac_model::{field, scalar_text};
use iac_syntax::{Node, ScalarKind, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackListing {
    pub name: String,
    pub version: u64,
    pub content_sha256: String,
    pub description: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackShow {
    pub files: Vec<File>,
    pub content_sha256: String,
}
pub fn list(catalog: &Catalog) -> Vec<PackListing> {
    let mut entries: Vec<_> = catalog
        .packs
        .iter()
        .map(|p| PackListing {
            name: p.descriptor.id.name.clone(),
            version: p.descriptor.id.version,
            content_sha256: p.descriptor.content_sha256.clone(),
            description: p.description.clone(),
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.version.cmp(&b.version)));
    entries
}
pub fn show(catalog: &Catalog, name: &str, version: Option<u64>) -> Result<PackShow, PackError> {
    let pack = catalog.get(name, version)?;
    Ok(PackShow {
        files: pack.files.clone(),
        content_sha256: pack.descriptor.content_sha256.clone(),
    })
}
fn filename(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'));
    if reserved {
        format!("_{name}")
    } else {
        name.into()
    }
}
fn folder(kind: &str) -> Option<&'static str> {
    Some(match kind {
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
        _ => return None,
    })
}
// Flow YAML preserves exact scalar kinds/lexemes without an f64 round trip.
fn render(node: &Node) -> String {
    match &node.value {
        Value::Scalar(s) => match s.kind {
            ScalarKind::String => serde_json::to_string(&s.text).expect("string serialization"),
            ScalarKind::Null => "null".into(),
            ScalarKind::Boolean(value) => value.to_string(),
            ScalarKind::Integer(value) => value.to_string(),
            ScalarKind::Float => s.text.clone(),
        },
        Value::Sequence(items) => format!(
            "[{}]",
            items.iter().map(render).collect::<Vec<_>>().join(", ")
        ),
        Value::Mapping(items) => format!(
            "{{{}}}",
            items
                .iter()
                .map(|(k, v)| format!("{}: {}", render(k), render(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
/// Returns an atomic plan only; the core checks existing destinations and writes.
pub fn eject(catalog: &Catalog, name: &str, version: Option<u64>) -> Result<Vec<File>, PackError> {
    let pack = catalog.get(name, version)?;
    let resolution = crate::resolver::resolve(
        &catalog.descriptors(),
        &[pack.descriptor.id.reference()],
        &BTreeMap::new(),
    )
    .map_err(|e| PackError::new(e.code, e.message))?;
    let mut result = BTreeMap::new();
    for id in resolution.resources {
        let pack = catalog.get(&id.name, Some(id.version))?;
        for doc in &pack.documents {
            let kind = field(&doc.node, "kind")
                .and_then(scalar_text)
                .ok_or_else(|| PackError::new("PLG-3105", "missing kind"))?;
            let name = field(&doc.node, "metadata")
                .and_then(|m| field(m, "name"))
                .and_then(scalar_text)
                .ok_or_else(|| PackError::new("PLG-3105", "missing resource name"))?;
            let from = format!("# from: {}\n", id.reference());
            let (path, content) = if name == "pack-defaults" {
                let (target, header, content) = match kind {
                    "Project" => (
                        "project",
                        "merge these keys into the spec of plugness.yaml; this file is not read by the loader",
                        render(&doc.node),
                    ),
                    "Blueprint" => (
                        "blueprint",
                        "merge these keys into the spec of each Blueprint that should have them; this file is not read by the loader",
                        render(
                            field(&doc.node, "spec")
                                .ok_or_else(|| PackError::new("PLG-3105", "missing spec"))?,
                        ),
                    ),
                    _ => return Err(PackError::new("PLG-3108", "invalid pack fragment kind")),
                };
                (
                    format!(
                        ".plugness/ejected/{}@{}/{target}-defaults.yaml",
                        id.name, id.version
                    ),
                    format!("{from}# {header}\n{content}\n"),
                )
            } else {
                let safe = filename(name);
                let path = if kind == "Extension" {
                    format!("plugness_ext/{safe}/extension.yaml")
                } else {
                    format!(
                        ".plugness/{}/{safe}.yaml",
                        folder(kind).ok_or_else(|| PackError::new(
                            "PLG-3114",
                            "resource kind cannot be ejected"
                        ))?
                    )
                };
                (path, format!("{from}{}\n", render(&doc.node)))
            };
            if result
                .insert(
                    path.clone(),
                    File {
                        path: path.clone(),
                        content,
                    },
                )
                .is_some()
            {
                return Err(PackError::new(
                    "PLG-3115",
                    format!("multiple pack resources target {path}; merge before eject"),
                ));
            }
        }
    }
    Ok(result.into_values().collect())
}

pub fn project_name(root_name: &str) -> String {
    let base = root_name
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("");
    let normalized: String = base
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name: String = normalized.trim_matches('-').chars().take(64).collect();
    if name.is_empty() {
        "my-app".into()
    } else {
        name
    }
}
pub fn init(preset: &str, root_name: &str) -> Result<Vec<File>, PackError> {
    let prefix = format!("{preset}/");
    let mut files = Vec::new();
    for (path, content) in crate::PRESET_FILES {
        let Some(path) = path.strip_prefix(&prefix) else {
            continue;
        };
        let mut content = content.to_string();
        if path == "plugness.yaml" {
            let node = crate::catalog::parse_one(&content)?;
            if field(&node, "kind").and_then(scalar_text) != Some("Project") {
                return Err(PackError::new("PLG-3107", "preset entry is not Project"));
            }
            let name = field(&node, "metadata")
                .and_then(|m| field(m, "name"))
                .ok_or_else(|| PackError::new("PLG-3105", "missing preset Project name"))?;
            if scalar_text(name) != Some("my-app") || name.style != iac_syntax::Style::Plain {
                return Err(PackError::new(
                    "PLG-3107",
                    "unexpected preset name placeholder",
                ));
            }
            content.replace_range(
                name.position.offset..name.position.offset + 6,
                &project_name(root_name),
            );
        }
        files.push(File {
            path: path.into(),
            content,
        });
    }
    if files.is_empty() {
        return Err(PackError::new("unknown_preset", "unknown_preset"));
    }
    files.sort_by(|a, b| iac_loader::utf16_cmp(&a.path, &b.path));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yf_pck_16_17_released_listing_and_exact_show() {
        let catalog = crate::bundled();
        let entries = list(catalog);
        assert_eq!(entries.len(), 6);
        assert!(
            entries
                .windows(2)
                .all(|w| (&w[0].name, w[0].version) < (&w[1].name, w[1].version))
        );
        for entry in entries {
            let shown = show(catalog, &entry.name, None).unwrap();
            let pack = catalog.get(&entry.name, Some(entry.version)).unwrap();
            assert_eq!(shown.files, pack.files);
            assert_eq!(shown.content_sha256, entry.content_sha256);
            assert!(shown.files.iter().any(|f| f.path == "pack.meta.yaml"));
        }
        assert_eq!(
            show(catalog, "starter", Some(99)).unwrap_err().code,
            "unknown_pack"
        );
        let mut future = catalog.clone();
        let old = show(&future, "starter", Some(1)).unwrap();
        let mut newer = future.get("starter", Some(1)).unwrap().clone();
        newer.descriptor.id.version = 2;
        newer.descriptor.content_sha256 = "a".repeat(64);
        future.packs.push(newer);
        assert_eq!(show(&future, "starter", Some(1)).unwrap(), old);
        assert_eq!(
            show(&future, "starter", None).unwrap().content_sha256,
            "a".repeat(64)
        );
    }
    #[test]
    fn yf_pck_18_eject_dependencies_and_snippet_shapes() {
        let catalog = crate::bundled();
        let files = eject(catalog, "reviewer", None).unwrap();
        assert!(
            files
                .iter()
                .any(|f| f.path == ".plugness/policies/readonly-policy.yaml")
        );
        let snippet = files
            .iter()
            .find(|f| f.path == ".plugness/ejected/readonly@1/blueprint-defaults.yaml")
            .unwrap();
        assert!(
            snippet
                .content
                .starts_with("# from: plugness:pack/readonly@1\n")
        );
        let parsed = crate::catalog::parse_one(&snippet.content).unwrap();
        assert!(field(&parsed, "apiVersion").is_none());
        assert!(field(&parsed, "policy").is_some());
        let starter = eject(catalog, "starter", None).unwrap();
        let snippet = starter
            .iter()
            .find(|f| f.path.ends_with("project-defaults.yaml"))
            .unwrap();
        assert_eq!(
            field(
                &crate::catalog::parse_one(&snippet.content).unwrap(),
                "kind"
            )
            .and_then(scalar_text),
            Some("Project")
        );
        for file in files {
            assert!(
                iac_syntax::parse(file.content.as_bytes()).is_valid(),
                "{}",
                file.path
            );
        }
        for (name, expected) in [
            ("con", "_con"),
            ("com1", "_com1"),
            ("lpt9", "_lpt9"),
            ("com0", "com0"),
            ("console", "console"),
        ] {
            assert_eq!(filename(name), expected);
        }
        let mut collision = catalog.clone();
        let policy = collision
            .get("readonly", None)
            .unwrap()
            .documents
            .iter()
            .find(|d| field(&d.node, "kind").and_then(scalar_text) == Some("Policy"))
            .unwrap()
            .clone();
        collision
            .packs
            .iter_mut()
            .find(|p| p.descriptor.id.name == "reviewer")
            .unwrap()
            .documents
            .push(policy);
        assert_eq!(
            eject(&collision, "reviewer", None).unwrap_err().code,
            "PLG-3115"
        );
    }
    #[test]
    fn yf_pck_15_presets_return_no_lock_and_safe_project_name() {
        for preset in [
            "starter",
            "readonly",
            "code-worker",
            "reviewer",
            "net-closed",
            "shield-basic",
            "multi-agent",
        ] {
            let files = init(preset, "C:\\Work\\My App!").unwrap();
            assert_eq!(files.len(), 2);
            assert!(files.iter().all(|f| !f.path.ends_with("packs.lock")));
            let total: usize = files.iter().map(|f| f.content.lines().count()).sum();
            assert!(total <= if preset == "multi-agent" { 50 } else { 20 });
            let project = files.iter().find(|f| f.path == "plugness.yaml").unwrap();
            let node = crate::catalog::parse_one(&project.content).unwrap();
            assert_eq!(
                field(&node, "metadata")
                    .and_then(|m| field(m, "name"))
                    .and_then(scalar_text),
                Some("my-app")
            );
        }
        // A task preset sets up a whole workflow, so the size limits above do not apply.
        for preset in [
            "paper-writing",
            "market-research",
            "bug-fix",
            "data-analysis",
            "translation",
            "customer-support",
        ] {
            let files = init(preset, "C:\\Work\\My Project").unwrap();
            for kind in ["blueprints", "briefs", "checks", "policies", "shields"] {
                let folder = format!(".plugness/{kind}/");
                assert!(files.iter().any(|f| f.path.starts_with(&folder)), "{preset} {kind}");
            }
            assert!(files.iter().all(|f| !f.path.ends_with("packs.lock")));
            let project = files.iter().find(|f| f.path == "plugness.yaml").unwrap();
            assert!(project.content.contains("name: my-project"));
        }
        assert_eq!(project_name(" /한글/!!!/ "), "my-app");
        assert_eq!(project_name("9_Test"), "9-test");
        assert_eq!(project_name(&"A".repeat(65)), "a".repeat(64));
        assert_eq!(init("../starter", "x").unwrap_err().code, "unknown_preset");
        let files = init("starter", "custom").unwrap();
        assert!(
            files
                .iter()
                .find(|f| f.path == "plugness.yaml")
                .unwrap()
                .content
                .contains("name: custom")
        );
    }
}
