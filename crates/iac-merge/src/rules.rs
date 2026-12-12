//! Stage4c typed rule writes. The syntax compiler is supplied by WBS4.6.
use crate::{
    kernel::{MergeError, Origin, Tracked},
    origins,
};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Debug)]
pub struct RuleWrite {
    pub kind: String,
    pub name: String,
    pub path: String,
    pub value: Value,
    pub origin: Origin,
}
fn flatten(write: &RuleWrite, out: &mut Vec<RuleWrite>) -> Result<(), MergeError> {
    if !(write.kind == "Check" && origins::under(&write.path, "spec.schema")) {
        if let Some(map) = write.value.as_object() {
            for (key, value) in map {
                let mut child = write.clone();
                let escaped =
                    plugness_ir::key_path::render(&[plugness_ir::key_path::Segment::Key(
                        key.clone(),
                    )])
                    .map_err(|_| MergeError {
                        code: "PLG-3104",
                        key_path: write.path.clone(),
                        message: "invalid rule map key".into(),
                        origins: vec![write.origin.clone()],
                    })?;
                child.path = format!("{}.{escaped}", write.path);
                child.value = value.clone();
                flatten(&child, out)?;
            }
            return Ok(());
        }
    }
    out.push(write.clone());
    Ok(())
}
pub fn apply(
    resources: &mut BTreeMap<(String, String), Tracked>,
    writes: &[RuleWrite],
) -> Result<(), MergeError> {
    let mut next = resources.clone();
    let mut applied: BTreeMap<(String, String, String), (Value, Origin)> = BTreeMap::new();
    let mut leaves = Vec::new();
    for write in writes {
        flatten(write, &mut leaves)?;
    }
    for write in &leaves {
        let fail = |code, message: &str, previous: Option<Origin>| MergeError {
            code,
            key_path: write.path.clone(),
            message: message.into(),
            origins: previous
                .into_iter()
                .chain(std::iter::once(write.origin.clone()))
                .collect(),
        };
        let parts = plugness_ir::key_path::parse(&write.path)
            .map_err(|_| fail("PLG-3104", "invalid rule target path", None))?;
        if parts.len() < 2 || parts[0] != plugness_ir::key_path::Segment::Key("spec".into()) {
            return Err(fail("PLG-3104", "rule target must be spec field", None));
        }
        if matches!(&parts[1],plugness_ir::key_path::Segment::Key(k) if ["use","include"].contains(&k.as_str())||k=="limits"&&matches!(write.kind.as_str(),"Project"|"Blueprint")||k=="rules"&&matches!(write.kind.as_str(),"Project"|"Blueprint"))
        {
            return Err(fail("PLG-3114", "rule targets restricted field", None));
        }
        let id = (write.kind.clone(), write.name.clone());
        let tracked = next
            .get_mut(&id)
            .ok_or_else(|| fail("PLG-4001", "rule target absent", None))?;
        let mut target = &mut tracked.value;
        for segment in &parts[1..parts.len() - 1] {
            let plugness_ir::key_path::Segment::Key(key) = segment else {
                return Err(fail("PLG-3104", "rule writes require map path", None));
            };
            let map = target
                .as_object_mut()
                .ok_or_else(|| fail("PLG-5001", "rule path crosses non-map", None))?;
            target = map
                .entry(key)
                .or_insert_with(|| Value::Object(Default::default()));
        }
        let plugness_ir::key_path::Segment::Key(key) = parts.last().unwrap() else {
            return Err(fail("PLG-3104", "rule target must be field", None));
        };
        let map = target
            .as_object_mut()
            .ok_or_else(|| fail("PLG-5001", "rule target parent is not map", None))?;
        let written_id = (write.kind.clone(), write.name.clone(), write.path.clone());
        if let Some((previous, origin)) = applied.get(&written_id) {
            if previous != &write.value {
                return Err(fail(
                    "PLG-5003",
                    "conflicting rule writes",
                    Some(origin.clone()),
                ));
            }
        }
        if let Some(previous) = map.get(key) {
            if previous != &write.value {
                let explicit = origins::lookup(&tracked.origins, &write.path)
                    .filter(|o| matches!(o.layer.as_str(), "project" | "blueprint"))
                    .or_else(|| {
                        tracked
                            .origins
                            .iter()
                            .find(|(path, o)| {
                                origins::under(path, &write.path)
                                    && matches!(o.layer.as_str(), "project" | "blueprint")
                            })
                            .map(|(_, o)| o)
                    });
                if let Some(origin) = explicit {
                    return Err(fail(
                        "PLG-5003",
                        "rule conflicts with explicit contribution",
                        Some(origin.clone()),
                    ));
                }
            }
        }
        map.insert(key.clone(), write.value.clone());
        tracked
            .origins
            .retain(|p, _| !origins::under(p, &write.path));
        tracked
            .origins
            .insert(write.path.clone(), write.origin.clone());
        applied.insert(written_id, (write.value.clone(), write.origin.clone()));
    }
    *resources = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn origin(layer: &str, path: &str) -> Origin {
        Origin {
            layer: layer.into(),
            source: if layer == "pack" {
                "plugness:pack/x@1".into()
            } else {
                ".plugness/blueprints/a.yaml".into()
            },
            key_path: Some(path.into()),
            line: None,
            column: None,
        }
    }
    fn fixture() -> BTreeMap<(String, String), Tracked> {
        BTreeMap::from([(
            ("Blueprint".into(), "a".into()),
            Tracked {
                value: json!({"web":"off","instructions":"hi","fence":{"fs":"read_only"}}),
                origins: BTreeMap::from([
                    ("spec.web".into(), origin("pack", "spec.web")),
                    (
                        "spec.instructions".into(),
                        origin("blueprint", "spec.instructions"),
                    ),
                    ("spec.fence.fs".into(), origin("blueprint", "spec.fence.fs")),
                ]),
            },
        )])
    }
    fn write(path: &str, value: Value) -> RuleWrite {
        RuleWrite {
            kind: "Blueprint".into(),
            name: "a".into(),
            path: path.into(),
            value,
            origin: origin("blueprint", "rules[0].apply.guardrails.web"),
        }
    }
    #[test]
    fn yf_mrg_16_rules_override_pack_but_conflict_with_explicit_and_other_rules() {
        let mut r = fixture();
        apply(&mut r, &[write("spec.web", json!("on"))]).unwrap();
        assert_eq!(r[&("Blueprint".into(), "a".into())].value["web"], "on");
        let mut r = fixture();
        let before = r.clone();
        let e = apply(
            &mut r,
            &[
                write("spec.web", json!("on")),
                write("spec.instructions", json!("different")),
            ],
        )
        .unwrap_err();
        assert_eq!(e.code, "PLG-5003");
        assert_eq!(r, before);
        assert_eq!(e.origins.len(), 2);
        assert_eq!(
            apply(
                &mut r,
                &[
                    write("spec.web", json!("on")),
                    write("spec.web", json!("off"))
                ]
            )
            .unwrap_err()
            .code,
            "PLG-5003"
        );
        assert_eq!(
            apply(&mut r, &[write("spec.fence", json!({"fs":"workcell"}))])
                .unwrap_err()
                .code,
            "PLG-5003"
        );
        apply(&mut r, &[write("spec.instructions", json!("hi"))]).unwrap();
    }
    #[test]
    fn yf_mrg_01_16_run_follows_rule_writes() {
        let mut r = fixture();
        apply(&mut r, &[write("spec.web", json!("on"))]).unwrap();
        crate::run::apply(&mut r, Some("a"), &["spec.web=off".into()]).unwrap();
        let t = &r[&("Blueprint".into(), "a".into())];
        assert_eq!(t.value["web"], "off");
        assert_eq!(t.origins["spec.web"].layer, "run");
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn yf_mrg_16_equal_explicit_leaf_allows_other_rule_map_keys() {
        let o = Origin {
            layer: "blueprint".into(),
            source: "a.yaml".into(),
            key_path: None,
            line: Some(1),
            column: Some(1),
        };
        let mut resources = BTreeMap::from([(
            ("Blueprint".into(), "a".into()),
            Tracked {
                value: json!({"fence":{"fs":"read_only"}}),
                origins: BTreeMap::from([("spec.fence.fs".into(), o.clone())]),
            },
        )]);
        apply(
            &mut resources,
            &[RuleWrite {
                kind: "Blueprint".into(),
                name: "a".into(),
                path: "spec.fence".into(),
                value: json!({"fs":"read_only","net":"off"}),
                origin: o,
            }],
        )
        .unwrap();
        let before = resources.clone();
        apply(
            &mut resources,
            &[RuleWrite {
                kind: "Blueprint".into(),
                name: "a".into(),
                path: "spec.fence".into(),
                value: json!({}),
                origin: Origin {
                    layer: "blueprint".into(),
                    source: "rules.yaml".into(),
                    key_path: Some("rules[0].apply".into()),
                    line: None,
                    column: None,
                },
            }],
        )
        .unwrap();
        assert_eq!(resources, before);
        assert_eq!(
            resources[&("Blueprint".into(), "a".into())].value["fence"],
            json!({"fs":"read_only","net":"off"})
        );
    }
}
