use serde_json::{Value, json};
#[test]
fn yf_env_12_all_fifteen_kinds_accept_core_seeds_and_reject_field_mutations() {
    let seeds = [
        (
            "Project",
            json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}),
        ),
        ("Blueprint", json!({"instructions":"Work","tools":[]})),
        ("Policy", json!({"rules":[]})),
        ("Shield", json!({})),
        ("Brief", json!({"template":"{{goal}}"})),
        ("Check", json!({"schema":{"type":"object"}})),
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
    let validate = |kind: &str, spec: &Value| {
        let bytes = serde_json::to_vec(spec).unwrap();
        let mut parsed = iac_syntax::parse(&bytes);
        assert!(parsed.is_valid());
        iac_model::validation::validate_named_spec(
            kind,
            "sample",
            &parsed.documents.remove(0),
            "fixture.yaml",
            false,
        )
    };
    for (kind, seed) in seeds {
        assert!(
            plugness_ir::schema::validate_spec(kind, "sample", &seed)
                .unwrap()
                .is_empty(),
            "core seed {kind}"
        );
        assert!(
            validate(kind, &seed).is_ok(),
            "{kind}: {:?}",
            validate(kind, &seed)
        );
        let mut unknown = seed.clone();
        unknown["definitely_unknown"] = json!(true);
        assert!(
            validate(kind, &unknown)
                .unwrap_err()
                .iter()
                .any(|e| e.code == "PLG-3104" && e.key_path == "spec.definitely_unknown")
        );
        for field in seed.as_object().unwrap().keys() {
            let mut wrong = seed.clone();
            wrong[field] = Value::Null;
            assert!(
                validate(kind, &wrong)
                    .unwrap_err()
                    .iter()
                    .any(|e| e.code == "PLG-3106"),
                "{kind}.{field}"
            );
        }
    }
}
