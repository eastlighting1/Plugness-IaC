use super::*;
fn spec(source: &str) -> Node {
    let mut parsed = iac_syntax::parse(source.as_bytes());
    assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
    parsed.documents.remove(0)
}
fn validate(kind: &str, source: &str, fragment: bool) -> Result<Value, Vec<Diagnostic>> {
    validate_named_spec(kind, "test", &spec(source), "fixture.yaml", fragment)
}

#[test]
fn yf_env_09_nested_unknown_key_uses_source_key_and_osa_hint() {
    let errors = validate(
        "Blueprint",
        "instructions: hi\ntools: [Read]\nfence:\n  toools: true\n",
        false,
    )
    .unwrap_err();
    let error = errors.iter().find(|e| e.code == "PLG-3104").unwrap();
    assert_eq!((error.position.line, error.position.column), (4, 3));
    assert!(error.hint.as_ref().unwrap().starts_with("valid keys:"));
    let errors = validate("Blueprint", "instructions: hi\ntoools: [Read]\n", false).unwrap_err();
    assert_eq!(
        errors
            .iter()
            .find(|e| e.code == "PLG-3104")
            .unwrap()
            .hint
            .as_deref(),
        Some("did you mean \"tools\"?")
    );
}
#[test]
fn yf_env_14_list_operations_preserve_data_and_validate_both_halves() {
    assert!(validate("Policy","rules: {$append: [{id: x, tool: Read, decide: allow}, {id: x, tool: Read, decide: deny}]}",false).is_ok());
    let result = validate(
        "Blueprint",
        "instructions: hi\ntools: {$prepend: [Read], $append: [Grep]}",
        false,
    )
    .unwrap();
    assert_eq!(
        result["tools"],
        serde_json::json!({"$prepend":["Read"],"$append":["Grep"]})
    );
    assert!(
        result.get("class").is_none(),
        "core defaults must not leak into surface"
    );
    assert!(validate("Blueprint", "instructions: hi\ntools: {$append: []}", false).is_ok());
    let errors = validate(
        "Blueprint",
        "instructions: hi\ntools:\n  $append: [23]\n",
        false,
    )
    .unwrap_err();
    let wrong = errors.iter().find(|e| e.code == "PLG-3106").unwrap();
    assert_eq!((wrong.position.line, wrong.position.column), (3, 13));
    let repeated = validate(
        "Blueprint",
        "instructions: hi\ntools: {$prepend: [Read], $append: [Read, Read]}",
        false,
    )
    .unwrap();
    assert_eq!(
        repeated["tools"]["$append"],
        serde_json::json!(["Read", "Read"])
    );
    assert!(
        validate(
            "Blueprint",
            "instructions: hi\ntools: []\npolicy: {$append: [p, p]}",
            false
        )
        .unwrap_err()
        .iter()
        .any(|e| e.code == "PLG-3107")
    );
    assert!(
        validate(
            "Blueprint",
            "instructions: hi\ntools: []\nclass: {$append: [x]}",
            false
        )
        .unwrap_err()
        .iter()
        .any(|e| e.code == "PLG-5002")
    );
    assert!(
        validate(
            "Blueprint",
            "instructions: hi\ntools: {$append: [Read], bogus: []}",
            false
        )
        .unwrap_err()
        .iter()
        .any(|e| e.code == "PLG-3104")
    );
}

#[test]
fn yf_env_11_misspelled_list_operation_uses_surface_hint() {
    let errors = validate(
        "Blueprint",
        "instructions: hi\ntools: {append: [Read]}",
        false,
    )
    .unwrap_err();
    let error = errors.iter().find(|e| e.code == "PLG-3104").unwrap();
    assert_eq!(error.hint.as_deref(), Some("did you mean \"$append\"?"));
}

