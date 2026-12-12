use iac_model::{field, scalar_text};
use plugness_ir::{decision::Level, policy_set::PolicySet};
use serde_json::{Value, json};

fn resources(pack: &str) -> Vec<Value> {
    iac_packs::bundled()
        .get(pack, Some(1))
        .unwrap()
        .documents
        .iter()
        .map(|doc| {
            let kind = scalar_text(field(&doc.node, "kind").unwrap()).unwrap();
            let name =
                scalar_text(field(field(&doc.node, "metadata").unwrap(), "name").unwrap()).unwrap();
            let spec = iac_model::validation::validate_named_spec(
                kind,
                name,
                field(&doc.node, "spec").unwrap(),
                &doc.file,
                name == "pack-defaults",
            )
            .unwrap();
            json!({"kind":kind,"name":name,"spec":spec})
        })
        .collect()
}
fn spec(pack: &str, kind: &str, name: &str) -> Value {
    resources(pack)
        .into_iter()
        .find(|r| r["kind"] == kind && r["name"] == name)
        .unwrap()["spec"]
        .clone()
}

#[test]
fn yf_pck_19_27_all_bundled_resources_are_schema_valid_with_exact_inventory() {
    for (pack, expected) in [
        ("starter", vec![("Project", "pack-defaults")]),
        (
            "readonly",
            vec![
                ("Blueprint", "pack-defaults"),
                ("Policy", "readonly-policy"),
                ("Project", "pack-defaults"),
            ],
        ),
        (
            "code-worker",
            vec![
                ("Blueprint", "pack-defaults"),
                ("Policy", "code-worker-policy"),
                ("Policy", "code-worker-shell-ask"),
            ],
        ),
        (
            "reviewer",
            vec![("Blueprint", "pack-defaults"), ("Check", "review-report")],
        ),
        (
            "net-closed",
            vec![
                ("Blueprint", "pack-defaults"),
                ("Egress", "net-closed"),
                ("Project", "pack-defaults"),
            ],
        ),
        ("shield-basic", vec![("Shield", "shield-basic")]),
    ] {
        let resources = resources(pack);
        let mut got: Vec<_> = resources
            .iter()
            .map(|r| (r["kind"].as_str().unwrap(), r["name"].as_str().unwrap()))
            .collect();
        got.sort();
        assert_eq!(got, expected, "{pack}");
    }
}

#[test]
fn yf_pck_20_starter_exact_classes_and_six_operator_rule_shapes() {
    let s = spec("starter", "Project", "pack-defaults");
    assert_eq!(s["domains"], json!([{"id":"default","paths":["."]}]));
    assert_eq!(
        s["classes"],
        json!({"fast":{"model":"haiku","effort":"low","max_turns":20},"standard":{"model":"sonnet","effort":"medium","max_turns":40},"deep":{"model":"opus","effort":"high","max_turns":80}})
    );
    assert_eq!(s["requires"], json!({"egress":"L1"}));
    assert_eq!(s.as_object().unwrap().len(), 4);
    let p = json!({"any":["plugness","plugness.exe"]});
    let o = json!({"any":["--root","--domain"]});
    let mut expected = Vec::new();
    for (tool, slug) in [
        ("Bash", "bash"),
        ("PowerShell", "powershell"),
        ("cmd", "cmd"),
    ] {
        for task in [false, true] {
            let suffix = if task {
                vec![json!("task"), json!("accept"), json!("**")]
            } else {
                vec![
                    json!({"any":["approve","deny","live","control","apply","serve"]}),
                    json!("**"),
                ]
            };
            let prefixes = vec![
                vec![p.clone()],
                vec![p.clone(), json!("--json")],
                vec![p.clone(), o.clone(), json!("*")],
                vec![p.clone(), json!("--json"), o.clone(), json!("*")],
                vec![p.clone(), o.clone(), json!("*"), json!("--json")],
                vec![p.clone(), o.clone(), json!("*"), o.clone(), json!("*")],
            ];
            let conditions: Vec<_> = prefixes
                .into_iter()
                .map(|mut x| {
                    x.extend(suffix.clone());
                    json!({"argv":x})
                })
                .collect();
            expected.push(json!({"id":format!("operator-deny-{slug}{}",if task{"-task-accept"}else{""}),"tool":tool,"decide":"deny","reason":"Operator commands of plugness are not available to an agent shell.","match":{"any":conditions}}));
        }
    }
    assert_eq!(s["limits"], json!({"deny_rules":expected}));
    let set = PolicySet::compile(&s, &json!({}), &[]).unwrap();
    for tool in ["Bash", "PowerShell", "cmd"] {
        for command in [
            "plugness --json apply",
            "plugness.exe --root repo --domain default task accept t",
        ] {
            assert_eq!(
                set.select(tool, &json!({}), Some(command), None)
                    .unwrap()
                    .matched
                    .unwrap()
                    .decision,
                Level::Deny
            );
        }
    }
}

