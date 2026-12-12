use iac_syntax::parse;
use std::{collections::BTreeSet, fs, path::Path};

fn rejected_requirement(requirement: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugness-iac/corpus/syntax");
    let manifest = fs::read_to_string(root.join("manifest.tsv")).unwrap();
    let mut count = 0;
    for row in manifest.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        if fields[1] != requirement || fields[2] == "-" {
            continue;
        }
        let result = parse(&fs::read(root.join(fields[0])).unwrap());
        assert_eq!(
            result
                .diagnostics
                .iter()
                .map(|d| (d.code, d.position.line, d.position.column))
                .collect::<Vec<_>>(),
            [(
                fields[2],
                fields[3].parse().unwrap(),
                fields[4].parse().unwrap()
            )],
            "{}",
            fields[0]
        );
        assert!(result.documents.is_empty());
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn yf_syn_01_utf8_bom_and_control_positions() {
    rejected_requirement("YF-SYN-01");
    let result = parse(b"a: \xff");
    assert_eq!(result.diagnostics[0].code, "PLG-2007");
    assert_eq!(result.diagnostics[0].position.offset, 3);
    assert!(parse("\u{feff}key: value\n".as_bytes()).is_valid());
}
// verifies: YF-SYN-04
#[test]
fn yf_syn_04_anchor_and_alias_context_matrix() {
    rejected_requirement("YF-SYN-04");
}
// verifies: YF-SYN-05
#[test]
fn yf_syn_05_all_tag_spellings_and_directive() {
    rejected_requirement("YF-SYN-05");
}
// verifies: YF-SYN-06
#[test]
fn yf_syn_06_merge_key_styles_and_decoding() {
    rejected_requirement("YF-SYN-06");
}
#[test]
fn yf_syn_07_duplicate_decoded_keys_in_collections() {
    rejected_requirement("YF-SYN-07");
}
#[test]
fn yf_syn_08_empty_complex_and_oversize_keys() {
    rejected_requirement("YF-SYN-08");
}
#[test]
fn yf_syn_11_exact_file_and_node_count_limits() {
    let bytes = format!("#{}", "x".repeat(1_048_575));
    assert!(parse(bytes.as_bytes()).is_valid());
    assert_eq!(
        parse(format!("{bytes}x").as_bytes()).diagnostics[0].code,
        "PLG-2006"
    );
    let rows = |last: usize| {
        let mut groups = vec![format!("[{}]", vec!["0"; 8192].join(",")); 12];
        groups.push(format!("[{}]", vec!["0"; last].join(",")));
        format!("[{}]", groups.join(","))
    };
    let good = parse(rows(1682).as_bytes());
    assert!(good.is_valid(), "{:?}", good.diagnostics);
    let bad = parse(rows(1683).as_bytes());
    assert_eq!(bad.diagnostics.len(), 1);
    assert_eq!(bad.diagnostics[0].code, "PLG-2006");
    assert!(bad.diagnostics[0].message.contains("nodes"));
}
#[test]
fn yf_syn_12_unicode_and_crlf_positions() {
    let result = parse("\u{feff}é: 1\r\nβ: 2\rthird: 3\n".as_bytes());
    let iac_syntax::Value::Mapping(nodes) = &result.documents[0].value else {
        panic!("mapping")
    };
    assert_eq!(
        (
            nodes[1].0.position.line,
            nodes[1].0.position.column,
            nodes[1].0.position.offset
        ),
        (2, 1, 7)
    );
    assert_eq!(
        (
            nodes[2].0.position.line,
            nodes[2].0.position.column,
            nodes[2].0.position.offset
        ),
        (3, 1, 13)
    );
}
#[test]
fn yf_syn_15_depth_is_rejected_before_unbounded_recursion() {
    for depth in [25, 128, 8192] {
        let result = parse(format!("{}0{}", "[".repeat(depth), "]".repeat(depth)).as_bytes());
        assert_eq!(
            result.diagnostics[0].code, "PLG-2006",
            "depth={depth}, {:?}",
            result.diagnostics
        );
        assert!(result.documents.is_empty());
    }
}
#[test]
fn yf_syn_17_all_bidi_controls_in_keys_scalars_comments() {
    rejected_requirement("YF-SYN-17");
}

#[test]
fn yf_syn_corpus_accepted_and_rejected_positions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugness-iac/corpus/syntax");
    let manifest = fs::read_to_string(root.join("manifest.tsv")).unwrap();
    let mut counts = [0; 2];
    let mut distinct = BTreeSet::new();
    let mut failures = Vec::new();
    for row in manifest.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), 5);
        let input = fs::read(root.join(fields[0])).unwrap();
        assert!(
            distinct.insert(input.clone()),
            "duplicate source {}",
            fields[0]
        );
        let result = parse(&input);
        if fields[2] == "-" {
            counts[0] += 1;
            if !result.is_valid() {
                failures.push(format!("{}: {:?}", fields[0], result.diagnostics));
            }
        } else {
            counts[1] += 1;
            let expected = (
                fields[2],
                fields[3].parse::<usize>().unwrap(),
                fields[4].parse::<usize>().unwrap(),
            );
            let actual = result
                .diagnostics
                .iter()
                .map(|d| (d.code, d.position.line, d.position.column))
                .collect::<Vec<_>>();
            if actual != [expected] {
                failures.push(format!(
                    "{} expected {:?}, actual {:?}",
                    fields[0], expected, actual
                ));
            }
            assert!(result.documents.is_empty());
        }
    }
    assert!(counts[0] >= 150 && counts[1] >= 150, "{counts:?}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn yf_syn_14_random_inputs_up_to_64k_are_bounded() {
    use std::time::{Duration, Instant};
    let mut state = 0x512ea427u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for index in 0..10000 {
        let size = if index == 0 {
            65536
        } else {
            (random() as usize) % 65537
        };
        let mut bytes = vec![0; size];
        for byte in &mut bytes {
            *byte = random() as u8;
        }
        let start = Instant::now();
        let result = parse(&bytes);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "slow random input {index}/{size}"
        );
        if !result.is_valid() {
            assert!(result.documents.is_empty());
        }
    }
}
