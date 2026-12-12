use super::*;
fn request(method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":"request","method":method,"params":params})
}
fn handshake() -> Value {
    request(
        "handshake",
        json!({"protocol":1,"irVersions":[IR_VERSION],"core":{"name":"plugness","version":"0.1.0"}}),
    )
}
fn server() -> Server {
    Server::new().unwrap()
}
fn mock_compile(params: &CompileParams, hash: &str) -> Result<Value, RpcError> {
    Ok(json!({"root":params.root,"hash":hash,"sets":params.sets}))
}
#[test]
fn yf_fep_01_02_handshake_gate_and_truthful_capabilities() {
    let mut server = server();
    assert_eq!(
        server.handle(&request(
            "detect",
            json!({"root":std::env::current_dir().unwrap()})
        ))["error"]["code"],
        -32001
    );
    assert_eq!(
        server.handle(&request("handshake", json!({})))["error"]["code"],
        -32602
    );
    let result = server.handle(&handshake());
    assert_eq!(result["result"]["name"], "yaml");
    assert_eq!(
        result["result"]["capabilities"],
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
    assert_eq!(result["id"], "request");
    let mut mismatch = handshake();
    mismatch["params"]["protocol"] = json!(900);
    assert_eq!(
        server.handle(&mismatch)["result"]["protocol"],
        1,
        "core decides mismatch"
    );
    assert_eq!(
        server.handle(&request("query", json!({})))["error"]["code"],
        -32601
    );
}
#[test]
fn yf_fep_03_closed_compile_params_and_exact_types() {
    let path = std::env::current_dir().unwrap();
    let params = compile_params(&json!({"root":path})).unwrap();
    assert!(params.domain.is_none() && params.blueprint.is_none() && params.sets.is_empty());
    for bad in [
        json!({"root":"relative"}),
        json!({"root":path,"extra":1}),
        json!({"root":path,"selector":null}),
        json!({"root":path,"selector":{"other":1}}),
        json!({"root":path,"selector":{"domain":1}}),
        json!({"root":path,"args":{"set":[1]}}),
        json!({"root":path,"args":{"other":[]}}),
        json!({"root":path,"args":[]} ),
    ] {
        assert_eq!(compile_params(&bad).unwrap_err().code, -32602, "{bad}");
    }
    let params=compile_params(&json!({"root":path,"selector":{"blueprint":"a","domain":"b"},"args":{"set":["spec.class=x"]}})).unwrap();
    assert_eq!(params.blueprint.as_deref(), Some("a"));
    assert_eq!(params.domain.as_deref(), Some("b"));
    assert_eq!(params.sets, ["spec.class=x"]);
}

#[test]
fn yf_pck_16_17_read_only_pack_methods_validate_params() {
    let mut server = server();
    server.handle(&handshake());
    let listed = server.handle(&request("packs.list", json!({})));
    assert_eq!(listed["result"]["packs"].as_array().unwrap().len(), 6);
    for params in [
        json!({}),
        json!({"name":1}),
        json!({"name":"starter","version":"1"}),
        json!({"name":"starter","version":null}),
        json!({"name":"starter","extra":1}),
    ] {
        assert_eq!(
            server.handle(&request("packs.show", params))["error"]["data"]["reason"],
            "invalid_params"
        );
    }
    assert_eq!(
        server.handle(&request("packs.list", json!({"root":"."})))["error"]["code"],
        -32602
    );
    for params in [
        json!({"name":"missing"}),
        json!({"name":"starter","version":0}),
        json!({"name":"starter","version":999}),
    ] {
        let result = server.handle(&request("packs.show", params));
        assert_eq!(result["error"]["code"], -32602);
        assert_eq!(result["error"]["data"]["reason"], "unknown_pack");
    }
    assert_eq!(
        server.handle(&request("packs.show", json!({"name":"starter"})))["result"],
        server.handle(&request(
            "packs.show",
            json!({"name":"starter","version":1})
        ))["result"]
    );
}
#[test]
fn yf_fep_04_executable_hash_cached_and_read_failure_is_protocol_fault() {
    let mut server = server();
    server.compiler = mock_compile;
    server.handle(&handshake());
    let params = json!({"root":std::env::current_dir().unwrap()});
    let first = server.handle(&request("compile", params.clone()));
    let hash = first["result"]["hash"].as_str().unwrap();
    assert_eq!(hash.len(), 64);
    assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
    server.executable = PathBuf::from("missing-test-executable-never-created");
    assert_eq!(server.handle(&request("compile", params.clone())), first);
    server.binary_hash = None;
    assert_eq!(
        server.handle(&request("compile", params))["error"]["data"]["reason"],
        "frontend_failure"
    );
    assert!(server.handle(&handshake()).get("result").is_some());
}
#[test]
fn yf_fep_07_framing_bad_json_ids_and_eof_recovery() {
    let mut server = server();
    let mut bytes = b"invalid\n".to_vec();
    bytes.extend(serde_json::to_vec(&handshake()).unwrap());
    bytes.push(b'\n');
    bytes.extend(b"[]\n{\"jsonrpc\":\"2.0\",\"method\":\"compile\"}\n");
    let mut output = Vec::new();
    serve(io::Cursor::new(bytes), &mut output, &mut server).unwrap();
    let results: Vec<Value> = std::str::from_utf8(&output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(results.len(), 4);
    assert_eq!(results[0]["error"]["code"], -32700);
    assert!(results[1].get("result").is_some());
    assert_eq!(results[2]["error"]["code"], -32600);
    assert_eq!(results[3]["error"]["code"], -32600);
    assert!(output.ends_with(b"\n"));
    for invalid in [
        json!({"jsonrpc":"2.0","id":null,"method":"handshake"}),
        json!({"jsonrpc":"2.0","id":1.5,"method":"handshake"}),
        json!({"id":1,"method":"handshake"}),
    ] {
        assert_eq!(server.handle(&invalid)["error"]["code"], -32600);
    }
}
#[test]
fn yf_fep_11_panic_is_caught_and_next_request_works() {
    let mut server = server();
    server.handle(&handshake());
    server.binary_hash = Some("0".repeat(64));
    server.compiler = |_, _| panic!("injected request panic");
    let response = server.handle(&request(
        "compile",
        json!({"root":std::env::current_dir().unwrap()}),
    ));
    assert_eq!(response["error"]["code"], -32004);
    assert_eq!(response["error"]["data"]["reason"], "frontend_failure");
    assert!(server.handle(&handshake()).get("result").is_some());
}
#[test]
fn yf_fep_01_tls_01_init_only_returns_seven_file_plans() {
    let mut server = server();
    server.handle(&handshake());
    server.init_root = PathBuf::from("My Project");
    for preset in PRESETS {
        let result = server.handle(&request("init", json!({"preset":preset})));
        let files = result["result"]["files"].as_array().unwrap();
        assert!(!files.is_empty());
        assert!(!files.iter().any(|f| f["path"] == ".plugness/packs.lock"));
        let entry = files.iter().find(|f| f["path"] == "plugness.yaml").unwrap();
        assert!(entry["content"].as_str().unwrap().contains("my-project"));
    }
    let bad = server.handle(&request("init", json!({"preset":"../bad"})));
    assert_eq!(bad["error"]["code"], -32602);
    assert_eq!(bad["error"]["data"]["available"], json!(PRESETS));
}
#[test]
fn yf_fep_07_bounded_line_discards_and_recovers_without_unbounded_allocation() {
    let mut input = vec![b'x'; 1024];
    input.push(b'\n');
    input.extend(serde_json::to_vec(&handshake()).unwrap());
    input.push(b'\n');
    input.extend(b"{}");
    let mut output = Vec::new();
    serve_bounded(
        io::BufReader::with_capacity(7, io::Cursor::new(input)),
        &mut output,
        &mut server(),
        256,
    )
    .unwrap();
    let rows: Vec<Value> = std::str::from_utf8(&output)
        .unwrap()
        .lines()
        .map(|row| serde_json::from_str(row).unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["error"]["code"], -32600);
    assert!(rows[1].get("result").is_some());
    assert_eq!(rows[2]["error"]["code"], -32600);
}

#[test]
fn yf_fep_07_duplicate_json_members_are_rejected_before_dispatch() {
    let mut bytes = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"id\":2,\"method\":\"handshake\"}\n".to_vec();
    bytes.extend(serde_json::to_vec(&handshake()).unwrap());
    bytes.push(b'\n');
    let mut output = Vec::new();
    serve(io::Cursor::new(bytes), &mut output, &mut server()).unwrap();
    let rows: Vec<Value> = std::str::from_utf8(&output)
        .unwrap()
        .lines()
        .map(|row| serde_json::from_str(row).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["error"]["code"], -32700);
    assert!(rows[0]["id"].is_null());
    assert!(rows[1].get("result").is_some());
}

#[test]
fn packs_eject_fep_returns_exact_dependency_file_plan_and_closed_errors() {
    let mut server = server();
    assert_eq!(
        server.handle(&request("packs.eject", json!({"name":"reviewer"})))["error"]["code"],
        -32001
    );
    server.handle(&handshake());
    for name in ["reviewer", "starter"] {
        let reply = server.handle(&request("packs.eject", json!({"name":name,"version":1})));
        let expected = iac_packs::presentation::eject(iac_packs::bundled(), name, Some(1)).unwrap();
        assert_eq!(
            reply["result"]["files"],
            json!(
                expected
                    .into_iter()
                    .map(|f| json!({"path":f.path,"content":f.content}))
                    .collect::<Vec<_>>()
            )
        );
    }
    for params in [
        json!({}),
        json!({"name":"reviewer","version":"1"}),
        json!({"name":"reviewer","version":1.5}),
        json!({"name":"reviewer","overwrite":true}),
    ] {
        assert_eq!(
            server.handle(&request("packs.eject", params))["error"]["code"],
            -32602
        );
    }
    for params in [
        json!({"name":"missing"}),
        json!({"name":"reviewer","version":999}),
        json!({"name":"reviewer","version":-1}),
    ] {
        assert_eq!(
            server.handle(&request("packs.eject", params))["error"]["data"]["reason"],
            "unknown_pack"
        );
    }
}