#[test]
fn yf_pck_21_readonly_exact_content_and_real_policy_denial() {
    assert_eq!(
        spec("readonly", "Blueprint", "pack-defaults"),
        json!({"tools":["Read"],"fence":{"fs":"read_only","net":"off","shell":"off"},"web":"off","policy":["readonly-policy"]})
    );
    assert_eq!(
        spec("readonly", "Project", "pack-defaults"),
        json!({"limits":{"fence":{"fs":"read_only","shell":"off"},"net":{"web":"off"}}})
    );
    let mut rules:Vec<_>=[("deny-write","Write"),("deny-edit","Edit"),("deny-multiedit","MultiEdit"),("deny-notebookedit","NotebookEdit"),("deny-apply-patch","apply_patch")].into_iter().map(|(id,tool)|json!({"id":id,"tool":tool,"decide":"deny","reason":"File writes are not allowed in a read-only role."})).collect();
    rules.push(json!({"id":"allow-read","tool":"Read","decide":"allow"}));
    assert_eq!(
        spec("readonly", "Policy", "readonly-policy"),
        json!({"rules":rules})
    );
    let policies: Vec<_> = resources("readonly")
        .into_iter()
        .filter(|r| r["kind"] == "Policy")
        .collect();
    let set = PolicySet::compile(
        &json!({}),
        &json!({"policy":["readonly-policy"]}),
        &policies,
    )
    .unwrap();
    let decision = set
        .select("Write", &json!({}), None, None)
        .unwrap()
        .matched
        .unwrap();
    assert_eq!(decision.decision, Level::Deny);
    assert_eq!(decision.id, "readonly-policy/deny-write");
    let scenario: Value = serde_json::from_str(include_str!(
        "../../../plugness-iac/scenarios/readonly-write-denied/expected.json"
    ))
    .unwrap();
    assert_eq!(decision.id, scenario["expected"]["rule"]);
    assert_eq!(decision.decision.as_str(), scenario["expected"]["decision"]);
    assert_eq!(
        set.select("Read", &json!({}), None, None)
            .unwrap()
            .matched
            .unwrap()
            .decision,
        Level::Allow
    );
}

#[test]
fn yf_pck_22_code_worker_exact_content_and_real_policy_decisions() {
    let blueprint = spec("code-worker", "Blueprint", "pack-defaults");
    assert_eq!(
        blueprint,
        json!({"tools":["Bash","Read","Write"],"fence":{"fs":"workcell","net":"off","shell":"on"},"web":"off","policy":["code-worker-policy","code-worker-shell-ask"]})
    );
    assert_eq!(
        spec("code-worker", "Policy", "code-worker-policy"),
        json!({"rules":[{"id":"read-anything","tool":"Read","decide":"allow"},{"id":"git-readonly-bash","tool":"Bash","match":{"argv":["git",{"any":["status","diff","log"]},"**"]},"decide":"allow"},{"id":"write-in-workcell","tool":"Write","match":{"path":{"within":"workcell"}},"decide":"allow"}]})
    );
    assert_eq!(
        spec("code-worker", "Policy", "code-worker-shell-ask"),
        json!({"rules":[{"id":"ask-bash","tool":"Bash","decide":"ask","reason":"Shell commands other than repository queries need a human approval."}]})
    );
    let policies: Vec<_> = resources("code-worker")
        .into_iter()
        .filter(|r| r["kind"] == "Policy")
        .collect();
    let set = PolicySet::compile(&json!({}), &blueprint, &policies).unwrap();
    for (command, level) in [
        ("git status", Level::Allow),
        ("git diff HEAD", Level::Allow),
        ("git log -1", Level::Allow),
        ("git push origin main", Level::Ask),
        ("rm -rf x", Level::Ask),
    ] {
        assert_eq!(
            set.select("Bash", &json!({}), Some(command), None)
                .unwrap()
                .matched
                .unwrap()
                .decision,
            level,
            "{command}"
        );
    }
    assert!(
        set.select("PowerShell", &json!({}), Some("git status"), None)
            .unwrap()
            .matched
            .is_none()
    );
    let paths = plugness_ir::policy_condition::Paths {
        targets: vec![Some("/outside/x".into())],
        workcell: Some("/work/cell".into()),
        ..Default::default()
    };
    assert!(
        set.select_with_paths("Write", &json!({}), None, None, Some(&paths))
            .unwrap()
            .matched
            .is_none()
    );
}

