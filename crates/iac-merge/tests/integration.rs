use iac_merge::{ResolvedResource, resolve};
use iac_packs::{bundled, prepare::prepare};
use serde_json::json;
fn loaded(files: &[(&str, String)]) -> iac_loader::LoadedProject {
    let mut documents = Vec::new();
    for (path, text) in files {
        let p = iac_syntax::parse(text.as_bytes());
        assert!(p.is_valid(), "{:?}", p.diagnostics);
        for (index, node) in p.documents.into_iter().enumerate() {
            documents.push(iac_loader::LoadedDocument {
                path: path.to_string(),
                document_index: index,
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
fn doc(kind: &str, name: &str, spec: &str) -> String {
    format!(
        "apiVersion: plugness/v1alpha1\nkind: {kind}\nmetadata: {{name: {name}}}\nspec:\n{spec}\n"
    )
}
fn fixture(project: &str, bp: &str, extra: &[(&str, String)]) -> iac_packs::prepare::Prepared {
    let mut files = vec![
        ("plugness.yaml", doc("Project", "app", project)),
        (
            ".plugness/blueprints/coder.yaml",
            doc("Blueprint", "coder", bp),
        ),
    ];
    files.extend_from_slice(extra);
    prepare(bundled(), &loaded(&files)).unwrap()
}
fn get<'a>(resources: &'a [ResolvedResource], kind: &str, name: &str) -> &'a ResolvedResource {
    resources
        .iter()
        .find(|r| r.kind == kind && r.name == name)
        .unwrap()
}
const PROJECT: &str = "  use: [plugness:pack/starter@1]\n  domains: [default]";
const BP: &str = "  use: [plugness:pack/code-worker@1]\n  tools: [Bash, Read, Write]\n  instructions: Fix tests.";
#[test]
fn yf_mrg_01_03_04_06_18_pack_project_deep_merge_derive_and_no_defaults() {
    let p = fixture(
        &format!("{PROJECT}\n  classes: {{standard: {{max_turns: 60}}}}"),
        BP,
        &[],
    );
    let output = resolve(&p, bundled(), Some("coder"), &[], None).unwrap();
    let project = get(&output.resources, "Project", "app");
    assert_eq!(
        project.spec["classes"]["standard"],
        json!({"model":"sonnet","effort":"medium","max_turns":60})
    );
    assert_eq!(project.spec["default_domain"], "default");
    assert_eq!(
        project.origins["spec.classes.standard.max_turns"].layer,
        "project"
    );
    assert_eq!(
        project.origins["spec.classes.standard.model"].source,
        "plugness:pack/starter@1"
    );
    let bp = get(&output.resources, "Blueprint", "coder");
    assert!(bp.spec.get("class").is_none());
    assert!(bp.spec.get("shield").is_none());
    assert!(bp.spec.get("use").is_none());
    assert_eq!(bp.origins["spec.instructions"].layer, "blueprint");
    assert_eq!(
        project.spec["limits"]["deny_rules"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
}
#[test]
fn yf_mrg_05_07_pack_order_and_explicit_list_clear() {
    for (use_list, expected) in [
        (
            "plugness:pack/readonly@1, plugness:pack/code-worker@1",
            "workcell",
        ),
        (
            "plugness:pack/code-worker@1, plugness:pack/readonly@1",
            "read_only",
        ),
    ] {
        let bp = format!("  use: [{use_list}]\n  instructions: hi\n  policy: []");
        let p = fixture(PROJECT, &bp, &[]);
        let out = resolve(&p, bundled(), None, &[], None).unwrap();
        let bp = get(&out.resources, "Blueprint", "coder");
        assert_eq!(bp.spec["fence"]["fs"], expected);
        assert_eq!(bp.spec["policy"], json!([]));
    }
}
#[test]
fn yf_mrg_08_14_pack_policy_prepend_and_resource_override() {
    let p = fixture(
        PROJECT,
        &format!("{BP}\n  policy: {{$prepend: [npm-test-allow]}}"),
        &[
            (
                ".plugness/policies/npm.yaml",
                doc(
                    "Policy",
                    "npm-test-allow",
                    "  rules: [{id: npm, tool: Bash, decide: allow}]",
                ),
            ),
            (
                ".plugness/policies/code.yaml",
                doc(
                    "Policy",
                    "code-worker-policy",
                    "  rules: {$append: [{id: more, tool: Read, decide: allow}]}",
                ),
            ),
        ],
    );
    let out = resolve(&p, bundled(), None, &[], None).unwrap();
    let bp = get(&out.resources, "Blueprint", "coder");
    assert_eq!(
        bp.spec["policy"],
        json!([
            "npm-test-allow",
            "code-worker-policy",
            "code-worker-shell-ask"
        ])
    );
    assert_eq!(bp.origins["spec.policy[0]"].layer, "blueprint");
    assert_eq!(
        bp.origins["spec.policy[1]"].source,
        "plugness:pack/code-worker@1"
    );
    assert_eq!(
        bp.origins["spec.policy[1]"].key_path.as_deref(),
        Some("spec.policy[0]")
    );
    let policy = get(&out.resources, "Policy", "code-worker-policy");
    assert_eq!(policy.spec["rules"].as_array().unwrap().len(), 4);
    assert_eq!(policy.origins["spec.rules[3]"].layer, "project");
}
#[test]
fn yf_mrg_10_12_limits_are_additive_not_clamped() {
    let p = fixture(
        &format!(
            "{PROJECT}\n  limits: {{deny_rules: [{{id: custom, tool: Write, decide: deny}}], tools: [Read]}}"
        ),
        BP,
        &[],
    );
    let out = resolve(&p, bundled(), None, &[], None).unwrap();
    assert_eq!(
        get(&out.resources, "Project", "app").spec["limits"]["deny_rules"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    assert_eq!(
        get(&out.resources, "Blueprint", "coder").spec["tools"],
        json!(["Bash", "Read", "Write"])
    );
    let p = fixture(&format!("{PROJECT}\n  limits: {{deny_rules: []}}"), BP, &[]);
    let out = resolve(&p, bundled(), None, &[], None).unwrap();
    assert_eq!(
        get(&out.resources, "Project", "app").spec["limits"]["deny_rules"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
}
#[test]
fn yf_mrg_15_run_last_wins_and_final_required_reference_checks() {
    let p = fixture(PROJECT, BP, &[]);
    let out = resolve(
        &p,
        bundled(),
        Some("coder"),
        &[
            "spec.instructions=first".into(),
            "spec.instructions=last".into(),
            "Project/app:spec.classes.standard.max_turns=70".into(),
        ],
        None,
    )
    .unwrap();
    let bp = get(&out.resources, "Blueprint", "coder");
    assert_eq!(bp.spec["instructions"], "last");
    assert_eq!(bp.origins["spec.instructions"].layer, "run");
    assert_eq!(
        get(&out.resources, "Project", "app").spec["classes"]["standard"]["max_turns"],
        70
    );
    assert_eq!(
        resolve(
            &p,
            bundled(),
            Some("coder"),
            &["spec.check=absent".into()],
            None
        )
        .unwrap_err()[0]
            .code,
        "PLG-4001"
    );
    let p = fixture(PROJECT, "  use: [plugness:pack/code-worker@1]", &[]);
    assert_eq!(
        resolve(&p, bundled(), None, &[], None).unwrap_err()[0].code,
        "PLG-3105"
    );
}
#[test]
fn yf_mrg_17_20_permutation_invariance_and_all_seven_presets() {
    let mut files = vec![
        ("plugness.yaml", doc("Project", "app", PROJECT)),
        (".plugness/blueprints/z.yaml", doc("Blueprint", "z", BP)),
        (".plugness/blueprints/a.yaml", doc("Blueprint", "a", BP)),
    ];
    let mut expected = None;
    for i in 0..100 {
        files.rotate_left(i % 3);
        if i % 2 == 0 {
            files.reverse();
        }
        let p = prepare(bundled(), &loaded(&files)).unwrap();
        let out = resolve(&p, bundled(), None, &[], None).unwrap();
        let data = out
            .resources
            .into_iter()
            .map(|r| (r.kind, r.name, r.spec, r.origins))
            .collect::<Vec<_>>();
        if let Some(e) = &expected {
            assert_eq!(e, &data)
        } else {
            expected = Some(data)
        }
    }
    for preset in [
        "starter",
        "readonly",
        "code-worker",
        "reviewer",
        "net-closed",
        "shield-basic",
        "multi-agent",
        "paper-writing",
        "market-research",
        "bug-fix",
        "data-analysis",
        "translation",
        "customer-support",
    ] {
        let plans = iac_packs::presentation::init(preset, "app").unwrap();
        let files = plans
            .iter()
            .map(|f| (f.path.as_str(), f.content.clone()))
            .collect::<Vec<_>>();
        let p = prepare(bundled(), &loaded(&files)).unwrap();
        let out =
            resolve(&p, bundled(), None, &[], None).unwrap_or_else(|e| panic!("{preset}: {e:?}"));
        assert!(out.resources.iter().any(|r| r.kind == "Project"));
    }
}
#[test]
fn yf_mrg_16_rules_are_not_silently_discarded() {
    let p = fixture(
        PROJECT,
        &format!(
            "{BP}\n  rules: [{{id: safe, when: before_tool, apply: {{guardrails: {{file_access: read_only}}}}}}]"
        ),
        &[],
    );
    assert_eq!(
        resolve(&p, bundled(), None, &[], None).unwrap_err()[0].code,
        "rules_stage_required"
    );
}
#[test]
fn yf_mrg_16_rule_hook_runs_before_run_layer() {
    struct Compiler;
    impl iac_merge::RuleCompiler for Compiler {
        fn compile(
            &self,
            _: &std::collections::BTreeMap<(String, String), iac_merge::kernel::Tracked>,
            pending: &[iac_merge::PendingRules],
        ) -> Result<Vec<iac_merge::rules::RuleWrite>, iac_merge::kernel::MergeError> {
            assert_eq!(pending.len(), 1);
            Ok(vec![iac_merge::rules::RuleWrite {
                kind: "Blueprint".into(),
                name: "coder".into(),
                path: "spec.web".into(),
                value: json!("on"),
                origin: iac_merge::kernel::Origin {
                    layer: "blueprint".into(),
                    source: pending[0].source.file.clone(),
                    key_path: Some("rules[0].apply.guardrails.web".into()),
                    line: None,
                    column: None,
                },
            }])
        }
    }
    let p = fixture(
        PROJECT,
        &format!(
            "{BP}\n  rules: [{{id: online, when: before_tool, apply: {{guardrails: {{web: on}}}}}}]"
        ),
        &[],
    );
    let out = resolve(
        &p,
        bundled(),
        Some("coder"),
        &["spec.web=off".into()],
        Some(&Compiler),
    )
    .unwrap();
    let bp = get(&out.resources, "Blueprint", "coder");
    assert_eq!(bp.spec["web"], "off");
    assert_eq!(bp.origins["spec.web"].layer, "run");
    assert!(bp.spec.get("rules").is_none());
}
#[test]
fn yf_mrg_18_two_domains_keep_default_absent_and_explicit_default_wins() {
    let project = "  use: [plugness:pack/starter@1]\n  domains: [a, b]";
    let p = fixture(project, BP, &[]);
    let out = resolve(&p, bundled(), None, &[], None).unwrap();
    assert!(
        get(&out.resources, "Project", "app")
            .spec
            .get("default_domain")
            .is_none()
    );
    let p = fixture(&format!("{project}\n  default_domain: b"), BP, &[]);
    let out = resolve(&p, bundled(), None, &[], None).unwrap();
    assert_eq!(
        get(&out.resources, "Project", "app").spec["default_domain"],
        "b"
    );
}
#[test]
fn yf_mrg_19_schema_defaults_are_only_used_for_list_operations() {
    let p = fixture(
        PROJECT,
        &format!("{BP}\n  shield: {{$append: [shield-basic]}}"),
        &[],
    );
    let out = resolve(&p, bundled(), None, &[], None).unwrap();
    assert_eq!(
        get(&out.resources, "Blueprint", "coder").spec["shield"],
        json!(["shield-basic"])
    );
}
#[test]
fn yf_mrg_13_16_rule_order_and_derived_run_origin() {
    struct Order;
    impl iac_merge::RuleCompiler for Order {
        fn compile(
            &self,
            _: &std::collections::BTreeMap<(String, String), iac_merge::kernel::Tracked>,
            pending: &[iac_merge::PendingRules],
        ) -> Result<Vec<iac_merge::rules::RuleWrite>, iac_merge::kernel::MergeError> {
            let kinds: Vec<_> = pending
                .iter()
                .map(|r| {
                    iac_model::field(&r.source.node, "kind")
                        .and_then(iac_model::scalar_text)
                        .unwrap()
                })
                .collect();
            assert_eq!(kinds, ["Project", "Blueprint"]);
            Ok(Vec::new())
        }
    }
    let rule = "  rules: [{id: safe, target: {blueprint: coder}, when: before_tool, apply: {guardrails: {file_access: read_only}}}]";
    let p = fixture(
        &format!("{PROJECT}\n{rule}"),
        &format!("{BP}\n{}", rule.replace("id: safe", "id: safe-bp")),
        &[],
    );
    let out = resolve(
        &p,
        bundled(),
        None,
        &["Project/app:spec.domains[default].id=renamed".into()],
        Some(&Order),
    )
    .unwrap();
    let project = get(&out.resources, "Project", "app");
    assert_eq!(project.spec["default_domain"], "renamed");
    assert_eq!(project.origins["spec.default_domain"].layer, "run");
}
#[test]
fn yf_mrg_01_pack_probes_load_resolve_and_validate_all_resources() {
    for name in [
        "starter",
        "readonly",
        "code-worker",
        "reviewer",
        "net-closed",
        "shield-basic",
    ] {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../plugness-iac/packs/{name}/1/probe"));
        let loaded = iac_loader::load(&root).unwrap();
        let prepared = prepare(bundled(), &loaded).unwrap();
        let out = resolve(&prepared, bundled(), None, &[], None)
            .unwrap_or_else(|errors| panic!("{name}: {errors:?}"));
        assert!(out.inputs.iter().any(|i| i.path == "plugness.yaml"));
        assert!(
            out.inputs
                .iter()
                .any(|i| i.path == format!("plugness:pack/{name}@1"))
        );
        assert!(!out.resources.iter().any(|r| r.name == "pack-defaults"));
        assert_eq!(
            get(&out.resources, "Project", "my-app").spec["default_domain"],
            "default"
        );
    }
}
#[test]
fn yf_dgn_07_merge_collects_references_with_sorted_item_source_origins() {
    let p = fixture(
        PROJECT,
        &format!("{BP}\n  policy: [z-missing, a-missing]"),
        &[(
            ".plugness/blueprints/other.yaml",
            doc(
                "Blueprint",
                "other",
                "  instructions: x\n  tools: [Read]\n  budget: no-budget",
            ),
        )],
    );
    let errors = resolve(&p, bundled(), None, &[], None).unwrap_err();
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(errors.iter().all(|e| e.code == "PLG-4001"));
    for (name, index) in [("a-missing", 1), ("z-missing", 0)] {
        let error = errors.iter().find(|e| e.message.contains(name)).unwrap();
        assert_eq!(error.origins[0].source, ".plugness/blueprints/coder.yaml");
        let source = p
            .project_documents
            .iter()
            .find(|d| d.file == ".plugness/blueprints/coder.yaml")
            .unwrap();
        let position =
            iac_model::position_at(&source.node, &format!("spec.policy[{index}]"), false);
        assert_eq!(error.origins[0].line, Some(position.line));
        assert_eq!(error.origins[0].column, Some(position.column));
    }
    let budget = errors
        .iter()
        .find(|e| e.message.contains("no-budget"))
        .unwrap();
    assert_eq!(budget.origins[0].source, ".plugness/blueprints/other.yaml");
    assert!(budget.message.contains("merged Blueprint/other"));
}
#[test]
fn yf_dgn_07_merge_collects_final_schema_errors_before_reference_checks() {
    let p = fixture(
        PROJECT,
        BP,
        &[
            (
                ".plugness/briefs/a.yaml",
                doc("Brief", "a", "  optional: [hint]"),
            ),
            (
                ".plugness/briefs/b.yaml",
                doc("Brief", "b", "  from: missing-template"),
            ),
        ],
    );
    let errors = resolve(&p, bundled(), None, &[], None).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-3114" && e.origins[0].source == ".plugness/briefs/a.yaml"),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-3105" && e.origins[0].source == ".plugness/briefs/b.yaml"),
        "{errors:?}"
    );
    assert!(!errors.iter().any(|e| e.code == "PLG-4001"));
}

#[test]
fn explicit_null_default_domain_preserves_absence_after_single_domain_merge() {
    let p=fixture("  use: [plugness:pack/starter@1]\n  default_domain: null",BP,&[]);
    let out=resolve(&p,bundled(),None,&[],None).unwrap();
    let project=get(&out.resources,"Project","app");
    assert!(project.spec.get("default_domain").is_none());
    assert!(!project.origins.contains_key("spec.default_domain"));
}
