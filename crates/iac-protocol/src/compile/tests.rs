use super::*;
#[test]
fn merge_shape_diagnostics_preserve_phase_and_reject_uninherited_bad_shape() {
    let p = Project::new();
    for (spec, expected) in [
        (
            json!({"use":["plugness:pack/code-worker@1"],"instructions":"Work","tools":{"Read":true}}),
            "PLG-5001",
        ),
        (
            json!({"instructions":"Work","tools":{"Read":true}}),
            "PLG-3106",
        ),
        (
            json!({"instructions":{"$append":["Work"]},"tools":["Read"]}),
            "PLG-5002",
        ),
    ] {
        p.write(
            ".plugness/blueprints/coder.yaml",
            &json!({
                "apiVersion":"plugness/v1alpha1","kind":"Blueprint",
                "metadata":{"name":"coder"},"spec":spec
            })
            .to_string(),
        );
        let result = p.compile();
        assert!(result["ir"].is_null(), "{result}");
        let codes: Vec<_> = result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["severity"] == "error")
            .map(|d| d["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, [expected], "{result}");
    }
}
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&parent).unwrap();
        let root = parent.canonicalize().unwrap().join(format!(
            "fep-pipeline-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let project = Self(root);
        project.write("plugness.yaml","apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: app}\nspec:\n  use: [plugness:pack/starter@1]\n  domains: [default]\n");
        project.write(".plugness/blueprints/coder.yaml","apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: coder}\nspec:\n  use: [plugness:pack/code-worker@1]\n  instructions: Work\n  tools: [Read]\n");
        project
    }
    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn params(&self) -> CompileParams {
        CompileParams {
            root: self.0.clone(),
            domain: None,
            blueprint: None,
            sets: vec![],
        }
    }
    fn compile(&self) -> Value {
        compile(&self.params(), &"a".repeat(64)).unwrap()
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .canonicalize()
            .unwrap();
        assert_eq!(self.0.parent(), Some(parent.as_path()));
        assert_eq!(self.0.canonicalize().unwrap(), self.0);
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn yf_cnv_expanded_export_roundtrip_fmt_and_reserved_paths() {
    let p = Project::new();
    p.write(".plugness/checks/_con.yaml","apiVersion: plugness/v1alpha1\nkind: Check\nmetadata: {name: con}\nspec: {schema: {type: object}}\n");
    let first = p.compile();
    assert!(!first["ir"].is_null(), "{first}");
    let exported = crate::tools::export(&first["ir"]).unwrap();
    assert_eq!(exported, crate::tools::export(&first["ir"]).unwrap());
    assert!(
        exported["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == ".plugness/checks/_con.yaml")
    );
    for file in exported["files"].as_array().unwrap() {
        let text = file["content"].as_str().unwrap();
        assert_eq!(
            iac_tools::yaml::format(text.as_bytes()).unwrap(),
            text,
            "{}",
            file["path"]
        );
        assert!(text.starts_with("# yaml-language-server:"));
    }
}

#[test]
fn tc_yml_187_thousand_formatter_export_properties() {
    fn meaning(node: &iac_syntax::Node) -> Value {
        use iac_syntax::Value as Y;
        match &node.value {
            Y::Scalar(s) => json!([format!("{:?}", s.kind), s.text]),
            Y::Sequence(values) => Value::Array(values.iter().map(meaning).collect()),
            Y::Mapping(entries) => Value::Object(
                entries
                    .iter()
                    .map(|(k, v)| {
                        (
                            match &k.value {
                                Y::Scalar(s) => s.text.clone(),
                                _ => panic!("non-scalar key"),
                            },
                            meaning(v),
                        )
                    })
                    .collect(),
            ),
        }
    }
    let p = Project::new();
    let base = p.compile()["ir"].clone();
    assert!(!base.is_null());
    let texts = [
        "on",
        "off",
        "file://literal",
        "a: b # literal",
        "한글 😀 é",
        "line one\nline two\n",
        "back\\slash and \"quote\"",
        " leading and trailing ",
    ];
    // Keep all eight text forms in the push/PR sample. Local and release runs stay exhaustive.
    let cases = if std::env::var("PLUGNESS_CI_SAMPLE").as_deref() == Ok("1") {
        32
    } else {
        1000
    };
    let completed = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for worker in 0..4 {
            let base = &base;
            let texts = &texts;
            let completed = &completed;
            scope.spawn(move || {
                for seed in (worker..cases).step_by(4) {
                    let mut ir = base.clone();
                    let resources = ir["resources"].as_array_mut().unwrap();
                    let bp = resources
                        .iter_mut()
                        .find(|r| r["kind"] == "Blueprint")
                        .unwrap();
                    bp["spec"]["instructions"] =
                        json!(format!("{} {seed}", texts[seed % texts.len()]));
                    bp["spec"]["purpose"] = json!(format!("property case {seed}"));
                    bp["origin"]["spec.purpose"] = bp["origin"]["spec.instructions"].clone();
                    let exported =
                        crate::tools::export(&ir).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
                    assert_eq!(
                        exported,
                        crate::tools::export(&ir).unwrap(),
                        "deterministic seed {seed}"
                    );
                    for file in exported["files"].as_array().unwrap() {
                        let canonical = file["content"].as_str().unwrap();
                        let mut variant = String::from("# property leading\n\n");
                        for line in canonical.lines() {
                            let indent = line.len() - line.trim_start_matches(' ').len();
                            variant.push_str(&" ".repeat(indent * 2));
                            variant.push_str(&line[indent..]);
                            variant.push('\n');
                        }
                        variant.push_str("\n# property trailing\n");
                        if seed % 2 == 0 {
                            variant = variant.replace('\n', "\r\n");
                        }
                        let formatted = iac_tools::yaml::format(variant.as_bytes()).unwrap();
                        assert_eq!(
                            iac_tools::yaml::format(formatted.as_bytes()).unwrap(),
                            formatted,
                            "fmt fixedpoint seed {seed}"
                        );
                        assert!(
                            formatted.contains("# property leading")
                                && formatted.contains("# property trailing")
                        );
                        let before = iac_syntax::parse(variant.as_bytes());
                        let after = iac_syntax::parse(formatted.as_bytes());
                        assert!(before.is_valid() && after.is_valid(), "parse seed {seed}");
                        assert_eq!(
                            before.documents.iter().map(meaning).collect::<Vec<_>>(),
                            after.documents.iter().map(meaning).collect::<Vec<_>>(),
                            "fmt meaning seed {seed}"
                        );
                    }
                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    if done % 100 == 0 {
                        eprintln!("fmt/export property cases completed: {done}/{cases}");
                    }
                }
            });
        }
    });
    assert_eq!(completed.load(Ordering::Relaxed), cases);
}
#[test]
fn yf_cnv_all_fifteen_kinds_literal_references_opaque_json_and_ontology_origins() {
    let specs = [
        (
            "Project",
            json!({"domains":[{"id":"default"}],"default_domain":"default","classes":{"standard":{"model":"m","max_turns":20}}}),
        ),
        (
            "Blueprint",
            json!({"instructions":"file://not-a-file","tools":[]}),
        ),
        ("Policy", json!({"rules":[]})),
        ("Shield", json!({})),
        ("Brief", json!({"template":"file://not-a-template"})),
        (
            "Check",
            json!({"schema":{"type":"object","properties":{"$append":{"type":"string","description":"file://literal"}}}}),
        ),
        (
            "Connector",
            json!({"type":"command","tools":[{"name":"run","description":"fixture","returns":["stdout"],"input":{"type":"object"},"argv":["echo"]}]}),
        ),
        ("Egress", json!({"allow":[]})),
        ("Routes", json!({})),
        (
            "Budget",
            json!({"limits":{"session_usd":"1"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"1"}}}}),
        ),
        ("Operations", json!({})),
        (
            "Knowledge",
            json!({"sources":[{"id":"files","paths":["**"]}]}),
        ),
        ("Cache", json!({"task_types":["review"]})),
        ("Watch", json!({})),
        (
            "Extension",
            json!({"type":"rule","run":["worker"],"timeout":"1s","protocol":1}),
        ),
    ];
    let ir = json!({"irVersion":crate::IR_VERSION,"frontend":{"name":"onto","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[{"path":"model.ttl","sha256":"b".repeat(64)}],"resources":specs.into_iter().map(|(kind,spec)|json!({"kind":kind,"name":"sample","spec":spec,"origin":{"spec":{"layer":"project","source":"model.ttl","line":1,"subject":"https://example.org/sample"}}})).collect::<Vec<_>>()});
    let result = crate::tools::export(&ir).unwrap();
    assert_eq!(result["files"].as_array().unwrap().len(), 15);
    let target = Project::new();
    // Write only the returned files into an otherwise fresh project, then use
    // the real Loader (including file-reference handling) for the second check.
    fs::remove_file(target.0.join(".plugness/blueprints/coder.yaml")).unwrap();
    for f in result["files"].as_array().unwrap() {
        let content = f["content"].as_str().unwrap();
        assert_eq!(
            iac_tools::yaml::format(content.as_bytes()).unwrap(),
            content
        );
        target.write(f["path"].as_str().unwrap(), content);
    }
    let compiled = target.compile();
    assert!(!compiled["ir"].is_null(), "{compiled}");
    assert_eq!(
        iac_tools::export::resource_values(&ir),
        iac_tools::export::resource_values(&compiled["ir"])
    );
}
#[test]
fn yf_tls_fmt_readonly_invalid_discovery_and_migration() {
    let p = Project::new();
    let text = fs::read_to_string(p.0.join("plugness.yaml"))
        .unwrap()
        .replace("\n", "\r\n");
    p.write("plugness.yaml", &text);
    let before = fs::read(p.0.join("plugness.yaml")).unwrap();
    let result =
        crate::tools::format(&p.0, json!({"files":[]}).as_object().unwrap(), false).unwrap();
    assert!(
        result["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["changed"] == true)
    );
    assert_eq!(fs::read(p.0.join("plugness.yaml")).unwrap(), before);
    p.write(".plugness/checks/broken.yaml", "spec: [\n");
    let result =
        crate::tools::format(&p.0, json!({"files":[]}).as_object().unwrap(), false).unwrap();
    assert!(
        result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["file"] == ".plugness/checks/broken.yaml")
    );
    assert!(
        result["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["path"] == ".plugness/checks/broken.yaml"
                && c["changed"] == false
                && c["content"].is_null())
    );
    let no_op = crate::tools::format(
        &p.0,
        json!({"files":["plugness.yaml"],"targetVersion":"plugness/v1alpha1"})
            .as_object()
            .unwrap(),
        true,
    )
    .unwrap();
    assert_eq!(no_op, json!({"plan":[],"diagnostics":[]}));
    assert_eq!(
        crate::tools::format(
            &p.0,
            json!({"files":[],"targetVersion":"bad"})
                .as_object()
                .unwrap(),
            true
        )
        .unwrap_err()
        .reason,
        "unknown_target"
    );
}
#[test]
fn yf_fep_03_04_05_09_10_14_complete_ir_and_fresh_reads() {
    let p = Project::new();
    let first = p.compile();
    assert!(!first["ir"].is_null(), "{first}");
    assert_eq!(first, p.compile());
    assert!(plugness_ir::document::schema_errors(&first["ir"]).is_empty());
    assert!(
        first["ir"]["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["path"] == "plugness:pack/starter@1")
    );
    let normalized = plugness_ir::document::normalize(&first["ir"]).unwrap();
    assert!(!normalized.defaults.is_empty());
    let mut params = p.params();
    params.blueprint = Some("coder".into());
    params.domain = Some("default".into());
    assert_eq!(
        compile(&params, &"a".repeat(64)).unwrap()["ir"]["resources"],
        first["ir"]["resources"]
    );
    params.domain = Some("absent".into());
    let invalid = compile(&params, &"a".repeat(64)).unwrap();
    assert!(invalid["ir"].is_null());
    assert!(
        invalid["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "PLG-4004")
    );
    p.write(".plugness/blueprints/coder.yaml","apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: coder}\nspec: {instructions: Changed, tools: [Read]}\n");
    let changed = p.compile();
    assert!(!changed["ir"].is_null(), "{changed}");
    assert_ne!(first["ir"]["resources"], changed["ir"]["resources"]);
}
#[test]
fn yf_dgn_07_schema_aggregation_precedes_references() {
    let p = Project::new();
    for name in ["a", "b"] {
        p.write(&format!(".plugness/blueprints/{name}.yaml"),&format!("apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {{name: {name}}}\nspec: {{instructions: x, tools: [Read], typo: true, policy: [missing]}}\n"));
    }
    let result = p.compile();
    assert!(result["ir"].is_null());
    let ds = result["diagnostics"].as_array().unwrap();
    assert_eq!(ds.len(), 2, "{result}");
    assert!(ds.iter().all(|d| d["code"] == "PLG-3104"));
    assert!(
        ds.iter()
            .all(|d| d["resource"].is_object() && d["origin"].is_object())
    );
}
#[test]
fn yf_fep_06_ir_bounds_are_frontend_diagnostics() {
    assert_eq!(
        ir_limit(&json!({"resources":vec![Value::Null;2049]})),
        Some(("ir_resources", 2049, 2048))
    );
    let mut deep = Value::Null;
    for _ in 0..33 {
        deep = json!([deep]);
    }
    assert_eq!(ir_limit(&deep), Some(("ir_depth", 33, 32)));
    let big = json!({"resources":[],"text":"x".repeat(8388608)});
    assert_eq!(ir_limit(&big).unwrap().0, "ir_bytes");
    let project = Project::new();
    for group in 0..8 {
        let mut shields = String::new();
        for index in 0..256 {
            let n = group * 256 + index;
            shields.push_str(&format!("---\napiVersion: plugness/v1alpha1\nkind: Shield\nmetadata: {{name: s-{n}}}\nspec: {{}}\n"));
        }
        project.write(&format!(".plugness/shields/many-{group}.yaml"), &shields);
    }
    let result = project.compile();
    assert!(result["ir"].is_null(), "{result}");
    assert!(
        result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "PLG-2006"
                && d["message"].as_str().unwrap().contains("ir_resources")),
        "{result}"
    );
}
#[test]
fn yf_fep_09_two_hundred_generated_projects_are_deterministic() {
    let p = Project::new();
    let cases = if std::env::var("PLUGNESS_CI_SAMPLE").as_deref() == Ok("1") {
        12
    } else {
        200
    };
    for n in 0..cases {
        p.write(".plugness/blueprints/coder.yaml",&format!("apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {{name: coder}}\nspec: {{instructions: 'case-{n}', tools: [Read]}}\n"));
        let first = p.compile();
        assert!(!first["ir"].is_null(), "{first}");
        assert_eq!(first, p.compile());
    }
}

#[test]
fn yf_dgn_07_generated_names_preserve_reference_phase() {
    let p = Project::new();
    p.write(".plugness/blueprints/coder.yaml", &json!({
        "apiVersion":"plugness/v1alpha1","kind":"Blueprint","metadata":{"name":"coder"},
        "spec":{"instructions":"Task","tools":["Read"],"shield":["coder-rules"],
            "rules":[{"id":"shield","when":"on_input","apply":{"shield":{"input":{"patterns":[]}}}}]}
    }).to_string());
    let result = p.compile();
    assert!(!result["ir"].is_null(), "{result}");
    p.write(".plugness/blueprints/coder.yaml", &json!({
        "apiVersion":"plugness/v1alpha1","kind":"Blueprint","metadata":{"name":"coder"},
        "spec":{"instructions":"Task","tools":["Read"],"check":"coder-output",
            "rules":[{"id":"a","when":"before_tool","apply":{"guardrails":{"file_access":"read_only"}}},
                {"id":"b","when":"before_tool","apply":{"guardrails":{"file_access":"workcell"}}}]}
    }).to_string());
    let result = p.compile();
    assert!(result["ir"].is_null());
    let errors = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == "error")
        .collect::<Vec<_>>();
    assert_eq!(errors.len(), 1, "{result}");
    assert_eq!(errors[0]["code"], "PLG-4001", "{result}");
}
#[test]
fn yf_dgn_02_08_10_run_and_duplicate_positions_survive_wire() {
    let p = Project::new();
    let mut params = p.params();
    params.blueprint = Some("coder".into());
    params.sets = vec!["spec.tools=42".into()];
    let result = compile(&params, &"a".repeat(64)).unwrap();
    assert!(result["ir"].is_null());
    let d = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["severity"] == "error")
        .unwrap();
    assert_eq!(d["resource"], json!({"kind":"Blueprint","name":"coder"}));
    assert!(d["file"].is_null() && d["line"].is_null() && d["column"].is_null());
    assert_eq!(d["origin"]["layer"], "run");
    assert!(d["message"].as_str().unwrap().contains("argument 0"));
    p.write(".plugness/blueprints/duplicate.yaml","apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: coder}\nspec: {instructions: other, tools: [Read]}\n");
    let result = p.compile();
    assert!(
        result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "PLG-4002" && d["file"] == ".plugness/blueprints/duplicate.yaml")
    );
}
#[test]
fn yf_dgn_07_references_precede_rule_conflicts() {
    let p = Project::new();
    p.write(".plugness/blueprints/coder.yaml","apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: coder}\nspec:\n  instructions: Work\n  tools: [Read]\n  policy: [missing-a, missing-b]\n  rules:\n    - id: first\n      when: before_assignment\n      apply: {guardrails: {file_access: read_only}}\n    - id: second\n      when: before_assignment\n      apply: {guardrails: {file_access: workcell}}\n");
    let result = p.compile();
    let errors: Vec<_> = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert_eq!(errors.len(), 2, "{result}");
    assert!(errors.iter().all(|d| d["code"] == "PLG-4001"));
}

