//! Deterministic OSA-hint fuzz with 100 real accepted/rejected YAML seeds.
use iac_model::hints::{reference_hint, suggestion, unknown_key};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
const SEEDS: &[&[u8]] = &[
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded2-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded2-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded2-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded2strip-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded2strip-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-folded2strip-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedkeep-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedkeep-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedkeep-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedkeep2-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedkeep2-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedkeep2-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedstrip-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedstrip-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-foldedstrip-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal2-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal2-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal2-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal2strip-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal2strip-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literal2strip-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalkeep-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalkeep-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalkeep-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalkeep2-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalkeep2-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalkeep2-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalstrip-blank.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalstrip-indented.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/block-literalstrip-lines.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-00.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-01.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-02.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-03.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-04.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-05.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-06.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-07.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-08.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-09.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-10.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-11.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-12.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/accepted/construct-13.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-0-flow-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-0-flow-seq.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-0-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-0-multidoc.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-0-nested-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-0-sequence.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-1-flow-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-1-flow-seq.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-1-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-1-multidoc.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-1-nested-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-1-sequence.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-2-flow-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-2-flow-seq.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-2-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-2-multidoc.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-2-nested-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-2-sequence.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-3-flow-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-3-flow-seq.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-3-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-3-multidoc.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-3-nested-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-3-sequence.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-4-flow-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-4-flow-seq.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-4-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-4-multidoc.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-4-nested-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-4-sequence.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-5-flow-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-5-flow-seq.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-5-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-5-multidoc.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-5-nested-map.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/alias-5-sequence.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202a-comment.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202a-key.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202a-scalar.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202b-comment.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202b-key.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202b-scalar.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202c-comment.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202c-key.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202c-scalar.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202d-comment.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202d-key.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202d-scalar.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202e-comment.yaml"),
    include_bytes!("../../../plugness-iac/corpus/syntax/rejected/bidi-202e-key.yaml"),
];
fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "60".into())
        .parse()
        .expect("seconds");
    assert!(seconds > 0);
    let start = Instant::now();
    let heartbeat = Arc::new(AtomicU64::new(0));
    let finished = Arc::new(AtomicBool::new(false));
    let h = heartbeat.clone();
    let f = finished.clone();
    std::thread::spawn(move || {
        while !f.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            if start.elapsed().as_millis() as u64 > h.load(Ordering::Relaxed) + 5000 {
                eprintln!("hint input watchdog expired");
                std::process::exit(2);
            }
        }
    });
    let candidates: Vec<String> = SEEDS
        .iter()
        .map(|bytes| {
            String::from_utf8_lossy(bytes)
                .split(|c: char| !c.is_ascii_alphabetic())
                .find(|s| !s.is_empty() && s.len() <= 64)
                .unwrap_or("goal")
                .to_string()
        })
        .collect();
    let mut state = 0xabcdef0123456789u64;
    let mut iterations = 0u64;
    let mut max_input_us = 0u128;
    while start.elapsed() < Duration::from_secs(seconds) {
        heartbeat.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
        let before = Instant::now();
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let candidate = &candidates[(iterations as usize) % candidates.len()];
        let unknown = match state % 7 {
            0 => candidate.to_uppercase(),
            1 => format!("{candidate}x"),
            2 => candidate.chars().skip(1).collect(),
            3 => "é".repeat((state % 64) as usize),
            4 => "e\u{301}".repeat((state % 64) as usize),
            5 => "x".repeat(65536),
            _ => candidate.replace('_', "-"),
        };
        let options = vec![
            candidate.clone(),
            "goal".into(),
            "required".into(),
            "done_criteria".into(),
        ];
        let mut reversed = options.clone();
        reversed.reverse();
        assert_eq!(
            suggestion(&unknown, &options),
            suggestion(&unknown, &reversed)
        );
        assert_eq!(
            unknown_key(&unknown, &options),
            unknown_key(&unknown, &options)
        );
        assert_eq!(
            reference_hint(&unknown, &options),
            reference_hint(&unknown, &options)
        );
        assert_eq!(
            suggestion(candidate, std::slice::from_ref(candidate)),
            Some(candidate.clone())
        );
        if state % 7 <= 2 {
            assert_eq!(
                suggestion(&unknown, std::slice::from_ref(candidate)),
                Some(candidate.clone())
            );
        }
        iterations += 1;
        max_input_us = max_input_us.max(before.elapsed().as_micros());
    }
    finished.store(true, Ordering::Relaxed);
    println!(
        "iterations={iterations} elapsed_ms={} max_input_us={max_input_us} seeds={}",
        start.elapsed().as_millis(),
        SEEDS.len()
    );
}
