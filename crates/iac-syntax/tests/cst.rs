use iac_syntax::{
    Style,
    cst::{Attachment, Role, TokenKind},
    parse,
};

#[test]
fn yf_syn_15_saved_fuzz_regressions_are_panic_free() {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugness-iac/corpus/fuzz/regress/syntax");
    for file in std::fs::read_dir(root).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        let result = parse(&bytes);
        if let Some(cst) = result.cst {
            assert_eq!(cst.reconstruct().as_bytes(), bytes);
        }
    }
}

#[test]
fn yf_syn_12_block_scalar_starts_at_indicator_before_unicode_content() {
    for indicator in ["|", ">", "|-", ">+"] {
        let source = format!("key: {indicator}\n ق");
        let result = parse(source.as_bytes());
        assert!(result.is_valid(), "{:?}", result.diagnostics);
        let iac_syntax::Value::Mapping(entries) = &result.documents[0].value else {
            panic!()
        };
        assert_eq!(
            (
                entries[0].1.position.line,
                entries[0].1.position.column,
                entries[0].1.position.offset
            ),
            (1, 6, 5)
        );
        let cst = result.cst.unwrap();
        assert_eq!(cst.reconstruct(), source);
        for token in &cst.tokens {
            assert!(source.is_char_boundary(token.span.start));
            assert!(source.is_char_boundary(token.span.end));
        }
    }
}

#[test]
fn yf_syn_13_comment_after_multiline_quote_attaches_to_scalar() {
    let result = parse(b"a: \"first\n  second\" # trailing\nb: next\n");
    assert!(result.is_valid(), "{:?}", result.diagnostics);
    let cst = result.cst.unwrap();
    let comment = cst
        .tokens
        .iter()
        .find(|t| t.kind == TokenKind::Comment)
        .unwrap();
    let Attachment::Trailing(id) = comment.attachment else {
        panic!("trailing scalar comment")
    };
    assert_eq!(cst.nodes[id].style, Style::DoubleQuoted);
    assert_eq!(cst.nodes[id].role, Role::MappingValue);
}

#[test]
fn yf_syn_13_five_comments_keep_lines_and_node_attachments() {
    let source = "# first\na: 1 # second\n\n# third\nb: [two, three] # fourth\n# fifth\n";
    let result = parse(source.as_bytes());
    assert!(result.is_valid(), "{:?}", result.diagnostics);
    let cst = result.cst.as_ref().unwrap();
    assert_eq!(cst.reconstruct(), source);
    let comments: Vec<_> = cst
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Comment)
        .collect();
    assert_eq!(
        comments.iter().map(|t| t.position.line).collect::<Vec<_>>(),
        [1, 2, 4, 5, 6]
    );
    assert!(matches!(comments[0].attachment, Attachment::Leading(_)));
    assert!(matches!(comments[1].attachment, Attachment::Trailing(_)));
    assert!(matches!(comments[2].attachment, Attachment::Leading(_)));
    assert!(matches!(comments[3].attachment, Attachment::Trailing(_)));
    assert_eq!(comments[4].attachment, Attachment::Stream);
    assert_eq!(
        cst.tokens
            .iter()
            .filter(|t| t.kind == TokenKind::BlankLine)
            .count(),
        1
    );
    assert!(cst.nodes.iter().any(|n| n.style == Style::Flow));
    assert!(cst.nodes.iter().any(|n| n.role == Role::MappingKey));
}

#[test]
fn yf_syn_13_hash_inside_quotes_blocks_and_plain_is_not_a_comment() {
    let source = "a: \"# quoted\\\"#still\" # one\nb: '# single ''# still' # two\nc: foo#plain\nd: |+ # three\n  # block text\n  x\n\ne: >-\n  # folded text\n  end\n# four\nf: value\n";
    let result = parse(source.as_bytes());
    assert!(result.is_valid(), "{:?}", result.diagnostics);
    let cst = result.cst.as_ref().unwrap();
    assert_eq!(cst.reconstruct(), source);
    let comments: Vec<_> = cst
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Comment)
        .map(|t| cst.text(t))
        .collect();
    assert_eq!(comments, ["# one", "# two", "# three", "# four"]);
    for style in [
        Style::DoubleQuoted,
        Style::SingleQuoted,
        Style::Literal,
        Style::Folded,
    ] {
        assert!(cst.nodes.iter().any(|n| n.style == style));
    }
}

#[test]
fn yf_syn_13_nested_explicit_block_indent_unicode_and_line_endings() {
    let source = "# α\r\n- key: |2 # β\r\n    # body\r\n    é\r\n  next: 'x' # γ\r# δ\n";
    let result = parse(source.as_bytes());
    assert!(result.is_valid(), "{:?}", result.diagnostics);
    let cst = result.cst.as_ref().unwrap();
    assert_eq!(cst.reconstruct(), source);
    let comments: Vec<_> = cst
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Comment)
        .collect();
    assert_eq!(
        comments.iter().map(|t| t.position.line).collect::<Vec<_>>(),
        [1, 2, 5, 6]
    );
    assert_eq!(
        comments.iter().map(|t| cst.text(t)).collect::<Vec<_>>(),
        ["# α", "# β", "# γ", "# δ"]
    );
    for (i, token) in cst.tokens.iter().enumerate() {
        assert!(
            source.is_char_boundary(token.span.start) && source.is_char_boundary(token.span.end)
        );
        if i > 0 {
            assert_eq!(cst.tokens[i - 1].span.end, token.span.start);
        }
    }
}

#[test]
fn yf_syn_13_empty_stream_and_blank_comment_tail_are_lossless() {
    for source in [
        "",
        "\n\r\n\r",
        "# only\n\n# tail",
        "a: |\n# after empty block\nb: 1\n",
    ] {
        let result = parse(source.as_bytes());
        assert!(result.is_valid(), "{:?}", result.diagnostics);
        let cst = result.cst.as_ref().unwrap();
        assert_eq!(cst.reconstruct(), source);
    }
}
