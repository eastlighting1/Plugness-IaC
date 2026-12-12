//! Pure, deterministic resolution of bundled pack dependencies.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackId {
    pub name: String,
    pub version: u64,
}
impl PackId {
    pub fn reference(&self) -> String {
        format!("plugness:pack/{}@{}", self.name, self.version)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Project,
    Any,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackDescriptor {
    pub id: PackId,
    pub scope: Scope,
    pub uses: Vec<String>,
    pub content_sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackInput {
    pub path: String,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    /// Project defaults and Blueprint defaults applied project-wide, in order.
    pub project: Vec<PackId>,
    /// Additional Blueprint defaults; excludes packs already applied project-wide.
    pub blueprints: BTreeMap<String, Vec<PackId>>,
    /// Pack resource documents enter the project exactly once, in application order.
    pub resources: Vec<PackId>,
    pub inputs: Vec<PackInput>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolveError {
    pub code: &'static str,
    pub message: String,
}
fn error(code: &'static str, message: impl Into<String>) -> ResolveError {
    ResolveError {
        code,
        message: message.into(),
    }
}

pub fn parse_reference(text: &str) -> Result<PackId, ResolveError> {
    let Some(rest) = text.strip_prefix("plugness:pack/") else {
        return Err(if text.contains(':') {
            error(
                "PLG-1401",
                format!("remote import \"{text}\" is not allowed"),
            )
        } else {
            error("PLG-3107", format!("malformed pack reference \"{text}\""))
        });
    };
    let Some((name, version)) = rest.split_once('@') else {
        return Err(error(
            "PLG-1101",
            format!("pack reference \"{text}\" has no version"),
        ));
    };
    let valid_name = !name.is_empty()
        && name.len() <= 64
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let valid_version = !version.is_empty()
        && !version.starts_with('0')
        && version.bytes().all(|b| b.is_ascii_digit());
    if !valid_name || !valid_version {
        return Err(error(
            "PLG-3107",
            format!("malformed pack reference \"{text}\""),
        ));
    }
    let version = version
        .parse()
        .map_err(|_| error("PLG-3107", "pack version exceeds supported integer range"))?;
    Ok(PackId {
        name: name.into(),
        version,
    })
}

fn parse_list(values: &[String]) -> Result<Vec<PackId>, ResolveError> {
    let mut seen = BTreeSet::new();
    values
        .iter()
        .map(|value| {
            let id = parse_reference(value)?;
            if !seen.insert(id.clone()) {
                return Err(error(
                    "PLG-3107",
                    format!("duplicate pack reference \"{value}\""),
                ));
            }
            Ok(id)
        })
        .collect()
}

struct Walker<'a> {
    catalog: BTreeMap<PackId, &'a PackDescriptor>,
    versions: BTreeMap<String, u64>,
    resources: Vec<PackId>,
    resources_seen: BTreeSet<PackId>,
}
impl Walker<'_> {
    fn visit(
        &mut self,
        id: &PackId,
        blueprint: bool,
        path: &mut Vec<PackId>,
        heights: &mut BTreeMap<PackId, usize>,
        excluded: &BTreeSet<PackId>,
        order: &mut Vec<PackId>,
    ) -> Result<usize, ResolveError> {
        if let Some(start) = path.iter().position(|v| v == id) {
            let chain = path[start..]
                .iter()
                .chain(std::iter::once(id))
                .map(|v| format!("{}@{}", v.name, v.version))
                .collect::<Vec<_>>()
                .join(" -> ");
            return Err(error("PLG-1003", format!("reference cycle: {chain}")));
        }
        if path.len() >= 8 {
            return Err(error("PLG-2006", "pack_depth exceeds 8"));
        }
        let Some(pack) = self.catalog.get(id).copied() else {
            let available = self
                .catalog
                .keys()
                .filter(|v| v.name == id.name)
                .map(|v| v.version.to_string())
                .collect::<Vec<_>>();
            return Err(if available.is_empty() {
                error("PLG-1102", format!("unknown pack \"{}\"", id.name))
            } else {
                error(
                    "PLG-1103",
                    format!(
                        "pack \"{}\" has no version {}; available: {}",
                        id.name,
                        id.version,
                        available.join(", ")
                    ),
                )
            });
        };
        if blueprint && pack.scope == Scope::Project {
            return Err(error(
                "PLG-3114",
                format!(
                    "spec.use is not allowed here: pack {} has scope project",
                    id.name
                ),
            ));
        }
        if let Some(previous) = self.versions.insert(id.name.clone(), id.version) {
            if previous != id.version {
                return Err(error(
                    "PLG-3115",
                    format!(
                        "spec.use: pack {} requested in versions {previous} and {}",
                        id.name, id.version
                    ),
                ));
            }
        }
        // Memoized subtree height preserves depth checking on a longer second path.
        if let Some(height) = heights.get(id) {
            if path.len() + height > 8 {
                return Err(error("PLG-2006", "pack_depth exceeds 8"));
            }
            return Ok(*height);
        }
        path.push(id.clone());
        let mut height = 1;
        for dependency in parse_list(&pack.uses)? {
            height =
                height.max(1 + self.visit(&dependency, blueprint, path, heights, excluded, order)?);
        }
        path.pop();
        heights.insert(id.clone(), height);
        if !excluded.contains(id) {
            order.push(id.clone());
        }
        if self.resources_seen.insert(id.clone()) {
            self.resources.push(id.clone());
        }
        Ok(height)
    }
    fn expand(
        &mut self,
        values: &[String],
        blueprint: bool,
        excluded: &BTreeSet<PackId>,
    ) -> Result<Vec<PackId>, ResolveError> {
        let mut order = Vec::new();
        let mut heights = BTreeMap::new();
        for id in parse_list(values)? {
            self.visit(
                &id,
                blueprint,
                &mut Vec::new(),
                &mut heights,
                excluded,
                &mut order,
            )?;
        }
        Ok(order)
    }
}

pub fn resolve(
    catalog: &[PackDescriptor],
    project: &[String],
    blueprints: &BTreeMap<String, Vec<String>>,
) -> Result<Resolution, ResolveError> {
    let mut index = BTreeMap::new();
    for pack in catalog {
        if index.insert(pack.id.clone(), pack).is_some() {
            return Err(error("PLG-3107", "duplicate pack identity in catalog"));
        }
    }
    let mut walker = Walker {
        catalog: index,
        versions: BTreeMap::new(),
        resources: Vec::new(),
        resources_seen: BTreeSet::new(),
    };
    let project = walker.expand(project, false, &BTreeSet::new())?;
    let excluded = project.iter().cloned().collect();
    let mut expanded = BTreeMap::new();
    for (name, values) in blueprints {
        expanded.insert(name.clone(), walker.expand(values, true, &excluded)?);
    }
    let mut inputs = walker
        .resources
        .iter()
        .map(|id| PackInput {
            path: id.reference(),
            sha256: walker.catalog[id].content_sha256.clone(),
        })
        .collect::<Vec<_>>();
    // References are ASCII, so byte and UTF-16 ordering agree.
    inputs.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Resolution {
        project,
        blueprints: expanded,
        resources: walker.resources,
        inputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn refs(names: &[&str]) -> Vec<String> {
        names
            .iter()
            .map(|n| format!("plugness:pack/{n}@1"))
            .collect()
    }
    fn pack(name: &str, deps: &[&str]) -> PackDescriptor {
        PackDescriptor {
            id: PackId {
                name: name.into(),
                version: 1,
            },
            scope: Scope::Any,
            uses: refs(deps),
            content_sha256: "a".repeat(64),
        }
    }
    fn names(ids: &[PackId]) -> Vec<&str> {
        ids.iter().map(|id| id.name.as_str()).collect()
    }
    #[test]
    fn yf_pck_07_reference_error_classes_and_boundaries() {
        for (text, code) in [
            ("plugness:pack/starter", "PLG-1101"),
            ("https://x/p@1", "PLG-1401"),
            ("file:a", "PLG-1401"),
            ("plugness:other/a@1", "PLG-1401"),
            ("plugness:pack/a@latest", "PLG-3107"),
            ("plugness:pack/a@0", "PLG-3107"),
            ("plugness:pack/a@01", "PLG-3107"),
            ("plugness:pack/-a@1", "PLG-3107"),
            ("plugness:pack/A@1", "PLG-3107"),
            ("plugness:pack/a@18446744073709551616", "PLG-3107"),
        ] {
            assert_eq!(parse_reference(text).unwrap_err().code, code, "{text}");
        }
        assert!(parse_reference(&format!("plugness:pack/{}@1", "a".repeat(64))).is_ok());
        assert!(parse_reference(&format!("plugness:pack/{}@1", "a".repeat(65))).is_err());
        assert_eq!(parse_list(&refs(&["a", "a"])).unwrap_err().code, "PLG-3107");
        let mut p = pack("a", &[]);
        p.id.version = 3;
        let catalog = [pack("a", &[]), p];
        assert_eq!(
            resolve(&catalog, &refs(&["b"]), &BTreeMap::new())
                .unwrap_err()
                .code,
            "PLG-1102"
        );
        let err = resolve(&catalog, &["plugness:pack/a@2".into()], &BTreeMap::new()).unwrap_err();
        assert_eq!(err.code, "PLG-1103");
        assert!(err.message.ends_with("1, 3"));
    }
    #[test]
    fn yf_pck_09_12_dependency_order_independent_blueprints_and_inputs() {
        let catalog = [
            pack("readonly", &[]),
            pack("reviewer", &["readonly"]),
            pack("z", &[]),
        ];
        let bp = BTreeMap::from([
            ("b".into(), refs(&["reviewer"])),
            ("a".into(), refs(&["readonly"])),
        ]);
        let got = resolve(&catalog, &refs(&["z"]), &bp).unwrap();
        assert_eq!(names(&got.project), ["z"]);
        assert_eq!(names(&got.blueprints["b"]), ["readonly", "reviewer"]);
        assert_eq!(names(&got.resources), ["z", "readonly", "reviewer"]);
        assert_eq!(
            got.inputs
                .iter()
                .map(|i| i.path.as_str())
                .collect::<Vec<_>>(),
            [
                "plugness:pack/readonly@1",
                "plugness:pack/reviewer@1",
                "plugness:pack/z@1"
            ]
        );
        let got = resolve(&catalog, &refs(&["readonly"]), &bp).unwrap();
        assert!(got.blueprints["a"].is_empty());
        assert_eq!(names(&got.blueprints["b"]), ["reviewer"]);
    }
    #[test]
    fn yf_pck_08_transitive_scope_is_checked_even_for_project_applied_pack() {
        let mut root = pack("starter", &[]);
        root.scope = Scope::Project;
        let catalog = [root, pack("child", &["starter"])];
        let bp = BTreeMap::from([("a".into(), refs(&["child"]))]);
        assert_eq!(
            resolve(&catalog, &refs(&["starter"]), &bp)
                .unwrap_err()
                .code,
            "PLG-3114"
        );
    }
    #[test]
    fn yf_pck_10_cycles_depth_and_global_version_conflicts() {
        let cycle = [pack("a", &["b"]), pack("b", &["a"])];
        let err = resolve(&cycle, &refs(&["a"]), &BTreeMap::new()).unwrap_err();
        assert_eq!(err.code, "PLG-1003");
        assert!(err.message.contains("a@1 -> b@1 -> a@1"));
        let mut chain = (0..9)
            .map(|n| pack(&format!("p{n}"), &[]))
            .collect::<Vec<_>>();
        for (n, p) in chain.iter_mut().enumerate().take(8) {
            p.uses = refs(&[&format!("p{}", n + 1)]);
        }
        assert!(resolve(&chain, &refs(&["p1"]), &BTreeMap::new()).is_ok());
        assert_eq!(
            resolve(&chain, &refs(&["p0"]), &BTreeMap::new())
                .unwrap_err()
                .code,
            "PLG-2006"
        );
        // First memoize a short path; the longer path must still exceed the limit.
        assert_eq!(
            resolve(&chain, &refs(&["p7", "p0"]), &BTreeMap::new())
                .unwrap_err()
                .code,
            "PLG-2006"
        );
        let mut second = pack("a", &[]);
        second.id.version = 2;
        let bp = BTreeMap::from([("b".into(), vec!["plugness:pack/a@2".into()])]);
        assert_eq!(
            resolve(&[pack("a", &[]), second], &refs(&["a"]), &bp)
                .unwrap_err()
                .code,
            "PLG-3115"
        );
    }
}
