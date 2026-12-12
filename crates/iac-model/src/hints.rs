//! YF-ENV-10 optimal-string-alignment hints with bounded edit-distance work.
use unicode_normalization::UnicodeNormalization;

fn normalized(value: &str) -> Vec<char> {
    value
        .nfc()
        .flat_map(char::to_lowercase)
        .map(|c| if c == '-' { '_' } else { c })
        .collect()
}
fn get(row: &[usize], range: (usize, usize), column: usize, infinity: usize) -> usize {
    if (range.0..=range.1).contains(&column) {
        row[column]
    } else {
        infinity
    }
}
// Three rows; only the threshold-width diagonal is visited. Unlike ordinary
// full-matrix OSA this does not become quadratic on 64-KiB malicious text.
fn distance(a: &[char], b: &[char], threshold: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > threshold {
        return None;
    }
    let infinity = threshold + 1;
    let mut older = vec![infinity; b.len() + 1];
    let mut previous = vec![infinity; b.len() + 1];
    let mut current = vec![infinity; b.len() + 1];
    let mut old_range = (1, 0);
    let mut previous_range = (0, b.len().min(threshold));
    for (j, value) in previous.iter_mut().enumerate().take(previous_range.1 + 1) {
        *value = j;
    }
    for i in 1..=a.len() {
        let low = i.saturating_sub(threshold);
        let high = b.len().min(i.saturating_add(threshold));
        if low == 0 {
            current[0] = i;
        }
        for j in low.max(1)..=high {
            let deletion = get(&previous, previous_range, j, infinity) + 1;
            let insertion = if j > low {
                current[j - 1] + 1
            } else {
                infinity
            };
            let substitution =
                get(&previous, previous_range, j - 1, infinity) + usize::from(a[i - 1] != b[j - 1]);
            let mut value = deletion.min(insertion).min(substitution);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(get(&older, old_range, j - 2, infinity) + 1);
            }
            current[j] = value.min(infinity);
        }
        std::mem::swap(&mut older, &mut previous);
        std::mem::swap(&mut previous, &mut current);
        old_range = previous_range;
        previous_range = (low, high);
    }
    let value = get(&previous, previous_range, b.len(), infinity);
    (value <= threshold).then_some(value)
}
pub fn suggestion(unknown: &str, candidates: &[String]) -> Option<String> {
    let unknown = normalized(unknown);
    let threshold = (unknown.len() / 3).clamp(1, 3);
    let mut best: Option<(usize, bool, usize, &str)> = None;
    for candidate in candidates {
        let candidate_chars = normalized(candidate);
        let Some(distance) = distance(&unknown, &candidate_chars, threshold) else {
            continue;
        };
        let rank = (
            distance,
            unknown.first() != candidate_chars.first(),
            unknown.len().abs_diff(candidate_chars.len()),
        );
        let replace = best.is_none_or(|(d, f, l, text)| {
            rank < (d, f, l)
                || (rank == (d, f, l) && candidate.encode_utf16().cmp(text.encode_utf16()).is_lt())
        });
        if replace {
            best = Some((rank.0, rank.1, rank.2, candidate));
        }
    }
    best.map(|(_, _, _, text)| text.to_owned())
}
fn listed(candidates: &[String], limit: usize) -> String {
    let mut values: Vec<_> = candidates.iter().map(String::as_str).collect();
    values.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    values.dedup();
    let rest = values.len().saturating_sub(limit);
    let mut text = values
        .into_iter()
        .take(limit)
        .collect::<Vec<_>>()
        .join(", ");
    if rest > 0 {
        text.push_str(&format!(" and {rest} more"));
    }
    text
}
pub fn unknown_key(unknown: &str, candidates: &[String]) -> String {
    suggestion(unknown, candidates)
        .map(|s| format!("did you mean \"{s}\"?"))
        .unwrap_or_else(|| format!("valid keys: {}", listed(candidates, 8)))
}
pub fn reference_hint(unknown: &str, candidates: &[String]) -> String {
    suggestion(unknown, candidates)
        .map(|s| format!("did you mean \"{s}\"?"))
        .unwrap_or_else(|| format!("defined: {}", listed(candidates, 5)))
}
pub fn kind_hint(unknown: &str, candidates: &[String]) -> String {
    suggestion(unknown, candidates)
        .map(|s| format!("did you mean \"{s}\"?"))
        .unwrap_or_else(|| format!("use one of: {}", listed(candidates, usize::MAX)))
}
