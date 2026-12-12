//! Shared core Brief grammar; frontend diagnostics retain the same API.
pub use plugness_ir::brief_template::*;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yf_brf_01_02_03_closed_grammar_limits_and_this_scope() {
        for bad in [
            "",
            "{{{x}}}",
            "{{! comment }}",
            "{{> partial}}",
            "{{else}}",
            "{{^x}}",
            "{{x.y}}",
            "{{ f(x) }}",
            "{{x | filter}}",
            "{{helper x}}",
            "{{x",
            "{{/if}}",
            "{{#if x}}{{/each}}",
            "{{#each x}}",
            "{{this}}",
            "{{#if this}}x{{/if}}",
            "{{x\ny}}",
            "{{\nx}}",
            "{{ /if }}",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&"x".repeat(65_536)).is_ok());
        assert!(parse(&"x".repeat(65_537)).is_err());
        assert!(parse(&format!("{{{{{}}}}}", "a".repeat(64))).is_ok());
        assert!(parse(&format!("{{{{{}}}}}", "a".repeat(65))).is_err());
        for depth in [8, 9] {
            let source = format!("{}x{}", "{{#if x}}".repeat(depth), "{{/if}}".repeat(depth));
            assert_eq!(parse(&source).is_ok(), depth == 8);
        }
        assert!(parse("{{undeclared}}").is_ok());
        assert!(parse("{{#each xs}}{{#if this}}{{this}}{{/if}}{{/each}}").is_ok());
    }

    #[test]
    fn yf_brf_04_standalone_lines_and_escapes_keep_exact_text() {
        let parsed =
            parse("start\r\n  {{#each xs}}\t\r\n- {{this}}\r\n\t{{/each}}\r\nend\\{{x}}\n")
                .unwrap();
        assert_eq!(parsed.nodes[0], Node::Text("start\r\n".into()));
        let Node::Each { body, .. } = &parsed.nodes[1] else {
            panic!()
        };
        assert_eq!(body[0], Node::Text("- ".into()));
        assert_eq!(body[2], Node::Text("\r\n".into()));
        assert_eq!(parsed.nodes[2], Node::Text("end{{x}}\n".into()));
        let parsed = parse("x{{#if yes}}y{{/if}}z").unwrap();
        let Node::If { body, .. } = &parsed.nodes[1] else {
            panic!()
        };
        assert_eq!(body, &[Node::Text("y".into())]);
    }

    #[test]
    fn yf_brf_06_original_offsets_and_unicode_columns() {
        let source = "한글\r\n  {{#if x}}\r\n    {{x.y}}\r\n  {{/if}}";
        let failure = parse(source).unwrap_err();
        assert_eq!((failure.line, failure.column), (3, 5));
        assert_eq!(&source[failure.offset..failure.offset + 7], "{{x.y}}");
        let failure = parse("한글 {{x.y}}").unwrap_err();
        assert_eq!((failure.line, failure.column), (1, 4));
    }

    #[test]
    fn yf_brf_06_yaml_block_folded_indent_and_quoted_positions() {
        for (source, expected) in [
            ("template: |\n    first\n    second\n    {{x.y}}\n", (4, 5)),
            ("template: >\n    first\n    second\n    {{x.y}}\n", (4, 5)),
            ("template: |2-\n    first\n      {{x.y}}\n", (3, 7)),
            ("template: |+\n\n    first\n    {{x.y}}\n\n", (4, 5)),
            ("template: >2-\n\n    first\n      한글 {{x.y}}\n", (4, 10)),
            ("template: |\r\n    first\r\n    {{x.y}}\r\n", (3, 5)),
            ("template: \"{{x.y}}\"\n", (1, 11)),
            ("template: '{{x.y}}'\n", (1, 11)),
        ] {
            let parsed = iac_syntax::parse(source.as_bytes());
            assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
            let errors = crate::validation::validate_spec(
                "Brief",
                &parsed.documents[0],
                "brief.yaml",
                false,
            )
            .unwrap_err();
            let errors: Vec<_> = errors
                .iter()
                .filter(|error| error.key_path == "spec.template")
                .collect();
            assert_eq!(errors.len(), 1, "{source}: {errors:?}");
            assert_eq!(errors[0].code, "PLG-3107");
            assert_eq!(
                (errors[0].position.line, errors[0].position.column),
                expected,
                "{source}: {errors:?}"
            );
            if source.contains('|') || source.contains('>') {
                assert_eq!(
                    &source[errors[0].position.offset..errors[0].position.offset + 7],
                    "{{x.y}}"
                );
            }
        }
    }
}
