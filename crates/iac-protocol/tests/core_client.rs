use plugness_core::{
    frontend_launch,
    frontend_lock::Lock,
    frontend_process::{Limits, Process},
    frontend_reproduce,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[test]
fn yf_fep_01_04_08_09_core_client_accepts_real_yaml_and_reproduces() {
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-frontend-yaml"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock=Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"yaml","version":iac_protocol::VERSION,"platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    let entry = lock.entry("yaml", iac_protocol::VERSION, platform).unwrap();
    for name in ["minimal-project", "code-worker-basic", "readonly-reviewer"] {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../conformance/yaml/scenarios")
            .join(name)
            .canonicalize()
            .unwrap();
        let result = frontend_reproduce::check(
            entry,
            executable,
            &root,
            "0.1.0",
            json!({"root":root}),
            Limits::default(),
        )
        .unwrap();
        assert_eq!(
            result.runs[0].ir.as_ref().unwrap()["frontend"]["binarySha256"],
            hash
        );
        assert!(result.runs.iter().all(|r| r.schema_errors.is_empty()));
        let normalized =
            plugness_ir::document::normalize(result.runs[0].ir.as_ref().unwrap()).unwrap();
        assert!(!normalized.value["resources"].as_array().unwrap().is_empty());
        let mut process = Process::spawn(entry, executable, &root, Limits::default()).unwrap();
        process.handshake("0.1.0").unwrap();
        assert_eq!(
            process
                .detect(json!({"root":root}))
                .unwrap()
                .unwrap()
                .as_str(),
            "plugness.yaml"
        );
        let invalid = process
            .compile(json!({"root":root,"selector":{"domain":"missing"}}))
            .unwrap();
        assert!(invalid.ir.is_none());
        assert!(invalid.diagnostics.iter().any(|d| d["code"] == "PLG-4004"));
        assert!(process.compile(json!({"root":root})).unwrap().ir.is_some());
        process.shutdown().unwrap();
    }
}
