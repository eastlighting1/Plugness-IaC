use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn handshake() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"handshake","params":{"protocol":1,"irVersions":[iac_protocol::IR_VERSION],"core":{"name":"plugness","version":"0.1.0"}}})
}
struct Fixture {
    root: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&parent).unwrap();
        let parent = parent.canonicalize().unwrap();
        let root = parent.join(format!("fep-process-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for file in iac_packs::presentation::init("starter", "test-project").unwrap() {
            let path = root.join(file.path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file.content).unwrap();
        }
        Self { root, parent }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.root.parent(), Some(self.parent.as_path()));
        assert_eq!(self.root.canonicalize().unwrap(), self.root);
        fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn yf_fep_04_05_07_real_binary_stream_hash_and_clean_eof() {
    let fixture = Fixture::new();
    let exe = env!("CARGO_BIN_EXE_plugness-frontend-yaml");
    let expected_hash = format!("{:x}", Sha256::digest(fs::read(exe).unwrap()));
    let mut command = Command::new(exe);
    command
        .current_dir(&fixture.root)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in [
        "PATH",
        "SystemRoot",
        "TMPDIR",
        "TEMP",
        "TMP",
        "LANG",
        "LC_ALL",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut child = command.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let output = std::thread::spawn(move || {
        let mut data = Vec::new();
        stdout.read_to_end(&mut data).unwrap();
        data
    });
    let mut stderr = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut data = Vec::new();
        stderr.read_to_end(&mut data).unwrap();
        data
    });
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "not json").unwrap();
    for request in [
        handshake(),
        json!({"jsonrpc":"2.0","id":2,"method":"detect","params":{"root":fixture.root}}),
        json!({"jsonrpc":"2.0","id":3,"method":"compile","params":{"root":fixture.root.join("missing")}}),
        json!({"jsonrpc":"2.0","id":4,"method":"compile","params":{"root":fixture.root}}),
        json!({"jsonrpc":"2.0","id":5,"method":"packs.list","params":{}}),
        json!({"jsonrpc":"2.0","id":6,"method":"packs.show","params":{"name":"starter"}}),
        json!({"jsonrpc":"2.0","id":7,"method":"packs.show","params":{"name":"missing"}}),
        json!({"jsonrpc":"2.0","id":8,"method":"packs.eject","params":{"name":"reviewer","version":1}}),
    ] {
        serde_json::to_writer(&mut stdin, &request).unwrap();
        stdin.write_all(b"\n").unwrap();
    }
    drop(stdin);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(5) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("frontend did not exit within EOF deadline");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(status.success());
    let output = output.join().unwrap();
    let errors = errors.join().unwrap();
    assert!(errors.is_empty(), "{}", String::from_utf8_lossy(&errors));
    let rows: Vec<Value> = std::str::from_utf8(&output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 9);
    assert_eq!(
        rows[1]["result"]["capabilities"],
        json!([
            "init",
            "packs.list",
            "packs.show",
            "packs.eject",
            "fmt",
            "migrate",
            "export",
            "schema",
            "explain"
        ])
    );
    let listing = rows[5]["result"]["packs"].as_array().unwrap();
    assert_eq!(listing.len(), 6);
    let shown = &rows[6]["result"];
    assert_eq!(shown["name"], "starter");
    assert_eq!(shown["version"], 1);
    let files: Vec<_> = shown["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| iac_packs::catalog::File {
            path: f["path"].as_str().unwrap().into(),
            content: f["content"].as_str().unwrap().into(),
        })
        .collect();
    assert!(files.iter().any(|f| f.path == "pack.meta.yaml"));
    assert!(files.iter().all(|f| !f.content.contains('\r')));
    let pack = iac_packs::bundled().get("starter", Some(1)).unwrap();
    assert_eq!(files, pack.files);
    let hash = iac_packs::catalog::content_hash(
        "starter",
        1,
        &pack.descriptor.scope,
        &pack.descriptor.uses,
        &files,
    )
    .unwrap();
    assert_eq!(shown["contentSha256"], hash);
    assert_eq!(
        listing.iter().find(|p| p["name"] == "starter").unwrap()["contentSha256"],
        hash
    );
    assert_eq!(rows[7]["error"]["data"]["reason"], "unknown_pack");
    let expected =
        iac_packs::presentation::eject(iac_packs::bundled(), "reviewer", Some(1)).unwrap();
    assert_eq!(
        rows[8]["result"]["files"],
        json!(
            expected
                .into_iter()
                .map(|f| json!({"path":f.path,"content":f.content}))
                .collect::<Vec<_>>()
        )
    );
    assert!(
        !fixture.root.join(".plugness/ejected").exists(),
        "FEP returns a plan without writing files"
    );
    assert_eq!(rows[0]["error"]["code"], -32700);
    assert_eq!(rows[1]["id"], 1);
    assert_eq!(rows[2]["result"]["entry"], "plugness.yaml");
    assert!(rows[3]["result"]["ir"].is_null());
    assert!(
        rows[3]["result"]["diagnostics"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "{}",
        rows[3]
    );
    assert!(
        rows[4]["result"]["diagnostics"]
            .as_array()
            .is_some_and(|a| a.iter().all(|d| d["severity"] != "error")),
        "{}",
        rows[4]
    );
    assert_eq!(
        rows[4]["result"]["ir"]["frontend"]["binarySha256"],
        expected_hash
    );
}
