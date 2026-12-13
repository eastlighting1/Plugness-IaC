use plugness_core::{
    config_explain::Frontend,
    config_golden,
    config_tools::{self, Operation},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    bundle: PathBuf,
    dirs: Vec<PathBuf>,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-m3-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let bundle = root.join("bundle");
        fs::create_dir(&bundle).unwrap();
        let exe = Path::new(env!("CARGO_BIN_EXE_plugness-frontend-yaml"));
        let dirs = vec![exe.parent().unwrap().to_owned()];
        fs::write(bundle.join("frontends.lock"),json!({"formatVersion":1,"frontends":[{"name":"yaml","version":iac_protocol::VERSION,"platform":plugness_core::frontend_launch::platform().unwrap(),"sha256":format!("{:x}",Sha256::digest(fs::read(exe).unwrap()))}]}).to_string()).unwrap();
        fs::create_dir(bundle.join("hosts")).unwrap();
        for host in ["claude", "codex"] {
            fs::write(bundle.join(format!("hosts/{host}.yaml")),json!({"formatVersion":1,"profile":{"host":host,"manifest_version":"synthetic-v1","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536,"mechanisms":{}},"input_extractors":[],"payload_fields":{},"controlled_options":[]}).to_string()).unwrap();
        }
        Self { root, bundle, dirs }
    }
    fn tool(
        &self,
        op: Operation,
    ) -> Result<config_tools::Report, plugness_core::cli_failure::Failure> {
        config_tools::run(
            Frontend {
                project_root: &self.root,
                lock_path: &self.bundle.join("frontends.lock"),
                search_directories: &self.dirs,
                core_version: "0.1.0",
                limits: Default::default(),
            },
            op,
        )
    }
    fn golden(
        &self,
        op: config_golden::Operation,
    ) -> Result<config_golden::Report, plugness_core::cli_failure::Failure> {
        config_golden::run(
            config_golden::Context {
                root: &self.root,
                bundle: &self.bundle,
                directories: &self.dirs,
            },
            op,
        )
    }
    fn minimal(&self) {
        fs::write(self.root.join("plugness.yaml"),"apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: demo}\nspec:\n  domains: [{id: default}]\n  classes:\n    standard: {model: m, max_turns: 20}\n").unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
#[test]
fn init_accepts_empty_project_and_formatter_preserves_parse_diagnostics() {
    let f = Fixture::new();
    assert_eq!(
        f.tool(Operation::Init {
            frontend: None,
            preset: "starter".into(),
            force: false,
        })
        .unwrap()
        .exit_code,
        0
    );
    let invalid = b"kind: Project\nkind: Blueprint\n";
    fs::write(f.root.join("plugness.yaml"), invalid).unwrap();
    let error = f
        .tool(Operation::Format {
            files: vec!["plugness.yaml".into()],
            check: false,
            confirmed: true,
        })
        .err()
        .expect("invalid source must not be published");
    assert_eq!(error.exit_code, 3);
    assert!(error.diagnostics.iter().any(|d| d["code"] == "PLG-2001"));
    assert_eq!(fs::read(f.root.join("plugness.yaml")).unwrap(), invalid);
}

#[test]
fn tools_use_real_frontend_and_core_confirmation_backup_and_idempotence() {
    let f = Fixture::new();
    f.minimal();
    let path = f.root.join("plugness.yaml");
    let text = fs::read_to_string(&path).unwrap().replace(
        "apiVersion: plugness/v1alpha1\nkind: Project",
        "kind: Project\napiVersion: plugness/v1alpha1",
    );
    fs::write(path, text).unwrap();
    let before = fs::read(f.root.join("plugness.yaml")).unwrap();
    let check = f
        .tool(Operation::Format {
            files: vec![],
            check: true,
            confirmed: false,
        })
        .unwrap();
    assert_eq!(check.exit_code, 1);
    assert_eq!(fs::read(f.root.join("plugness.yaml")).unwrap(), before);
    let error = f
        .tool(Operation::Format {
            files: vec![],
            check: false,
            confirmed: false,
        })
        .err()
        .unwrap();
    assert_eq!(error.exit_code, 2);
    assert_eq!(fs::read(f.root.join("plugness.yaml")).unwrap(), before);
    let written = f
        .tool(Operation::Format {
            files: vec![],
            check: false,
            confirmed: true,
        })
        .unwrap();
    assert_eq!(written.exit_code, 0);
    assert_eq!(written.data["written"], true);
    let backup = f
        .root
        .join(written.data["backup"].as_str().unwrap())
        .join("plugness.yaml");
    assert_eq!(fs::read(backup).unwrap(), before);
    assert_eq!(
        f.tool(Operation::Format {
            files: vec![],
            check: true,
            confirmed: false
        })
        .unwrap()
        .exit_code,
        0
    );
    assert_eq!(f.tool(Operation::Schema).unwrap().exit_code, 0);
    let noop = f
        .tool(Operation::Format {
            files: vec![],
            check: false,
            confirmed: false,
        })
        .unwrap();
    assert_eq!(noop.exit_code, 0);
    assert_eq!(noop.data["written"], false);
    assert!(
        f.root
            .join(".plugness/schema/project.schema.json")
            .is_file()
    );
    assert_eq!(
        f.tool(Operation::Migrate {
            files: vec![],
            target: "plugness/v1alpha1".into(),
            write: false,
            confirmed: false
        })
        .unwrap()
        .exit_code,
        0
    );
}
#[test]
fn freeze_verify_and_convert_recompile_real_yaml() {
    let f = Fixture::new();
    f.minimal();
    let frozen = f
        .golden(config_golden::Operation::Freeze { out: None })
        .unwrap();
    assert_eq!(frozen.exit_code, 0);
    let id = frozen.data["golden_id"].as_str().unwrap().to_owned();
    assert_eq!(
        f.golden(config_golden::Operation::Verify { id: id.clone() })
            .unwrap()
            .exit_code,
        0
    );
    let converted = f
        .golden(config_golden::Operation::Convert {
            frontend: "yaml".into(),
            out: "expanded".into(),
        })
        .unwrap();
    assert_eq!(converted.data["roundtrip_verified"], true);
    assert_eq!(converted.data["snapshot_id"], frozen.data["snapshot_id"]);
    assert_eq!(
        f.golden(config_golden::Operation::Convert {
            frontend: "yaml".into(),
            out: "expanded".into()
        })
        .err()
        .unwrap()
        .exit_code,
        1
    );
    let path = f.root.join("plugness.yaml");
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("model: m,", "model: changed,");
    fs::write(path, text).unwrap();
    assert_eq!(
        f.golden(config_golden::Operation::Verify { id })
            .unwrap()
            .exit_code,
        10
    );
}

#[test]
fn export_preserves_valid_ir_without_single_domain_default() {
    let f=Fixture::new();
    let raw=json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"main"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]});
    let ir=plugness_ir::document::normalize_direct_ir(&raw,&"fixture.json".parse().unwrap()).unwrap().value;
    let lock=plugness_core::frontend_lock::Lock::load(&f.bundle.join("frontends.lock")).unwrap();
    let mut process=plugness_core::frontend_process::Process::spawn(lock.entry("yaml",iac_protocol::VERSION,plugness_core::frontend_launch::platform().unwrap()).unwrap(),Path::new(env!("CARGO_BIN_EXE_plugness-frontend-yaml")),&f.root,Default::default()).unwrap();
    process.handshake("0.1.0").unwrap();
    let files=process.file_operation(plugness_core::frontend_files::Operation::Export,json!({"ir":ir})).unwrap();
    for file in files.files {let path=f.root.join(file.path.as_str());fs::create_dir_all(path.parent().unwrap()).unwrap();fs::write(path,file.content.unwrap()).unwrap();}
    let compiled=process.compile(json!({"root":f.root})).unwrap();let actual=compiled.ir.unwrap();
    assert!(actual["resources"][0]["spec"].get("default_domain").is_none());
    assert_eq!(plugness_ir::snapshot::candidate(&actual).unwrap().id,plugness_ir::snapshot::candidate(&ir).unwrap().id);
    process.shutdown().unwrap();
}
