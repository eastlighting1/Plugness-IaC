use iac_merge::{MergeOutput, ResolvedResource};
use iac_packs::{bundled, prepare::prepare};
use serde_json::{Value, json};
fn doc(kind: &str, name: &str, spec: Value) -> String {
    serde_json::to_string(
        &json!({"apiVersion":"plugness/v1alpha1","kind":kind,"metadata":{"name":name},"spec":spec}),
    )
    .unwrap()
}
fn load(files: &[(String, String)]) -> iac_loader::LoadedProject {
    let mut documents = Vec::new();
    for (path, text) in files {
        let parsed = iac_syntax::parse(text.as_bytes());
        assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
        for (document_index, node) in parsed.documents.into_iter().enumerate() {
            documents.push(iac_loader::LoadedDocument {
                path: path.clone(),
                document_index,
                node,
            });
        }
    }
    iac_loader::LoadedProject {
        documents,
        packs_lock: None,
        inputs: Vec::new(),
        read_order: Vec::new(),
    }
}
fn base(project_rules: Vec<Value>, bp_rules: Vec<Value>) -> Vec<(String, String)> {
    let mut project = json!({"use":["plugness:pack/starter@1"],"domains":["default"]});
    if !project_rules.is_empty() {
        project["rules"] = json!(project_rules)
    }
    let mut bp = json!({"use":["plugness:pack/code-worker@1"],"tools":["Bash","Read","Write"],"instructions":"Work"});
    if !bp_rules.is_empty() {
        bp["rules"] = json!(bp_rules)
    }
    vec![
        ("plugness.yaml".into(), doc("Project", "app", project)),
        (
            ".plugness/blueprints/coder.yaml".into(),
            doc("Blueprint", "coder", bp),
        ),
    ]
}
fn execute(
    files: &[(String, String)],
    sets: &[String],
) -> Result<MergeOutput, Vec<iac_merge::kernel::MergeError>> {
    let p = prepare(bundled(), &load(files)).unwrap();
    iac_merge::resolve(
        &p,
        bundled(),
        Some("coder"),
        sets,
        Some(&iac_rules::Compiler),
    )
}
fn resource<'a>(out: &'a MergeOutput, kind: &str, name: &str) -> &'a ResolvedResource {
    out.resources
        .iter()
        .find(|r| r.kind == kind && r.name == name)
        .unwrap()
}
fn rule(id: &str, when: &str, apply: Value) -> Value {
    json!({"id":id,"when":when,"apply":apply})
}
#[test]
fn yf_rul_07_08_09_12_13_17_generated_guardrails_output_and_origins() {
    let mut r = rule(
        "prepare_document_review",
        "before_assignment",
        json!({"guardrails":{"file_access":"read_only","enforcement":"required"},"tools":{"references":["Grep","Gr*"]},"output":{"required_fields":["unchecked_items","evidence","findings"]}}),
    );
    r["on_unavailable"] = json!("reject_assignment");
    let out = execute(&base(vec![], vec![r]), &[]).unwrap();
    let bp = resource(&out, "Blueprint", "coder");
    assert_eq!(bp.spec["fence"]["fs"], "read_only");
    assert_eq!(bp.spec["requires"]["fence"], "L2");
    assert_eq!(bp.spec["check"], "coder-output");
    assert_eq!(bp.spec["on_unavailable"], "reject_assignment");
    assert!(bp.spec["tools"].as_array().unwrap().contains(&json!("Gr*")));
    assert_eq!(
        bp.origins["spec.requires.fence"].key_path.as_deref(),
        Some("rules[0].apply.guardrails.enforcement")
    );
    assert!(bp.origins["spec.requires.fence"].line.is_some());
    let policy = resource(&out, "Policy", "coder-rules-deny");
    let rows = policy.spec["rules"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    for (row, tool) in
        rows.iter()
            .zip(["Write", "Edit", "MultiEdit", "NotebookEdit", "apply_patch"])
    {
        assert_eq!(row["tool"], tool);
        assert_eq!(row["decide"], "deny");
        assert_eq!(
            row["id"],
            format!("prepare_document_review-deny-{}", tool.to_lowercase())
        );
    }
    assert_eq!(bp.spec["policy"][0], "coder-rules-deny");
    let check = resource(&out, "Check", "coder-output");
    assert_eq!(
        check.spec["schema"]["required"],
        json!(["evidence", "findings", "unchecked_items"])
    );
    assert!(
        check
            .origins
            .values()
            .any(|o| o.key_path.as_deref() == Some("rules[0].apply.output.required_fields"))
    );
}
#[test]
fn yf_rul_02_03_04_05_06_18_rejections_and_target_resolution() {
    for (r, code) in [
        (
            json!({"id":"bad","when":"before_tools","apply":{"tools":{"references":["Read"]}}}),
            "PLG-3111",
        ),
        (
            rule(
                "phase",
                "before_turn",
                json!({"tools":{"references":["Read"]}}),
            ),
            "PLG-3114",
        ),
        (
            json!({"id":"expr","when":"before_tool","if":"tool == Bash","apply":{"guardrails":{"web":"off"}}}),
            "PLG-3104",
        ),
        (
            rule(
                "badcondition",
                "before_tool",
                json!({"policy":{"rules":[{"id":"p","tool":"Bash","decide":"deny","match":"x == 1"}]}}),
            ),
            "PLG-3107",
        ),
    ] {
        assert_eq!(
            execute(&base(vec![], vec![r]), &[]).unwrap_err()[0].code,
            code
        );
    }
    let r = rule(
        "duplicate",
        "before_assignment",
        json!({"tools":{"references":["Read"]}}),
    );
    let mut project = r.clone();
    project["target"] = json!({"blueprint":"coder"});
    assert_eq!(
        execute(&base(vec![project], vec![r]), &[]).unwrap_err()[0].code,
        "PLG-3109"
    );
    let mut r = rule(
        "target",
        "before_assignment",
        json!({"tools":{"references":["Read"]}}),
    );
    r["target"] = json!({"role":"coder"});
    assert!(execute(&base(vec![r.clone()], vec![]), &[]).is_ok());
    r["target"] = json!({"role":"nobody"});
    assert_eq!(
        execute(&base(vec![r], vec![]), &[]).unwrap_err()[0].code,
        "PLG-4001"
    );
    let mut r = rule(
        "cross",
        "before_assignment",
        json!({"tools":{"references":["Read"]}}),
    );
    r["target"] = json!({"blueprint":"other"});
    let mut files = base(vec![], vec![r]);
    files.push((
        ".plugness/blueprints/other.yaml".into(),
        doc(
            "Blueprint",
            "other",
            json!({"tools":["Read"],"instructions":"Other"}),
        ),
    ));
    assert_eq!(execute(&files, &[]).unwrap_err()[0].code, "PLG-3114");
}
#[test]
fn yf_rul_12_shared_check_warning_keeps_schema_and_first_writer() {
    let r = rule(
        "fields",
        "on_complete",
        json!({"output":{"required_fields":["z","a","existing"]}}),
    );
    let mut files = base(vec![], vec![r]);
    let mut bp: Value = serde_json::from_str(&files[1].1).unwrap();
    bp["spec"]["check"] = json!("shared");
    files[1].1 = bp.to_string();
    files.push((".plugness/checks/shared.yaml".into(),doc("Check","shared",json!({"schema":{"type":"object","properties":{"existing":{"type":"string"}},"required":["existing"]}}))));
    files.push((
        ".plugness/blueprints/other.yaml".into(),
        doc(
            "Blueprint",
            "other",
            json!({"tools":["Read"],"instructions":"Other","check":"shared"}),
        ),
    ));
    let out = execute(&files, &[]).unwrap();
    assert_eq!(out.rule_warnings.len(), 1);
    assert_eq!(out.rule_warnings[0].code, "PLG-5004");
    assert!(out.rule_warnings[0].message.contains("other"));
    let check = resource(&out, "Check", "shared");
    assert_eq!(
        check.spec["schema"]["required"],
        json!(["a", "existing", "z"])
    );
    assert_eq!(
        check.spec["schema"]["properties"]["existing"]["type"],
        "string"
    );
    assert!(
        check
            .origins
            .values()
            .any(|o| o.key_path.as_deref() == Some("rules[0].apply.output.required_fields"))
    );
    assert_eq!(
        check.origins["spec.schema"].source,
        ".plugness/checks/shared.yaml"
    );
    assert_eq!(
        check.origins["spec.schema.required[1]"].source,
        ".plugness/checks/shared.yaml"
    );
}
#[test]
fn yf_rul_13_16_scalar_conflicts_equal_values_and_run_precedence() {
    let a = rule("a", "before_tool", json!({"guardrails":{"web":"on"}}));
    let b = rule("b", "before_tool", json!({"guardrails":{"web":"off"}}));
    assert_eq!(
        execute(&base(vec![], vec![b.clone(), a.clone()]), &[]).unwrap_err()[0].code,
        "PLG-5003"
    );
    let files = base(vec![], vec![a]);
    let out = execute(&files, &["spec.web=off".into()]).unwrap();
    assert_eq!(resource(&out, "Blueprint", "coder").spec["web"], "off");
    assert_eq!(
        resource(&out, "Blueprint", "coder").origins["spec.web"].layer,
        "run"
    );
    assert!(
        resource(&out, "Blueprint", "coder")
            .spec
            .get("on_unavailable")
            .is_none()
    );
    let mut files = base(vec![], vec![b]);
    let mut bp: Value = serde_json::from_str(&files[1].1).unwrap();
    bp["spec"]["web"] = json!("on");
    files[1].1 = bp.to_string();
    let e = execute(&files, &[]).unwrap_err();
    assert_eq!(e[0].code, "PLG-5003");
    assert_eq!(e[0].origins.len(), 2);
}
#[test]
fn yf_rul_14_15_policy_id_order_and_generated_name_boundaries() {
    let a = rule(
        "a",
        "before_tool",
        json!({"policy":{"rules":[{"id":"a-rule","tool":"Read","decide":"deny"},{"id":"a-allow","tool":"Read","decide":"allow"}]}}),
    );
    let z = rule(
        "z",
        "before_tool",
        json!({"policy":{"rules":[{"id":"z-rule","tool":"Bash","decide":"ask"}]}}),
    );
    let out = execute(&base(vec![], vec![z, a]), &[]).unwrap();
    let bp = resource(&out, "Blueprint", "coder");
    assert_eq!(bp.spec["policy"][0], "coder-rules-deny");
    assert_eq!(
        bp.spec["policy"].as_array().unwrap().last(),
        Some(&json!("coder-rules-allow"))
    );
    assert_eq!(
        resource(&out, "Policy", "coder-rules-deny").spec["rules"][0]["id"],
        "a-rule"
    );
    assert_eq!(
        resource(&out, "Policy", "coder-rules-deny").spec["rules"][1]["id"],
        "z-rule"
    );
    let mut files = base(
        vec![],
        vec![rule(
            "long",
            "on_complete",
            json!({"output":{"required_fields":["x"]}}),
        )],
    );
    let mut bp: Value = serde_json::from_str(&files[1].1).unwrap();
    bp["metadata"]["name"] = json!("x".repeat(60));
    files[1].1 = bp.to_string();
    assert_eq!(execute(&files, &[]).unwrap_err()[0].code, "PLG-3108");
}
#[test]
fn yf_rul_10_actual_loader_checks_context_files_and_preserves_uri_template() {
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static N: AtomicU64 = AtomicU64::new(0);
    let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&parent).unwrap();
    let parent = parent.canonicalize().unwrap();
    let root = parent.join(format!(
        "rules-context-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf, PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            assert_eq!(self.0.parent(), Some(self.1.as_path()));
            assert_eq!(self.0.canonicalize().unwrap(), self.0);
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let _cleanup = Cleanup(root.clone(), parent);
    fs::create_dir_all(root.join(".plugness/blueprints")).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("docs/criteria.md"), b"criteria\r\n").unwrap();
    let files = base(
        vec![],
        vec![rule(
            "context",
            "before_assignment",
            json!({"context":{"references":["file://docs/criteria.md"]}}),
        )],
    );
    for (path, text) in files {
        fs::write(root.join(path), text).unwrap();
    }
    let loaded = iac_loader::load(&root).unwrap();
    assert!(!loaded.inputs.iter().any(|i| i.path == "docs/criteria.md"));
    let p = prepare(bundled(), &loaded).unwrap();
    let out = iac_merge::resolve(&p, bundled(), None, &[], Some(&iac_rules::Compiler)).unwrap();
    let brief = resource(&out, "Brief", "coder-brief");
    assert_eq!(brief.spec["references"], json!(["file://docs/criteria.md"]));
    assert_eq!(
        brief.spec["template"],
        "Task {{task_id}}: {{goal}}\nBase commit: {{base_commit}}\nDone criteria:\n{{#each done_criteria}}- {{this}}\n{{/each}}\n"
    );
    fs::remove_file(root.join("docs/criteria.md")).unwrap();
    assert_eq!(iac_loader::load(&root).unwrap_err().code, "PLG-1004");
}
#[test]
fn yf_rul_14_all_remaining_phase_effects_and_no_default_shield_injection() {
    let rules = vec![
        rule(
            "input",
            "on_input",
            json!({"shield":{"input":{"patterns":[{"id":"input-rule","regex":"secret","action":"block"}]}}}),
        ),
        rule(
            "output",
            "after_tool",
            json!({"shield":{"output":{"pii":{"patterns":[{"id":"output-rule","regex":"token","label":"token"}]}}}}),
        ),
        rule(
            "budget",
            "before_turn",
            json!({"budget":{"reference":"budget"}}),
        ),
        rule(
            "check",
            "on_complete",
            json!({"check":{"reference":"check"}}),
        ),
        rule(
            "alarm",
            "on_period",
            json!({"watch":{"alarms":[{"id":"slow","metric":"decision_latency_ms","op":"gt","threshold":100}]}}),
        ),
    ];
    let mut files = base(vec![], rules);
    files.push((".plugness/budgets/budget.yaml".into(),doc("Budget","budget",json!({"limits":{"session_usd":"1"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"1"}}}}))));
    files.push((
        ".plugness/checks/check.yaml".into(),
        doc("Check", "check", json!({"schema":{"type":"object"}})),
    ));
    files.push((
        ".plugness/watch/watch.yaml".into(),
        doc("Watch", "watch", json!({})),
    ));
    let out = execute(&files, &[]).unwrap();
    let bp = resource(&out, "Blueprint", "coder");
    assert_eq!(bp.spec["budget"], "budget");
    assert_eq!(bp.spec["check"], "check");
    assert_eq!(bp.spec["shield"], json!(["coder-rules"]));
    assert_eq!(
        resource(&out, "Watch", "watch").spec["alarms"][0]["blueprint"],
        "coder"
    );
    let shield = resource(&out, "Shield", "coder-rules");
    assert_eq!(shield.spec["input"]["patterns"][0]["id"], "input-rule");
    assert_eq!(
        shield.spec["output"]["pii"]["patterns"][0]["id"],
        "output-rule"
    );
}
#[test]
fn yf_rul_03_16_file_permutations_handles_roles_and_cross_layer_precedence() {
    let mut project = rule(
        "z-project",
        "before_tool",
        json!({"guardrails":{"web":"on"}}),
    );
    project["target"] = json!({"handle":"coder@default"});
    let mut files = base(
        vec![project],
        vec![rule(
            "a-blueprint",
            "before_tool",
            json!({"guardrails":{"web":"off"}}),
        )],
    );
    let mut bp: Value = serde_json::from_str(&files[1].1).unwrap();
    bp["spec"]["handle"] = json!("coder@default");
    files[1].1 = bp.to_string();
    let mut expected = None;
    for i in 0..30 {
        if i % 2 == 0 {
            files.reverse();
        }
        let out = execute(&files, &[]).unwrap();
        assert_eq!(resource(&out, "Blueprint", "coder").spec["web"], "off");
        let values = out
            .resources
            .into_iter()
            .map(|r| (r.kind, r.name, r.spec, r.origins))
            .collect::<Vec<_>>();
        if let Some(e) = &expected {
            assert_eq!(e, &values)
        } else {
            expected = Some(values)
        }
    }
}
#[test]
fn yf_rul_01_05_positioned_unknown_key_and_when_hints_survive_pipeline() {
    let r = rule(
        "bad",
        "before_tools",
        json!({"tools":{"references":["Read"]}}),
    );
    let e = execute(&base(vec![], vec![r]), &[]).unwrap_err();
    assert_eq!(e[0].code, "PLG-3111");
    assert!(e[0].message.contains("did you mean"));
    assert!(e[0].message.contains("before_tool"));
    assert!(!e[0].origins.is_empty());
    let r = json!({"id":"bad","when":"before_tool","aply":{"guardrails":{"web":"off"}}});
    let e = execute(&base(vec![], vec![r]), &[]).unwrap_err();
    assert!(
        e.iter()
            .any(|d| d.code == "PLG-3104" || d.code == "PLG-3105")
    );
}
#[test]
fn yf_rul_07_15_generated_name_collisions_use_ordinary_overlay() {
    let mut files = base(
        vec![],
        vec![
            rule(
                "guard",
                "before_tool",
                json!({"guardrails":{"file_access":"read_only"}}),
            ),
            rule(
                "report",
                "on_complete",
                json!({"output":{"required_fields":["new"]}}),
            ),
        ],
    );
    files.push((
        ".plugness/policies/generated.yaml".into(),
        doc(
            "Policy",
            "coder-rules-deny",
            json!({"rules":[{"id":"old-allow","tool":"Write","decide":"allow"}]}),
        ),
    ));
    files.push((".plugness/checks/generated.yaml".into(),doc("Check","coder-output",json!({"schema":{"type":"object","required":["old"],"properties":{"old":{"type":"string"}}}}))));
    let out = execute(&files, &[]).unwrap();
    let rows = resource(&out, "Policy", "coder-rules-deny").spec["rules"]
        .as_array()
        .unwrap();
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|r| r["decide"] == "deny"));
    let check = resource(&out, "Check", "coder-output");
    assert_eq!(
        check.spec["schema"],
        json!({"type":"object","required":["new"]})
    );
}
#[test]
fn yf_rul_08_14_generated_deny_policy_wins_actual_core_selection() {
    let out = execute(
        &base(
            vec![],
            vec![rule(
                "guard",
                "before_tool",
                json!({"guardrails":{"file_access":"read_only"}}),
            )],
        ),
        &[],
    )
    .unwrap();
    let bp = resource(&out, "Blueprint", "coder");
    let policies = out
        .resources
        .iter()
        .filter(|r| r.kind == "Policy")
        .map(|r| json!({"kind":r.kind,"name":r.name,"spec":r.spec}))
        .collect::<Vec<_>>();
    let set = plugness_ir::policy_set::PolicySet::compile(&json!({}), &bp.spec, &policies).unwrap();
    let selected = set
        .select("Write", &json!({}), None, None)
        .unwrap()
        .matched
        .unwrap();
    assert_eq!(selected.decision, plugness_ir::decision::Level::Deny);
    assert_eq!(selected.id, "coder-rules-deny/guard-deny-write");
}
