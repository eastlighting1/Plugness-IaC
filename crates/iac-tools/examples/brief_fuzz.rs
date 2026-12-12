//! Deterministic bounded template/reference-render campaign. No runtime file access.
use iac_model::brief_template::parse;
use iac_tools::brief::render;
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

fn random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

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
                eprintln!("per-input watchdog timeout");
                std::process::exit(2);
            }
        }
    });
    let mut state = 0x629caf9ba8d2c671;
    let mut iterations = 0u64;
    let mut accepted = 0u64;
    let mut errors = 0u64;
    let mut max_input_us = 0u128;
    while start.elapsed() < Duration::from_secs(seconds) {
        heartbeat.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
        let before = Instant::now();
        let n = random(&mut state);
        let length = (n % 128) as usize;
        let value = match n % 5 {
            0 => "{{x}}".repeat(length),
            1 => "한".repeat(length),
            2 => "\r\n".repeat(length),
            _ => "x".repeat(length),
        };
        let values =
            json!({"x":value,"xs":["a","","{{x}}"],"n":(n % 5) as i64 - 2,"yes": n % 2 == 0});
        let source = match iterations % 12 {
            0 => "Task {{x}}\n{{#each xs}}- {{this}}\n{{/each}}".into(),
            1 => "{{#if n}}{{x}}{{/if}}".into(),
            2 => "{{#each xs}}{{#if this}}{{this}}{{/if}}{{/each}}".into(),
            3 => format!(
                "{}yes{}",
                "{{#if yes}}".repeat((n % 10) as usize),
                "{{/if}}".repeat((n % 10) as usize)
            ),
            4 => format!("{{{{{}}}}}", "a".repeat((n % 70) as usize)),
            5 => "\\{{literal}}\r\n{{#if yes}}\r\n{{x}}\r\n{{/if}}\r\n".into(),
            6 => "{{xs}}".into(),
            7 => "{{#each x}}{{this}}{{/each}}".into(),
            8 => "{{#if optional}}x{{/if}}{{#each optional}}y{{/each}}".into(),
            9 => "{{optional}}".into(),
            10 => ["{{else}}", "{{#if x}}", "{{x.y}}", "{{{x}}}", "{{> file}}"][(n % 5) as usize]
                .into(),
            _ => {
                let alphabet = [
                    '{', '}', '\\', '#', '/', ' ', '\t', '\n', 'x', 'i', 'f', '한',
                ];
                (0..length)
                    .map(|_| alphabet[(random(&mut state) % alphabet.len() as u64) as usize])
                    .collect()
            }
        };
        assert_eq!(parse(&source), parse(&source));
        let first = render(&source, &["x"], &["optional"], values.as_object().unwrap());
        assert_eq!(
            first,
            render(&source, &["x"], &["optional"], values.as_object().unwrap())
        );
        match first {
            Ok(s) => {
                assert!(
                    s.len() <= 8192
                        && s.ends_with('\n')
                        && !s.ends_with("\n\n")
                        && !s.contains('\r')
                );
                accepted += 1;
            }
            Err(_) => errors += 1,
        }
        iterations += 1;
        max_input_us = max_input_us.max(before.elapsed().as_micros());
    }
    finished.store(true, Ordering::Relaxed);
    println!(
        "iterations={iterations} accepted={accepted} errors={errors} elapsed_ms={} max_input_us={max_input_us} families=12",
        start.elapsed().as_millis()
    );
}
