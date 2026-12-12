use iac_syntax::*;
fn good(text: &str) -> ParseResult {
    let r = parse(text.as_bytes());
    assert!(r.is_valid(), "{text:?}: {:?}", r.diagnostics);
    r
}
fn codes(text: &str) -> Vec<&'static str> {
    parse(text.as_bytes())
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect()
}
fn scalar(n: &Node) -> &Scalar {
    match &n.value {
        Value::Scalar(s) => s,
        _ => panic!("scalar required"),
    }
}
#[test]
fn data_constructs_and_lossless_source() {
    for text in [
        "a: 1\nb: [true, 'x', {k: 2.00}]\n",
        "- a\n- b\n",
        "a:\n- x\n- y\nb: z\n",
        "a: |2-\n  first\n  second\n",
        "a: >+\n  first\n  second\n\n",
        "%YAML 1.2\n---\na: \"quoted\\nvalue\"\n...\n---\nnull\n",
        "# comment\na: 'it''s text' # retained\n\n",
    ] {
        let r = good(text);
        assert_eq!(r.source, text);
    }
}
#[test]
fn scalar_typing_retains_decimal_lexeme() {
    let r =
        good("[true, True, FALSE, null, ~, 0o52, 0x2a, +42, 2.00, .Inf, .NaN, on, yes, '2.00']");
    let Value::Sequence(v) = &r.documents[0].value else {
        panic!()
    };
    assert_eq!(scalar(&v[0]).kind, ScalarKind::Boolean(true));
    assert_eq!(scalar(&v[2]).kind, ScalarKind::Boolean(false));
    for n in &v[5..8] {
        assert_eq!(scalar(n).kind, ScalarKind::Integer(42));
    }
    assert_eq!(scalar(&v[8]).text, "2.00");
    assert_eq!(scalar(&v[8]).kind, ScalarKind::Float);
    for n in &v[11..] {
        assert_eq!(scalar(n).kind, ScalarKind::String);
    }
    assert_eq!(codes("9007199254740992"), ["PLG-3107"]);
}
#[test]
fn keys_are_strings_and_duplicates_are_decoded() {
    good("1: a\ntrue: b\nnull: c\n~: d\n");
    let r = parse(b"a: 1\n\"a\": 2\na: 3\n");
    assert_eq!(r.diagnostics.len(), 2);
    assert!(r.documents.is_empty());
    for d in &r.diagnostics {
        assert_eq!(d.code, "PLG-2001");
        assert!(d.message.contains("line 1"));
    }
    assert_eq!(
        r.diagnostics[0].position,
        Position {
            line: 2,
            column: 1,
            offset: 5
        }
    );
    assert_eq!(codes("{a: 1, 'a': 2}"), ["PLG-2001"]);
}
#[test]
fn prohibited_tokens_accumulate_without_expansion() {
    let r = parse(b"a: &x 1\nb: *x\nc: !private tagged\n'<<': {x: 1}\n");
    assert_eq!(
        r.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["PLG-2002", "PLG-2002", "PLG-2003", "PLG-2004"]
    );
    assert_eq!(
        r.diagnostics[0].position,
        Position {
            line: 1,
            column: 4,
            offset: 3
        }
    );
    assert_eq!(
        r.diagnostics[1].position,
        Position {
            line: 2,
            column: 4,
            offset: 11
        }
    );
    assert_eq!(
        codes("a: *undefined\nb: *another\n"),
        ["PLG-2002", "PLG-2002"]
    );
    assert_eq!(
        codes("%TAG !e! example:\n---\na: !e!x 1"),
        ["PLG-2003", "PLG-2003"]
    );
}
#[test]
fn syntax_failures_are_diagnostics() {
    for text in [
        "a: [x",
        "%YAML 1.1\n---\na: 1",
        "? [a]\n: 1",
        "'': 1",
        "a: \"\\0\"",
        "a: \"\\uD800\"",
        "a: \"\\U00110000\"",
    ] {
        let r = parse(text.as_bytes());
        assert!(!r.is_valid(), "accepted {text:?}");
        assert!(r.documents.is_empty());
    }
    for text in ["a: !!str 1", "a: !<tag:example> 1", "a: ! 1"] {
        assert_eq!(codes(text), ["PLG-2003"]);
    }
    assert_eq!(
        codes("a: &x 1\nb: *x\nc: ["),
        ["PLG-2002", "PLG-2002", "PLG-2005"]
    );
}
#[test]
fn positions_unicode_bom_and_line_endings() {
    let r = good("\u{feff}é: 1\r\nβ: 2\rthird: 3\n");
    let Value::Mapping(entries) = &r.documents[0].value else {
        panic!()
    };
    assert_eq!(
        entries[1].0.position,
        Position {
            line: 2,
            column: 1,
            offset: 7
        }
    );
    assert_eq!(
        entries[2].0.position,
        Position {
            line: 3,
            column: 1,
            offset: 13
        }
    );
    let r = good("[é, β]");
    let Value::Sequence(v) = &r.documents[0].value else {
        panic!()
    };
    assert_eq!(
        v[1].position,
        Position {
            line: 1,
            column: 5,
            offset: 5
        }
    );
    assert_eq!(parse(b"a: \xff").diagnostics[0].position.offset, 3);
    assert_eq!(codes("# bad \u{202e}\na: 1"), ["PLG-2005"]);
    assert_eq!(codes("a: \0"), ["PLG-2007"]);
}
#[test]
fn exact_depth_items_scalar_and_key_boundaries() {
    good(&format!(
        "{}0{}",
        "[".repeat(MAX_DEPTH),
        "]".repeat(MAX_DEPTH)
    ));
    assert_eq!(
        codes(&format!(
            "{}0{}",
            "[".repeat(MAX_DEPTH + 1),
            "]".repeat(MAX_DEPTH + 1)
        )),
        ["PLG-2006"]
    );
    good(&format!("[{}]", vec!["0"; MAX_ITEMS].join(",")));
    assert_eq!(
        codes(&format!("[{}]", vec!["0"; MAX_ITEMS + 1].join(","))),
        ["PLG-2006"]
    );
    good(&"a".repeat(MAX_SCALAR_BYTES));
    assert_eq!(codes(&"a".repeat(MAX_SCALAR_BYTES + 1)), ["PLG-2006"]);
    good(&format!("{}: 1", "a".repeat(MAX_KEY_BYTES)));
    assert_eq!(
        codes(&format!("{}: 1", "a".repeat(MAX_KEY_BYTES + 1))),
        ["PLG-2006"]
    );
    good(&"---\n0\n".repeat(MAX_DOCUMENTS));
    assert_eq!(codes(&"---\n0\n".repeat(MAX_DOCUMENTS + 1)), ["PLG-2006"]);
    assert_eq!(
        parse(&vec![b'a'; MAX_BYTES + 1]).diagnostics[0].code,
        "PLG-2006"
    );
}
#[test]
fn deterministic_random_inputs_do_not_panic() {
    let alphabet = b"abc012 :,-[]{}&*!'\"#\n\r\t\\?%|>";
    let mut n = 7u64;
    for _ in 0..10_000 {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1);
        let len = (n >> 32) as usize % 128;
        let mut b = Vec::with_capacity(len);
        for _ in 0..len {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1);
            b.push(alphabet[(n >> 32) as usize % alphabet.len()]);
        }
        let r = parse(&b);
        assert!(r.is_valid() || r.documents.is_empty());
    }
}