#[test]
fn yf_dgn_09_shared_check_warning_keeps_valid_ir() {
    let p = Project::new();
    p.write(".plugness/blueprints/coder.yaml","apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: coder}\nspec:\n  instructions: Work\n  tools: [Read]\n  check: shared\n  rules:\n    - id: fields\n      when: on_complete\n      apply: {output: {required_fields: [new]}}\n");
    p.write(".plugness/blueprints/other.yaml","apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: other}\nspec: {instructions: Work, tools: [Read], check: shared}\n");
    p.write(".plugness/checks/shared.yaml","apiVersion: plugness/v1alpha1\nkind: Check\nmetadata: {name: shared}\nspec: {schema: {type: object}}\n");
    let result = p.compile();
    assert!(!result["ir"].is_null(), "{result}");
    assert!(
        result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "PLG-5004" && d["severity"] == "warning")
    );
}
#[test]
fn yf_gld_03_resources_and_inputs_do_not_depend_on_absolute_root() {
    let first = Project::new();
    let second = Project::new();
    let a = first.compile();
    let b = second.compile();
    assert!(!a["ir"].is_null() && !b["ir"].is_null());
    assert_eq!(a["ir"]["resources"], b["ir"]["resources"]);
    assert_eq!(a["ir"]["inputs"], b["ir"]["inputs"]);
    assert!(
        !serde_json::to_string(&a["ir"]["resources"])
            .unwrap()
            .contains(&first.0.to_string_lossy().to_string())
    );
}
