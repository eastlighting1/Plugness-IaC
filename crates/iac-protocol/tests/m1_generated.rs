//! Reproduction through the actual core transport and two independently launched frontends.
use plugness_core::{
    frontend_launch, frontend_lock::Lock, frontend_process::Limits, frontend_reproduce,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
struct Fixture {
    root: PathBuf,
    parent: PathBuf,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.root.parent(), Some(self.parent.as_path()));
        assert_eq!(self.root.canonicalize().unwrap(), self.root);
        fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn yf_fep_09_tst_08_two_process_reproduction_of_200_generated_projects() {
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-frontend-yaml"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock=Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"yaml","version":iac_protocol::VERSION,"platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    let entry = lock.entry("yaml", iac_protocol::VERSION, platform).unwrap();
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&parent).unwrap();
    let parent = parent.canonicalize().unwrap();
    let root = parent.join(format!("generated-reproduce-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture { root, parent };
    fs::create_dir_all(fixture.root.join(".plugness/blueprints")).unwrap();
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/yaml/scenarios/minimal-project/.plugness/packs.lock");
    fs::copy(corpus, fixture.root.join(".plugness/packs.lock")).unwrap();
    let mut hashes = Sha256::new();
    let cases = if std::env::var("PLUGNESS_CI_SAMPLE").as_deref() == Ok("1") {
        12
    } else {
        200
    };
    for i in 0..cases {
        fs::write(fixture.root.join("plugness.yaml"),format!("apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {{name: generated-{i}}}\nspec:\n  use: [plugness:pack/starter@1]\n  domains: [main]\n")).unwrap();
        for (name, tools) in [
            (
                "a",
                if i % 2 == 0 {
                    "Read, Grep"
                } else {
                    "Grep, Read"
                },
            ),
            ("b", "Read"),
        ] {
            fs::write(fixture.root.join(format!(".plugness/blueprints/{name}.yaml")),format!("apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {{name: worker-{name}}}\nspec:\n  instructions: Generated task {i}.\n  tools: [{tools}]\n")).unwrap();
        }
        let result=frontend_reproduce::check(entry,executable,&fixture.root,"0.1.0",json!({"root":fixture.root,"selector":{"blueprint":if i%2==0{"worker-a"}else{"worker-b"},"domain":"main"}}),Limits::default()).unwrap_or_else(|error|panic!("project {i}: {error:?}"));
        assert!(
            result
                .runs
                .iter()
                .all(|r| r.schema_errors.is_empty() && r.diagnostics.is_empty())
        );
        let names = result.runs[0].ir.as_ref().unwrap()["resources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["kind"] == "Blueprint")
            .map(|r| r["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(names, ["worker-a", "worker-b"]);
        hashes.update(result.resources_hash.as_bytes());
    }
    println!(
        "generated_projects={cases} independent_frontend_processes={} aggregate_resources_sha256={:x}",
        cases * 2,
        hashes.finalize()
    );
}
