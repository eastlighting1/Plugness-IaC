use iac_syntax::{ScalarKind, Value, parse, parse_with_fuel};

fn codes(bytes: &[u8]) -> Vec<&'static str> {
    parse(bytes).diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn yf_syn_03_compact_flow_pairs_and_nested_collections() {
    for source in [
        "[a: b]",
        "[{a: [b: c, d]}, e: [f: g]]",
        "[? a: [b: c], d: e]",
        "[a: b, c: [d, {e: f}]]",
        "[? a: b, ? c]",
        "a:\n- x\n- y\nb: z",
        "{a, b:}",
    ] {
        let result = parse(source.as_bytes());
        assert!(result.is_valid(), "{source}: {:?}", result.diagnostics);
    }
    assert_eq!(codes(b"[<<: a]"), ["PLG-2004"]);
    assert_eq!(codes(b"[? [a]: b]"), ["PLG-2005"]);
    assert_eq!(codes(b"{[a]: b}"), ["PLG-2005"]);
}

#[test]
fn yf_syn_02_directives_require_markers_and_are_not_repeated() {
    for source in ["%YAML 1.2\n", "%YAML 1.2\n%YAML 1.2\n---\na", "a\n...\nb"] {
        assert_eq!(codes(source.as_bytes()), ["PLG-2005"], "{source}");
    }
    assert!(parse(b"%YAML 1.2\n---\na\n...\n%YAML 1.2\n---\nb").is_valid());
}

#[test]
fn yf_syn_16_raw_fatal_retains_prior_recoverable_errors() {
    for suffix in [&b"\xff"[..], &b"\0"[..], "\u{202e}".as_bytes()] {
        let mut input = b"a: &x 1\nb: *x\nc: *x\nd: ".to_vec();
        input.extend_from_slice(suffix);
        let result = parse(&input);
        assert_eq!(result.diagnostics.len(), 4, "{:?}", result.diagnostics);
        assert_eq!(
            &result.diagnostics[..3]
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            &["PLG-2002"; 3]
        );
        let last = result.diagnostics.last().unwrap();
        assert_eq!(
            (
                last.position.line,
                last.position.column,
                last.position.offset
            ),
            (4, 4, input.len() - suffix.len())
        );
        assert!(result.documents.is_empty());
    }
    assert_eq!(codes(b"*a : 1\n*b : 2"), ["PLG-2002", "PLG-2002"]);
    assert_eq!(codes(b"a: \"\\q\"\nz: \0"), ["PLG-2005"]);
}

#[test]
fn yf_syn_14_actual_byte_and_node_fuel_exhaustion_is_sticky() {
    for input in [
        b"a: 1".as_slice(),
        "é: 値".as_bytes(),
        b"[a, b, c]".as_slice(),
    ] {
        let normal = parse(input);
        assert!(normal.is_valid());
        let spent = normal.fuel_spent;
        assert!(spent >= input.len());
        assert!(parse_with_fuel(input, spent).is_valid());
        let exhausted = parse_with_fuel(input, spent - 1);
        assert_eq!(exhausted.diagnostics.last().unwrap().code, "PLG-2006");
        assert!(
            exhausted
                .diagnostics
                .last()
                .unwrap()
                .message
                .contains("parse_steps")
        );
        assert!(exhausted.documents.is_empty());
    }
}

#[test]
fn yf_syn_09_decimal_lexemes_and_yaml12_resolution() {
    let result = parse(b"[yes, no, ON, 2.00, .5, 1e3, +.Inf, .NaN, 0o17, 0xF, +15, -15]");
    assert!(result.is_valid(), "{:?}", result.diagnostics);
    let Value::Sequence(nodes) = &result.documents[0].value else {
        panic!()
    };
    for node in &nodes[..3] {
        assert!(matches!(&node.value,Value::Scalar(s) if s.kind==ScalarKind::String));
    }
    assert!(
        matches!(&nodes[3].value,Value::Scalar(s) if s.text=="2.00" && s.kind==ScalarKind::Float)
    );
}
#[test]
fn yf_syn_12_block_mapping_begins_at_first_key_not_colon() {
    let parsed = iac_syntax::parse(b"outer:\n  value: 1\n");
    assert!(parsed.is_valid());
    assert_eq!(
        (
            parsed.documents[0].position.line,
            parsed.documents[0].position.column
        ),
        (1, 1)
    );
    let iac_syntax::Value::Mapping(entries) = &parsed.documents[0].value else {
        panic!()
    };
    assert_eq!(
        (entries[0].1.position.line, entries[0].1.position.column),
        (2, 3)
    );
    let cst = parsed.cst.unwrap();
    assert!(
        cst.nodes
            .windows(2)
            .all(|pair| pair[0].position.offset <= pair[1].position.offset)
    );
}
