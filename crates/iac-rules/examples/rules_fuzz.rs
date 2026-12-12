//! Deterministic rules/compiler and merge-stage campaign; no runtime filesystem access.
use iac_merge::{
    PendingRules,
    kernel::{Origin, Tracked},
};
use iac_model::{Layer, SourceDocument};
use iac_rules::{Resources, compile};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
fn random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
fn tracked(value: Value, layer: &str) -> Tracked {
    Tracked {
        value,
        origins: BTreeMap::from([(
            "spec".into(),
            Origin {
                layer: layer.into(),
                source: if layer == "pack" {
                    "plugness:pack/fuzz@1".into()
                } else {
                    "blueprints/coder.yaml".into()
                },
                key_path: Some("spec".into()),
                line: Some(4),
                column: Some(3),
            },
        )]),
    }
}
fn resources() -> Resources {
    BTreeMap::from([
        (
            ("Blueprint".into(), "coder".into()),
            tracked(
                json!({"tools":["Read"],"instructions":"Work","handle":"coder@default"}),
                "pack",
            ),
        ),
        (
            ("Watch".into(), "watch".into()),
            tracked(json!({"alarms":[]}), "project"),
        ),
        (
            ("Budget".into(), "budget".into()),
            tracked(json!({}), "project"),
        ),
        (
            ("Check".into(), "check".into()),
            tracked(
                json!({"schema":{"type":"object","properties":{"":{"type":"string"}},"required":["old"]}}),
                "project",
            ),
        ),
    ])
}
fn document(kind: &str, name: &str, spec: Value) -> iac_syntax::Node {
    let parsed = iac_syntax::parse(
        json!({"apiVersion":"plugness/v1alpha1","kind":kind,"metadata":{"name":name},"spec":spec})
            .to_string()
            .as_bytes(),
    );
    assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
    parsed.documents.into_iter().next().unwrap()
}
fn pending(owner: &str, rules: Value) -> PendingRules {
    PendingRules {
        source: SourceDocument {
            file: if owner == "Project" {
                "plugness.yaml".into()
            } else {
                ".plugness/blueprints/coder.yaml".into()
            },
            node: document(
                owner,
                if owner == "Project" { "app" } else { "coder" },
                json!({"rules":rules}),
            ),
            layer: Layer::Project,
        },
        rules,
    }
}
fn rule(id: &str, when: &str, apply: Value) -> Value {
    json!({"id":id,"when":when,"apply":apply})
}
fn run_family(family: u64, state: &mut u64) -> (bool, bool) {
    let mut base = resources();
    let n = random(state) % 17;
    let mut expect_error = false;
    let rules = match family {
        0 => {
            let tools: Vec<_> = (0..n)
                .map(|_| json!(["Read", "Grep", "Glob", "Gr*"][random(state) as usize % 4]))
                .collect();
            json!([rule(
                "tools",
                "before_assignment",
                json!({"tools":{"references":tools}})
            )])
        }
        1 => json!([rule(
            "protect",
            "before_assignment",
            json!({"guardrails":{"file_access":"read_only","enforcement":"required"},"output":{"required_fields":["z","a",format!("field{n}")]}})
        )]),
        2 => json!([rule(
            "brief",
            "before_assignment",
            json!({"context":{"references":[format!("file://docs/{n}.md"),"file://docs/shared.md"]}})
        )]),
        3 => json!([rule(
            "policy",
            "before_tool",
            json!({"policy":{"rules":[{"id":"d","tool":"Write","decide":"deny"},{"id":"a","tool":"Read","decide":"allow"},{"id":"q","tool":"Bash","decide":"ask"}]}})
        )]),
        4 => json!([
            rule(
                "input",
                "on_input",
                json!({"shield":{"input":{"patterns":[{"id":format!("secret{n}"),"regex":"secret","action":"block"}]}}})
            ),
            rule(
                "output",
                "after_tool",
                json!({"shield":{"output":{"pii":{"patterns":[{"id":"pii","regex":"key","label":"key"}]}}}})
            )
        ]),
        5 => json!([
            rule(
                "watch",
                "on_period",
                json!({"watch":{"alarms":[{"id":format!("alarm{n}"),"metric":"tokens_input","op":"gt","threshold":n}]}})
            ),
            rule(
                "budget",
                "before_turn",
                json!({"budget":{"reference":"budget"}})
            )
        ]),
        6 => {
            expect_error = true;
            json!([
                rule("a", "before_tool", json!({"guardrails":{"web":"on"}})),
                rule("z", "before_tool", json!({"guardrails":{"web":"off"}}))
            ])
        }
        7 => {
            expect_error = true;
            let mut r = rule(
                "invalid",
                "before_assignment",
                json!({"tools":{"references":["Read"]}}),
            );
            match n % 6 {
                0 => r["target"] = json!({"blueprint":"missing"}),
                1 => r["when"] = json!("before_turn"),
                2 => r["id"] = json!("x".repeat(41)),
                3 => r["if"] = json!("tool == Bash"),
                4 => r["on_unavailable"] = json!("skip"),
                _ => r["target"] = json!({"role":"missing_role"}),
            };
            json!([r])
        }
        8 => {
            base.get_mut(&("Blueprint".into(), "coder".into()))
                .unwrap()
                .value["check"] = json!("check");
            json!([rule(
                "schema",
                "on_complete",
                json!({"output":{"required_fields":["z","a","old",format!("f{n}")]}})
            )])
        }
        9 => {
            let a = rule(
                "append",
                "before_assignment",
                json!({"tools":{"references":{"$prepend":["Grep"],"$append":["Read","Glob"]}}}),
            );
            json!({"$prepend":[a]})
        }
        10 => {
            let a = rule(
                "duplicate",
                "before_assignment",
                json!({"tools":{"references":["Read"]}}),
            );
            expect_error = true;
            json!([a.clone(), a])
        }
        _ => json!([rule(
            "online",
            "before_tool",
            json!({"guardrails":{"web":"on"}})
        )]),
    };
    let p = pending("Blueprint", rules.clone());
    let result = compile(&base, std::slice::from_ref(&p));
    let replay = compile(&base, std::slice::from_ref(&p));
    assert_eq!(
        format!("{result:?}"),
        format!("{replay:?}"),
        "nondeterministic family{family}"
    );
    assert_eq!(result.is_err(), expect_error, "family{family}: {result:?}");
    if let Ok(compiled) = &result {
        let bp = &compiled.resources[&("Blueprint".into(), "coder".into())].value;
        assert!(bp.get("class").is_none());
        assert!(bp.get("on_unavailable").is_none());
        match family {
            0 => assert!(bp["tools"].as_array().unwrap().contains(&json!("Read"))),
            1 => {
                assert_eq!(bp["requires"]["fence"], "L2");
                assert_eq!(compiled.resources[&("Policy".into(),"coder-rules-deny".into())].value["rules"].as_array().unwrap().len(),5);
            }
            2 => assert!(
                compiled
                    .resources
                    .contains_key(&("Brief".into(), "coder-brief".into()))
            ),
            3 => assert_eq!(
                bp["policy"],
                json!(["coder-rules-deny", "coder-rules-allow"])
            ),
            4 => assert!(
                compiled
                    .resources
                    .contains_key(&("Shield".into(), "coder-rules".into()))
            ),
            5 => assert_eq!(
                compiled.resources[&("Watch".into(), "watch".into())].value["alarms"][0]["blueprint"],
                "coder"
            ),
            8 => {
                let check = &compiled.resources[&("Check".into(), "check".into())];
                assert_eq!(check.value["schema"]["properties"][""]["type"], "string");
                assert!(
                    check
                        .origins
                        .keys()
                        .any(|p| p.starts_with("spec.schema.required["))
                );
            }
            _ => {}
        }
    }
    if family == 11 {
        let project = document(
            "Project",
            "app",
            json!({"domains":["default"],"classes":{"standard":{"model":"sonnet","effort":"medium","max_turns":40}}}),
        );
        let bp = document(
            "Blueprint",
            "coder",
            json!({"tools":["Read"],"instructions":"Work","rules":rules}),
        );
        let loaded = iac_loader::LoadedProject {
            documents: vec![
                iac_loader::LoadedDocument {
                    path: "plugness.yaml".into(),
                    document_index: 0,
                    node: project,
                },
                iac_loader::LoadedDocument {
                    path: ".plugness/blueprints/coder.yaml".into(),
                    document_index: 0,
                    node: bp,
                },
            ],
            packs_lock: None,
            inputs: Vec::new(),
            read_order: Vec::new(),
        };
        let prepared = iac_packs::prepare::prepare(iac_packs::bundled(), &loaded).unwrap();
        let out = iac_merge::resolve(
            &prepared,
            iac_packs::bundled(),
            Some("coder"),
            &["spec.web=off".into()],
            Some(&iac_rules::Compiler),
        )
        .unwrap();
        let bp = out
            .resources
            .iter()
            .find(|r| r.kind == "Blueprint")
            .unwrap();
        assert_eq!(bp.spec["web"], "off");
        assert_eq!(bp.origins["spec.web"].layer, "run");
    }
    (result.is_ok(), family == 11)
}
fn main() {
    let seconds = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "60".into())
        .parse::<u64>()
        .expect("seconds");
    assert!(seconds > 0);
    let started = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let watch = active.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let time = watch.load(Ordering::SeqCst);
            if time != 0 && started.elapsed().as_millis() as u64 + 1 >= time + 5000 {
                eprintln!("rules input watchdog exceeded5seconds");
                std::process::exit(124)
            }
        }
    });
    let (mut state, mut iterations, mut accepted, mut errors, mut merges) =
        (0x52554c31u64, 0u64, 0u64, 0u64, 0u64);
    let mut max_input = Duration::ZERO;
    while started.elapsed() < Duration::from_secs(seconds) {
        active.store(started.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        let began = Instant::now();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_family(iterations % 12, &mut state)
        }));
        active.store(0, Ordering::SeqCst);
        max_input = max_input.max(began.elapsed());
        let (ok, merged) = result.unwrap_or_else(|p| {
            eprintln!("panic iteration={iterations} state={state} initial_seed=0x52554c31");
            std::panic::resume_unwind(p)
        });
        assert!(began.elapsed() < Duration::from_secs(5));
        accepted += u64::from(ok);
        errors += u64::from(!ok);
        merges += u64::from(merged);
        iterations += 1;
        if iterations % 1000 == 0 {
            println!(
                "iterations={iterations} accepted={accepted} errors={errors} merge_calls={merges} elapsed_ms={} max_input_us={}",
                started.elapsed().as_millis(),
                max_input.as_micros()
            );
        }
    }
    println!(
        "iterations={iterations} accepted={accepted} errors={errors} merge_calls={merges} elapsed_ms={} max_input_us={} families=12",
        started.elapsed().as_millis(),
        max_input.as_micros()
    );
}
