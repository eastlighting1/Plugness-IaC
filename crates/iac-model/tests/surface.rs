use iac_model::surface::validate_additions;
fn check(kind: &str, source: &str) -> Vec<iac_model::Diagnostic> {
    let mut parsed = iac_syntax::parse(source.as_bytes());
    assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
    validate_additions(kind, &parsed.documents.remove(0), "test.yaml")
}
fn codes(source: &str) -> Vec<&'static str> {
    check("Blueprint", source)
        .into_iter()
        .map(|d| d.code)
        .collect()
}
#[test]
fn yf_env_13_pack_reference_syntax_failure_classes_and_bounds() {
    assert!(codes("use: [plugness:pack/starter@1]").is_empty());
    assert_eq!(codes("use: [plugness:pack/starter]"), ["PLG-1101"]);
    assert_eq!(codes("use: ['https://x/p@1']"), ["PLG-1401"]);
    for source in [
        "use: []",
        "use: [plugness:pack/starter@latest]",
        "use: [plugness:pack/starter@01]",
        "use: [plugness:pack/starter@1, plugness:pack/starter@1]",
    ] {
        assert_eq!(codes(source), ["PLG-3107"], "{source}")
    }
    let references = (0..64)
        .map(|i| format!("plugness:pack/p{i}@1"))
        .collect::<Vec<_>>()
        .join(",");
    assert!(codes(&format!("use: [{references}]")).is_empty());
    assert_eq!(
        codes(&format!("use: [{references}, plugness:pack/last@1]")),
        ["PLG-3107"]
    );
}
#[test]
fn yf_env_12_include_addition_obeys_portable_paths_and_entry_limit() {
    assert!(check("Project", "include: [extra/, other.yaml]").is_empty());
    for value in ["../x", ".", "x/*", "C:/x", "NUL.yaml", "${HOME}/x"] {
        assert_eq!(
            check("Project", &format!("include: ['{value}']"))[0].code,
            "PLG-3107"
        );
    }
    assert_eq!(check("Project", "include: [null]")[0].code, "PLG-3106");
    assert_eq!(
        check("Project", "include: [null]")[0].hint.as_deref(),
        Some("omit the key")
    );
    let values = vec!["a.yaml"; 1025].join(",");
    assert_eq!(
        check("Project", &format!("include: [{values}]"))[0].code,
        "PLG-3107"
    );
}
#[test]
fn yf_env_15_rules_closed_grammar_and_target_structure() {
    let good = "rules: [{id: prepare_review, when: before_assignment, apply: {guardrails: {file_access: read_only, enforcement: required}, context: {references: ['file://docs/a.md']}, tools: {references: [Read]}, output: {required_fields: [evidence]}}}]";
    assert!(codes(good).is_empty(), "{:?}", check("Blueprint", good));
    assert_eq!(check("Project", good)[0].code, "PLG-3105");
    for (source, code) in [
        (
            "rules: [{id: ok, when: never, apply: {budget: {reference: b}}}]",
            "PLG-3111",
        ),
        (
            "rules: [{id: ok, when: before_turn, aply: {budget: {reference: b}}}]",
            "PLG-3104",
        ),
        (
            "rules: [{id: ok, when: before_turn, target: {role: x, blueprint: y}, apply: {budget: {reference: b}}}]",
            "PLG-3107",
        ),
        (
            "rules: [{id: ok, when: before_turn, apply: {budget: {reference: 3}}}]",
            "PLG-3106",
        ),
        (
            "rules: [{id: ok, when: before_turn, apply: {budget: {referenc: b}}}]",
            "PLG-3104",
        ),
    ] {
        assert!(
            codes(source).contains(&code),
            "{source}: {:?}",
            codes(source)
        );
    }
}
#[test]
fn yf_env_15_nested_apply_policy_shield_watch_use_core_constraints() {
    for source in [
        "rules: [{id: p, when: before_tool, apply: {policy: {rules: [{id: deny, tool: Write, decide: deny}]}}}]",
        "rules: [{id: s, when: on_input, apply: {shield: {references: [basic]}}}]",
    ] {
        assert!(codes(source).is_empty(), "{:?}", check("Blueprint", source));
    }
    let bad = "rules: [{id: p, when: before_tool, apply: {policy: {rules: [{id: deny, tool: Write, decide: maybe}]}}}]";
    let errors = check("Blueprint", bad);
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-3111" && e.key_path.starts_with("spec.rules[0].apply.policy")),
        "{errors:?}"
    );
    let bad = "rules: [{id: w, when: on_period, apply: {watch: {alarms: [{id: bad}]}}}]";
    assert!(codes(bad).contains(&"PLG-3105"));
}