#[test]
fn yf_env_18_cross_field_diagnostic_points_at_parent_mapping() {
    let errors = validate(
        "Shield",
        "input:\n  classifier:\n    flag_threshold: 80\n    block_threshold: 20\n",
        true,
    )
    .unwrap_err();
    let error = errors.iter().find(|e| e.code == "PLG-3115").unwrap();
    assert_eq!((error.position.line, error.position.column), (3, 5));
}
#[test]
fn yf_env_16_domains_amounts_matches_and_globs_expand_before_merge() {
    let delta = validate("Project", "domains: {$append: [web]}", true).unwrap();
    assert_eq!(
        delta["domains"]["$append"][0],
        serde_json::json!({"id":"web","paths":["."]})
    );
    let result = validate("Project", "domains: [web, {id: api, paths: [api/]}]", true).unwrap();
    assert_eq!(
        result["domains"],
        serde_json::json!([{"id":"web","paths":["."]},{"id":"api","paths":["api"]}])
    );
    let result = validate("Budget", "limits: {session_usd: 2.00}", true).unwrap();
    assert_eq!(result["limits"]["session_usd"], "2.00");
    let result=validate("Policy","rules: [{id: x, tool: Read, match: {path: {glob: 'src/**'}, argv: [echo]}, decide: allow}]",false).unwrap();
    assert_eq!(
        result["rules"][0]["match"],
        serde_json::json!({"all":[{"argv":["echo"]},{"path":{"glob":["src/**"]}}]})
    );
    assert!(validate("Policy","rules: [{id: x, tool: Read, match: {all: [{argv: [echo]}], path: {within: workcell}}, decide: allow}]",false).unwrap_err().iter().any(|e|e.code=="PLG-3107"));
}
#[test]
fn yf_env_17_opaque_json_is_never_interpreted_as_surface_operations() {
    let source = "schema: {type: object, properties: {$append: {type: string}, uri: {const: 'file://literal'}}}";
    let result = validate("Check", source, false).unwrap();
    assert_eq!(result["schema"]["properties"]["$append"]["type"], "string");
    assert_eq!(
        result["schema"]["properties"]["uri"]["const"],
        "file://literal"
    );
}
#[test]
fn yf_env_18_violation_codes_positions_and_fragment_required_scope() {
    let errors = validate("Blueprint", "tools: []", false).unwrap_err();
    let missing = errors.iter().find(|e| e.code == "PLG-3105").unwrap();
    assert_eq!((missing.position.line, missing.position.column), (1, 1));
    let errors = validate(
        "Blueprint",
        "instructions: hi\ntools: []\nfence: {fs: read-only}\n",
        false,
    )
    .unwrap_err();
    assert_eq!(
        errors
            .iter()
            .find(|e| e.code == "PLG-3111")
            .unwrap()
            .hint
            .as_deref(),
        Some("did you mean \"read_only\"?")
    );
    assert!(validate("Blueprint", "tools: []", true).is_ok());
    assert!(
        validate("Blueprint", "delegate: [{}]", true)
            .unwrap_err()
            .iter()
            .any(|e| e.code == "PLG-3105")
    );
    assert!(
        validate(
            "Blueprint",
            "instructions: hi\ntools: []\ncheck: null",
            false
        )
        .unwrap_err()
        .iter()
        .any(|e| e.code == "PLG-3106" && e.hint.as_deref() == Some("omit the key"))
    );
    assert!(
        validate(
            "Blueprint",
            "instructions: hi\ntools: []\ndelegate: [{to: test, max_turns: 1}]",
            false
        )
        .unwrap_err()
        .iter()
        .any(|e| e.code == "PLG-3107")
    );
}
#[test]
fn yf_env_22_regex_dialect_and_mixed_inline_flag_hint() {
    for regex in [
        "(?i)secret",
        "(?:ab)(?i)x",
        r"(x)\1",
        r"(?=x)",
        "x++",
        "x{1001}",
    ] {
        let source = format!(
            "input: {{patterns: [{{id: x, regex: '{}', action: flag}}]}}",
            regex
        );
        let errors = validate("Shield", &source, true).unwrap_err();
        let error = errors.iter().find(|e| e.code == "PLG-3107").unwrap();
        if regex.contains("(?i)") {
            assert_eq!(
                error.hint.as_deref(),
                Some("case-insensitive patterns spell out each letter, for example [aA]")
            );
        }
    }
    assert!(
        validate(
            "Shield",
            r"input: {patterns: [{id: x, regex: '(?:ab)+\b', action: flag}]}",
            true
        )
        .is_ok()
    );
}
