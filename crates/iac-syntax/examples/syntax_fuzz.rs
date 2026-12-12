//! Deterministic mutation campaign. Parent process enforces wall/RSS limits.
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
fn main() {
    let seconds: u64 = std::env::args().nth(1).expect("seconds").parse().unwrap();
    assert!(seconds > 0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugness-iac/corpus/syntax");
    let manifest = fs::read_to_string(root.join("manifest.tsv")).unwrap();
    let mut seeds = manifest
        .lines()
        .map(|row| fs::read(root.join(row.split('\t').next().unwrap())).unwrap())
        .collect::<Vec<_>>();
    // Exercise the configured size domain, not only tiny lexical fragments.
    seeds.push(format!("#{}", "x".repeat(1_048_575)).into_bytes());
    seeds.push(vec![b'x'; 65_536]);
    seeds.push(format!("{}0{}", "[".repeat(24), "]".repeat(24)).into_bytes());
    seeds.push(format!("[{}]", vec!["0"; 8192].join(",")).into_bytes());
    let mut groups = vec![format!("[{}]", vec!["0"; 8192].join(",")); 12];
    groups.push(format!("[{}]", vec!["0"; 1682].join(",")));
    seeds.push(format!("[{}]", groups.join(",")).into_bytes());
    assert!(seeds.len() >= 100);
    let start = Instant::now();
    // Independent watchdog also terminates a parser that never returns.
    let active = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let watch = active.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(10));
            let began = watch.load(std::sync::atomic::Ordering::SeqCst);
            if began != 0 && start.elapsed().as_millis() as u64 + 1 >= began + 5000 {
                eprintln!("parser watchdog exceeded 5 seconds");
                std::process::exit(124);
            }
        }
    });
    let mut state = 0xc0ffee123456789u64;
    let mut count = 0u64;
    let mut longest = Duration::ZERO;
    let random = |state: &mut u64| {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    };
    while start.elapsed() < Duration::from_secs(seconds) {
        let mut bytes = seeds[(random(&mut state) as usize) % seeds.len()].clone();
        for _ in 0..1 + random(&mut state) % 24 {
            let position = (random(&mut state) as usize) % (bytes.len() + 1);
            match random(&mut state) % 5 {
                0 if position < bytes.len() => {
                    bytes[position] = random(&mut state) as u8;
                }
                1 if position < bytes.len() => {
                    bytes.remove(position);
                }
                2 => bytes.insert(position, random(&mut state) as u8),
                3 => bytes.truncate(position),
                _ => {
                    let source = bytes.clone();
                    if bytes.len() + source.len() <= 1_048_577 {
                        bytes.extend(source);
                    }
                }
            }
        }
        let iteration = Instant::now();
        active.store(
            start.elapsed().as_millis() as u64 + 1,
            std::sync::atomic::Ordering::SeqCst,
        );
        let result = std::panic::catch_unwind(|| iac_syntax::parse(&bytes));
        active.store(0, std::sync::atomic::Ordering::SeqCst);
        let elapsed = iteration.elapsed();
        longest = longest.max(elapsed);
        if result.is_err() || elapsed >= Duration::from_secs(5) {
            let directory =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugness-iac/corpus/fuzz/regress/syntax");
            fs::create_dir_all(&directory).unwrap();
            fs::write(
                directory.join(format!("seed-c0ffee-iteration-{count}.bin")),
                &bytes,
            )
            .unwrap();
        }
        let result = result.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        assert!(
            elapsed < Duration::from_secs(5),
            "input timeout at iteration {count}"
        );
        if !result.is_valid() {
            assert!(result.documents.is_empty());
        }
        count += 1;
        if count % 1000 == 0 {
            eprintln!(
                "iterations={count} elapsed_ms={} max_input_us={}",
                start.elapsed().as_millis(),
                longest.as_micros()
            );
        }
    }
    println!(
        "iterations={count} elapsed_ms={} max_input_us={} seeds={}",
        start.elapsed().as_millis(),
        longest.as_micros(),
        seeds.len()
    );
}
