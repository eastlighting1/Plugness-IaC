use iac_model::hints::{reference_hint, suggestion, unknown_key};
fn values(input: &[&str]) -> Vec<String> {
    input.iter().map(|s| s.to_string()).collect()
}
#[test]
fn yf_env_10_osa_normalization_threshold_and_transposition() {
    for (bad, good) in [
        ("toools", "tools"),
        ("tols", "tools"),
        ("blueprnt", "Blueprint"),
        ("read-only", "read_only"),
        ("metdata", "metadata"),
        ("abdc", "abcd"),
        ("État", "e\u{301}tat"),
    ] {
        assert_eq!(suggestion(bad, &values(&[good])), Some(good.into()));
    }
    assert_eq!(suggestion("xyz", &values(&["tools"])), None);
    assert_eq!(suggestion("CA", &values(&["ABC"])), None); // OSA, not unrestricted DL.
    assert_eq!(suggestion("zzCAzz", &values(&["zzABCzz"])), None);
}

#[test]
fn yf_env_10_banded_distance_matches_independent_full_matrix_oracle() {
    fn osa(a: &str, b: &str) -> usize {
        let a = a.as_bytes();
        let b = b.as_bytes();
        let mut cells = vec![vec![0; b.len() + 1]; a.len() + 1];
        for (i, row) in cells.iter_mut().enumerate() {
            row[0] = i;
        }
        for (j, cell) in cells[0].iter_mut().enumerate() {
            *cell = j;
        }
        for i in 1..=a.len() {
            for j in 1..=b.len() {
                cells[i][j] = (cells[i - 1][j] + 1)
                    .min(cells[i][j - 1] + 1)
                    .min(cells[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    cells[i][j] = cells[i][j].min(cells[i - 2][j - 2] + 1);
                }
            }
        }
        cells[a.len()][b.len()]
    }
    let mut words = vec![String::new()];
    for length in 1..=6 {
        for bits in 0..(1 << length) {
            words.push(
                (0..length)
                    .map(|i| if bits & (1 << i) == 0 { 'a' } else { 'b' })
                    .collect(),
            );
        }
    }
    for a in &words {
        for b in &words {
            let expected = osa(a, b) <= (a.len() / 3).clamp(1, 3);
            assert_eq!(
                suggestion(a, std::slice::from_ref(b)).is_some(),
                expected,
                "{a:?}/{b:?}"
            );
        }
    }
}
#[test]
fn yf_env_10_ties_and_utf16_fallback_are_deterministic() {
    assert_eq!(
        suggestion("abc", &values(&["xbc", "axc"])),
        Some("axc".into())
    );
    assert_eq!(
        suggestion("abc", &values(&["abdc", "ac"])),
        Some("abdc".into())
    );
    assert_eq!(
        suggestion("abc", &values(&["ayc", "axc"])),
        Some("axc".into())
    );
    let candidates = values(&[
        "zeta", "gamma", "beta", "alpha", "delta", "epsilon", "theta", "iota", "kappa",
    ]);
    assert_eq!(
        unknown_key("qqqqqqqqqqqqqqqqqqqqqq", &candidates),
        "valid keys: alpha, beta, delta, epsilon, gamma, iota, kappa, theta and 1 more"
    );
    assert_eq!(
        reference_hint("qqqqqqqqqqqqqqqqqqqqqq", &candidates),
        "defined: alpha, beta, delta, epsilon, gamma and 4 more"
    );
    assert_eq!(
        unknown_key("qqqqqqqqqqqq", &values(&["\u{e000}", "\u{10000}"])),
        "valid keys: 𐀀, "
    );
}
#[test]
fn yf_env_10_one_edit_property_and_long_text_are_bounded() {
    for original in [
        "tools",
        "metadata",
        "instructions",
        "read_only",
        "knowledge",
        "extensions",
    ] {
        let chars: Vec<_> = original.chars().collect();
        for i in 0..chars.len() {
            let mut changed = chars.clone();
            changed.remove(i);
            assert_eq!(
                suggestion(&changed.iter().collect::<String>(), &values(&[original])),
                Some(original.into())
            );
            let mut changed = chars.clone();
            changed[i] = 'z';
            assert_eq!(
                suggestion(&changed.iter().collect::<String>(), &values(&[original])),
                Some(original.into())
            );
        }
    }
    let long = "a".repeat(65536);
    assert_eq!(suggestion(&long, &values(&["tools"])), None);
    let mut almost = long.clone();
    almost.replace_range(32768..32769, "b");
    assert_eq!(suggestion(&long, &[almost.clone()]), Some(almost));
}