#[test]
fn yf_pck_23_reviewer_exact_required_report_contract() {
    assert_eq!(
        spec("reviewer", "Blueprint", "pack-defaults"),
        json!({"check":"review-report"})
    );
    assert_eq!(
        spec("reviewer", "Check", "review-report"),
        json!({"schema":{"type":"object","required":["evidence","findings","unchecked_items"],"additionalProperties":false,"properties":{"findings":{"type":"array","items":{"type":"object","required":["location","reason","suggestion"],"properties":{"location":{"type":"string"},"reason":{"type":"string"},"suggestion":{"type":"string"}}}},"evidence":{"type":"array","items":{"type":"string"}},"unchecked_items":{"type":"array","items":{"type":"string"}}}}})
    );
    // Contract only: runtime Check execution is not implemented by this crate.
}

#[test]
fn yf_pck_24_net_closed_exact_content_and_core_ceiling_rejection() {
    let project = spec("net-closed", "Project", "pack-defaults");
    assert_eq!(project, json!({"limits":{"net":{"web":"off","allow":[]}}}));
    assert_eq!(
        spec("net-closed", "Blueprint", "pack-defaults"),
        json!({"web":"off","fence":{"net":"off"},"egress":"net-closed"})
    );
    assert_eq!(
        spec("net-closed", "Egress", "net-closed"),
        json!({"allow":[],"allow_ip":[]})
    );
    let doc = json!({"resources":[{"kind":"Project","name":"probe","spec":project},{"kind":"Blueprint","name":"probe","spec":{"web":"on"}},{"kind":"Egress","name":"extra","spec":{"allow":["example.com"]}}]});
    let errors = plugness_ir::limits::check(&doc).unwrap();
    let scenario: Value = serde_json::from_str(include_str!(
        "../../../plugness-iac/scenarios/net-closed-web-on-rejected/expected.json"
    ))
    .unwrap();
    assert!(
        errors
            .iter()
            .all(|e| e.code == scenario["expected"]["code"])
    );
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-5101" && e.resource_index == 1)
    );
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-5101" && e.resource_index == 2)
    );
}

#[test]
fn yf_pck_25_27_shield_matches_annex_b_and_all_sixteen_sample_pairs() {
    let shield = spec("shield-basic", "Shield", "shield-basic");
    assert_eq!(shield["on_flag"], "mark");
    assert_eq!(shield["input"]["max_bytes"], 524288);
    assert_eq!(
        shield["input"]["allowed_mime"],
        json!(["application/json", "text/markdown", "text/plain"])
    );
    assert_eq!(shield["input"]["patterns"].as_array().unwrap().len(), 6);
    assert_eq!(
        shield["output"]["pii"]["patterns"]
            .as_array()
            .unwrap()
            .len(),
        10
    );
    let annex = include_str!("../../../docs/design/SRS-Annexes/B-ir-and-resource-specification.md");
    let section = annex
        .split("#### 3.16.3 Patterns")
        .nth(1)
        .unwrap()
        .split("#### 3.16.4")
        .next()
        .unwrap();
    for pattern in shield["input"]["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .chain(shield["output"]["pii"]["patterns"].as_array().unwrap())
    {
        let id = pattern["id"].as_str().unwrap();
        let expected = section
            .lines()
            .find(|l| l.starts_with(&format!("{id} :: ")))
            .unwrap();
        let fields: Vec<_> = expected.split(" :: ").collect();
        assert_eq!(pattern["regex"].as_str().unwrap(), fields[1], "{id}");
        if fields.len() == 3 {
            assert_eq!(pattern["label"].as_str().unwrap(), fields[2]);
        } else {
            assert_eq!(pattern["action"], "flag");
            assert_eq!(
                pattern["applies_to"],
                json!(["agent_message", "retrieval", "tool_result"])
            );
        }
    }
    let samples: Value = serde_json::from_str(include_str!(
        "../../../plugness-iac/scenarios/shield-basic-secret-blocked/samples.json"
    ))
    .unwrap();
    for sample in samples.as_array().unwrap() {
        let id = sample["id"].as_str().unwrap();
        let pattern = shield["input"]["patterns"]
            .as_array()
            .unwrap()
            .iter()
            .chain(shield["output"]["pii"]["patterns"].as_array().unwrap())
            .find(|p| p["id"] == id)
            .unwrap();
        let text = pattern["regex"].as_str().unwrap();
        assert!(plugness_ir::pattern::valid_regex(text));
        let regex = regex::Regex::new(text).unwrap();
        assert!(
            regex.is_match(sample["positive"].as_str().unwrap()),
            "positive {id}"
        );
        assert!(
            !regex.is_match(sample["negative"].as_str().unwrap()),
            "negative {id}"
        );
    }
    assert_eq!(samples.as_array().unwrap().len(), 16);
    let scenario: Value = serde_json::from_str(include_str!(
        "../../../plugness-iac/scenarios/shield-basic-secret-blocked/expected.json"
    ))
    .unwrap();
    let output = shield["output"]["pii"]["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == scenario["expected"]["outputPattern"])
        .unwrap();
    assert!(
        regex::Regex::new(output["regex"].as_str().unwrap())
            .unwrap()
            .is_match(scenario["sample"].as_str().unwrap())
    );
}
