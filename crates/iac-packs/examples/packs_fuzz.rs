//! Deterministic in-memory resolver and lock mutation campaign. No file access.
use iac_packs::{
    lock,
    resolver::{self, PackDescriptor, PackId, Scope},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_INPUT: usize = 65_536;
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
fn locks() -> Vec<Vec<u8>> {
    let mut seeds = vec![
        b"lockVersion: 1\npacks: []\n".to_vec(),
        vec![],
        b"[]".to_vec(),
        b"lockVersion: 1\npacks: []\n---\n{}".to_vec(),
    ];
    for name in ["readonly", "-bad", "A", "null"] {
        for version in ["1", "0", "'1'", "18446744073709551616"] {
            for hash in [
                "'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'",
                "null",
                "'ABC'",
            ] {
                seeds.push(format!("lockVersion: 1\npacks:\n  - name: {name}\n    version: {version}\n    contentSha256: {hash}\n").into_bytes());
            }
        }
    }
    seeds
}
fn mutate(bytes: &mut Vec<u8>, state: &mut u64) {
    for _ in 0..1 + next(state) % 12 {
        let offset = next(state) as usize % (bytes.len() + 1);
        match next(state) % 4 {
            0 if offset < bytes.len() => bytes[offset] = next(state) as u8,
            1 if offset < bytes.len() => {
                bytes.remove(offset);
            }
            2 if bytes.len() < MAX_INPUT => bytes.insert(offset, next(state) as u8),
            _ if bytes.len() * 2 <= MAX_INPUT => bytes.extend_from_within(..),
            _ => (),
        }
    }
}
fn graph(
    state: &mut u64,
) -> (
    Vec<PackDescriptor>,
    Vec<String>,
    BTreeMap<String, Vec<String>>,
) {
    let size = 1 + next(state) as usize % 12;
    let mut catalog = (0..size)
        .map(|n| PackDescriptor {
            id: PackId {
                name: format!("p{n}"),
                version: 1,
            },
            scope: Scope::Any,
            uses: Vec::new(),
            content_sha256: "a".repeat(64),
        })
        .collect::<Vec<_>>();
    let mode = next(state) % 7;
    for (n, p) in catalog.iter_mut().enumerate() {
        if mode == 0 && n + 1 < size {
            p.uses.push(format!("plugness:pack/p{}@1", n + 1));
        }
        if mode == 1 || mode == 2 {
            for _ in 0..next(state) % 4 {
                p.uses
                    .push(format!("plugness:pack/p{}@1", next(state) as usize % size));
            }
        }
        if mode == 3 && n % 2 == 0 {
            p.scope = Scope::Project;
        }
    }
    let mut project = vec!["plugness:pack/p0@1".to_owned()];
    let mut blueprints = BTreeMap::new();
    for n in 0..next(state) % 4 {
        blueprints.insert(
            format!("b{n}"),
            vec![format!("plugness:pack/p{}@1", next(state) as usize % size)],
        );
    }
    if mode == 4 {
        let mut other = catalog[0].clone();
        other.id.version = 2;
        catalog.push(other);
        blueprints.insert("conflict".into(), vec!["plugness:pack/p0@2".into()]);
    }
    if mode == 5 {
        project.push(project[0].clone());
    }
    if mode == 6 {
        let malformed = [
            "https://x/a@1",
            "plugness:pack/p0",
            "plugness:pack/p0@latest",
            "plugness:pack/missing@1",
            "plugness:pack/p0@2",
            "plugness:pack/-bad@1",
        ];
        project[0] = malformed[next(state) as usize % malformed.len()].into();
    }
    (catalog, project, blueprints)
}
fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .map(|v| v.parse().expect("positive seconds"))
        .unwrap_or(60);
    assert!(seconds > 0, "positive seconds required");
    let seeds = locks();
    let start = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let current = Arc::new(AtomicU64::new(0));
    let watch = active.clone();
    let watched_count = current.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(10));
            let began = watch.load(Ordering::SeqCst);
            if began != 0 && start.elapsed().as_millis() as u64 + 1 >= began + 5000 {
                println!(
                    "watchdog=failed iteration={} seed=0x50434b31",
                    watched_count.load(Ordering::SeqCst)
                );
                std::process::exit(124);
            }
        }
    });
    let mut state = 0x50434b31;
    let mut count = 0;
    let mut parsed = 0;
    let mut resolved = 0;
    let mut longest = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(seconds) {
        let mut bytes = seeds[next(&mut state) as usize % seeds.len()].clone();
        if next(&mut state) % 3 == 0 {
            mutate(&mut bytes, &mut state);
        }
        let (catalog, project, blueprints) = graph(&mut state);
        current.store(count, Ordering::SeqCst);
        active.store(start.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        let began = Instant::now();
        let result = std::panic::catch_unwind(|| {
            let lock = lock::parse(&bytes);
            let resolution = resolver::resolve(&catalog, &project, &blueprints);
            if count % 32 == 0 {
                assert_eq!(lock, lock::parse(&bytes));
                assert_eq!(
                    resolution,
                    resolver::resolve(&catalog, &project, &blueprints)
                );
            }
            if let Err(errors) = &lock {
                assert!(!errors.is_empty());
                for e in errors {
                    assert!(e.code.starts_with("PLG-"));
                    assert!(e.position.line > 0 && e.position.column > 0);
                }
            }
            if let Ok(r) = &resolution {
                assert_eq!(
                    r.resources.len(),
                    r.resources.iter().collect::<BTreeSet<_>>().len()
                );
                assert_eq!(r.inputs.len(), r.resources.len());
                assert!(r.inputs.windows(2).all(|w| w[0].path < w[1].path));
                let effective = r
                    .resources
                    .iter()
                    .map(|id| lock::LockEntry {
                        name: id.name.clone(),
                        version: id.version,
                        content_sha256: "a".repeat(64),
                    })
                    .collect::<Vec<_>>();
                let warnings = lock::compare(&effective, lock.as_ref().ok());
                assert!(warnings.len() <= effective.len());
                assert!(warnings.iter().all(|w| w.code == "PLG-1201"));
            }
            (lock.is_ok(), resolution.is_ok())
        });
        active.store(0, Ordering::SeqCst);
        let elapsed = began.elapsed();
        longest = longest.max(elapsed);
        let (valid_lock, valid_resolution) = result.unwrap_or_else(|panic| {
            println!("panic_iteration={count} seed=0x50434b31");
            std::panic::resume_unwind(panic)
        });
        assert!(elapsed < Duration::from_secs(5), "slow iteration {count}");
        parsed += u64::from(valid_lock);
        resolved += u64::from(valid_resolution);
        count += 1;
        if count % 10000 == 0 {
            println!(
                "iterations={count} parsed_locks={parsed} resolved_graphs={resolved} elapsed_ms={} max_input_us={}",
                start.elapsed().as_millis(),
                longest.as_micros()
            );
        }
    }
    println!(
        "iterations={count} parsed_locks={parsed} resolved_graphs={resolved} elapsed_ms={} max_input_us={} seeds={}",
        start.elapsed().as_millis(),
        longest.as_micros(),
        seeds.len()
    );
}
