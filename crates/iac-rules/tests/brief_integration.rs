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
fn yf_brf_08_11_13_merged_template_and_project_instance() {
    let mut files = base(vec![], vec![]);
    files.push((
        ".plugness/briefs/template.yaml".into(),
        doc(
            "Brief",
            "review-task",
            json!({"template":"Task {{task_id}}: {{goal}}"}),
        ),
    ));
    files.push((".plugness/briefs/job.yaml".into(),doc("Brief","job",json!({"from":"review-task","values":{"task_id":"t1","goal":"Review","done_criteria":["Checked"],"base_commit":"HEAD"}}))));
    let out = execute(&files, &[]).unwrap();
    assert_eq!(
        resource(&out, "Brief", "job").spec["values"]["base_commit"],
        "HEAD"
    );
    let mut bad = files.clone();
    bad.last_mut().unwrap().1 = doc(
        "Brief",
        "job",
        json!({"from":"review-task","values":{"task_id":"t1","done_criteria":["Checked"],"base_commit":"HEAD"}}),
    );
    let errors = execute(&bad, &[]).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-3105" && e.key_path == "spec.values.goal"),
        "{errors:?}"
    );
}
#[test]
fn yf_brf_04_08_12_rules_generated_template_renders_exactly() {
    let mut files = base(
        vec![],
        vec![rule(
            "brief",
            "before_assignment",
            json!({"context":{"references":[]}}),
        )],
    );
    files.push((".plugness/briefs/job.yaml".into(),doc("Brief","job",json!({"from":"coder-brief","values":{"task_id":"t1","goal":"Review {{literal}}","done_criteria":["One","Two"],"base_commit":"HEAD"}}))));
    let out = execute(&files, &[]).unwrap();
    let template = &resource(&out, "Brief", "coder-brief").spec;
    let values = resource(&out, "Brief", "job").spec["values"]
        .as_object()
        .unwrap();
    let rendered = iac_tools::brief::render(
        template["template"].as_str().unwrap(),
        &["base_commit", "done_criteria", "goal", "task_id"],
        &[],
        values,
    )
    .unwrap();
    assert_eq!(
        rendered,
        "Task t1: Review {{literal}}\nBase commit: HEAD\nDone criteria:\n- One\n- Two\n"
    );
}
#[test]
fn yf_brf_01_03_07_09_template_validation_survives_full_merge() {
    for (spec, code) in [
        (json!({"optional":["hint"]}), "PLG-3114"),
        (json!({"template":"{{else}}"}), "PLG-3107"),
        (json!({"template":"{{this}}"}), "PLG-3107"),
        (
            json!({"template":"x","from":"review-task","values":{}}),
            "PLG-3114",
        ),
        (json!({"template":"x","required":["goal"]}), "PLG-3107"),
    ] {
        let mut files = base(vec![], vec![]);
        files.push((
            ".plugness/briefs/template.yaml".into(),
            doc("Brief", "custom", spec),
        ));
        let errors = execute(&files, &[]).unwrap_err();
        assert!(errors.iter().any(|e| e.code == code), "{errors:?}");
    }
    let mut files = base(vec![], vec![]);
    files.push((
        ".plugness/briefs/template.yaml".into(),
        doc(
            "Brief",
            "custom",
            json!({"template":"\\{{literal}} {{undeclared}}"}),
        ),
    ));
    assert!(
        execute(&files, &[]).is_ok(),
        "undeclared template variables defer to core CHK-6017"
    );
}
#[test]
fn yf_brf_01_02_03_core_frontend_grammar_agree() {
    let tags = [
        "goal",
        "this",
        "else",
        "#if goal",
        "#if else",
        "#ifgoal",
        "#each done_criteria",
        "#each this",
        "/each",
        "/if",
        " /if ",
        "x.y",
        "! comment",
        "> partial",
        "{goal",
        " goal ",
        "\ngoal",
        "#if\tgoal",
    ];
    for tag in tags {
        for (prefix, suffix) in [
            ("", ""),
            ("{{#each done_criteria}}", "{{/each}}"),
            ("{{#if goal}}", "{{/if}}"),
            ("\\", ""),
        ] {
            let source = format!("{prefix}{{{{{tag}}}}}{suffix}");
            let frontend = iac_model::brief_template::parse(&source).is_ok();
            let core =
                plugness_ir::schema::validate_spec("Brief", "t", &json!({"template":source}))
                    .unwrap()
                    .is_empty();
            assert_eq!(frontend, core, "{source}");
        }
    }
}

#[test]
fn yf_brf_08_10_11_13_loader_checks_each_instance_file() {
    use std::{fs, path::PathBuf};
    let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&parent).unwrap();
    let parent = parent.canonicalize().unwrap();
    let root = parent.join(format!("brief-instance-{}", std::process::id()));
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
    let mut files = base(vec![], vec![]);
    files.push((
        ".plugness/briefs/template.yaml".into(),
        doc("Brief", "t", json!({"template":"{{goal}}"})),
    ));
    files.push((".plugness/briefs/job.yaml".into(),"apiVersion: plugness/v1alpha1\nkind: Brief\nmetadata: {name: job}\nspec:\n  from: t\n  values:\n    task_id: \"123\"\n    goal: Review\n    done_criteria: [Done]\n    base_commit: HEAD\n".into()));
    for (path, text) in &files {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let resolve = || {
        let loaded = iac_loader::load(&root).unwrap();
        let prepared = prepare(bundled(), &loaded).unwrap();
        iac_merge::resolve(
            &prepared,
            bundled(),
            Some("coder"),
            &[],
            Some(&iac_rules::Compiler),
        )
    };
    let output = resolve().unwrap();
    assert_eq!(
        resource(&output, "Brief", "job").spec["values"]["task_id"],
        "123"
    );
    assert_eq!(
        resource(&output, "Brief", "job").spec["values"]["base_commit"],
        "HEAD"
    );
    let file = root.join(".plugness/briefs/job.yaml");
    fs::write(
        &file,
        files
            .last()
            .unwrap()
            .1
            .replace("task_id: \"123\"", "task_id: 123"),
    )
    .unwrap();
    assert!(
        resolve()
            .unwrap_err()
            .iter()
            .any(|e| e.code == "PLG-3106" && e.key_path == "spec.values.task_id")
    );
    fs::write(
        &file,
        files.last().unwrap().1.replace("    goal: Review\n", ""),
    )
    .unwrap();
    assert!(
        resolve()
            .unwrap_err()
            .iter()
            .any(|e| e.code == "PLG-3105" && e.key_path == "spec.values.goal")
    );
}