#[test]
fn yf_env_15_rule_count_ids_and_list_operator_boundaries() {
    let rules = (0..256)
        .map(|i| format!("{{id: r{i}, when: before_turn, apply: {{budget: {{reference: b}}}}}}"))
        .collect::<Vec<_>>()
        .join(",");
    assert!(codes(&format!("rules: [{rules}]")).is_empty());
    assert!(
        codes(&format!(
            "rules: [{rules}, {{id: last, when: before_turn, apply: {{budget: {{reference: b}}}}}}]"
        ))
        .contains(&"PLG-3107")
    );
    for (length, valid) in [(40, true), (41, false)] {
        let errors = codes(&format!(
            "rules: [{{id: {}, when: before_turn, apply: {{budget: {{reference: b}}}}}}]",
            "a".repeat(length)
        ));
        assert_eq!(errors.is_empty(), valid);
    }
    assert!(codes("use: {$append: [plugness:pack/starter@1]}").is_empty());
    assert_eq!(
        codes("use: {$append: {$append: [plugness:pack/starter@1]}}"),
        ["PLG-3106"]
    );
    assert!(codes("rules: [{id: r, when: before_turn, apply: {budget: {reference: b}}}, {id: r, when: before_turn, apply: {budget: {reference: b}}}]").contains(&"PLG-3109"));
}
#[test]
fn yf_rul_05_06_phase_matrix_and_shield_direction_are_enforced() {
    let cases = [
        ("before_assignment", "tools: {references: ['Gr*']}"),
        ("before_turn", "budget: {reference: b}"),
        ("on_input", "shield: {references: [s]}"),
        ("before_tool", "guardrails: {web: off}"),
        ("after_tool", "shield: {references: [s]}"),
        ("on_complete", "output: {required_fields: [result]}"),
        (
            "on_period",
            "watch: {alarms: [{id: count, metric: tokens_input, op: gt, threshold: 1}]}",
        ),
    ];
    for (phase, apply) in cases {
        let text = format!("rules: [{{id: r, when: {phase}, apply: {{{apply}}}}}]");
        assert!(
            codes(&text).is_empty(),
            "{text}: {:?}",
            check("Blueprint", &text)
        );
    }
    for (phase, apply) in [
        ("before_turn", "tools: {references: [Read]}"),
        ("on_complete", "budget: {reference: b}"),
        ("before_tool", "context: {references: []}"),
        ("on_input", "shield: {output: {pii: {patterns: []}}}"),
        ("after_tool", "shield: {input: {patterns: []}}"),
    ] {
        let text = format!("rules: [{{id: r, when: {phase}, apply: {{{apply}}}}}]");
        assert!(codes(&text).contains(&"PLG-3114"), "{text}");
    }
    let errors = check(
        "Blueprint",
        "rules: [{id: r, when: before_tools, apply: {policy: {rules: []}}}]",
    );
    assert!(
        errors.iter().any(|e| e.code == "PLG-3111"
            && e.hint.as_deref().is_some_and(|h| h.contains("before_tool")))
    );
}
#[test]
fn yf_rul_09_14_18_structured_conditions_enforcement_and_alarm_target_contract() {
    assert!(
        codes("rules: [{id: r, when: before_tool, apply: {guardrails: {enforcement: required}}}]")
            .contains(&"PLG-3114")
    );
    assert!(codes("rules: [{id: r, when: before_tool, apply: {policy: {rules: [{id: r, tool: Bash, decide: deny, match: 'tool == Bash'}]}}}]").contains(&"PLG-3107"));
    assert!(codes("rules: [{id: r, when: before_tool, if: 'tool == Bash', apply: {guardrails: {web: off}}}]").contains(&"PLG-3104"));
    assert!(codes("rules: [{id: r, when: on_period, apply: {watch: {alarms: [{id: a, metric: tokens_input, op: gt, threshold: 1, blueprint: forbidden}]}}}]").contains(&"PLG-3104"));
}
