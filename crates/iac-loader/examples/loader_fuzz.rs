//! Deterministic actual-loader path/reference campaign. No environment lookup.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Fixture {
    root: PathBuf,
    base: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/loader-fuzz");
        fs::create_dir_all(&base).unwrap();
        let base = fs::canonicalize(base).unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = base.join(format!("{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("safe")).unwrap();
        fs::create_dir(root.join("include")).unwrap();
        fs::write(root.join("safe/text.txt"), b"loader-fuzz-safe-text\r\n").unwrap();
        fs::write(root.join("include/a.yaml"), b"kind: Check\nspec: {}\n").unwrap();
        Self { root, base }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // This instance created the unique direct child; never remove a computed
        // ancestor or a directory that has been replaced with a link.
        if self.root.parent() == Some(self.base.as_path())
            && fs::symlink_metadata(&self.root).is_ok_and(|m| !m.file_type().is_symlink())
            && fs::canonicalize(&self.root).is_ok_and(|p| p == self.root)
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn seeds() -> Vec<String> {
    let mut seeds = [
        "include/a.yaml",
        "include/",
        "safe/text.txt",
        "missing.yaml",
        "",
        ".",
        "..",
        "../outside.yaml",
        "include/../../outside.yaml",
        "/etc/passwd",
        "C:/Windows/win.ini",
        "C:relative.yaml",
        "\\\\server\\share\\file.yaml",
        "include\\a.yaml",
        "include//a.yaml",
        "include/./a.yaml",
        "include/../a.yaml",
        "CON",
        "nul.yaml",
        "AUX.txt",
        "COM1.yaml",
        "LPT9.txt",
        "file. ",
        "a?b.yaml",
        "*.yaml",
        "${HOME}",
        "${API}/file",
        "file://include/a.yaml",
        "secret://example",
        "é.yaml",
        "e\u{301}.yaml",
        "straße.yaml",
        "strasse.yaml",
        "\u{10000}.yaml",
        "\u{e000}.yaml",
        "\u{202e}.yaml",
        "a\0b",
        "a\nb",
        "a\tb",
        "include/a.yml",
        "include/a.yaml/",
        "safe/text.txt/",
        "include/a.yaml:stream",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for n in 0..80 {
        seeds.push(format!("folder-{n:02}/{}.yaml", "x".repeat(n * 3 + 1)));
    }
    assert!(seeds.len() >= 100);
    seeds
}

fn document(candidate: &str, mode: u64) -> Vec<u8> {
    let quoted = serde_json::to_string(candidate).unwrap();
    let uri = serde_json::to_string(&format!("file://{candidate}")).unwrap();
    match mode % 4 {
        0 => format!("kind: Project\nspec: {{include: [{quoted}]}}\n"),
        1 => format!("kind: Blueprint\nspec: {{instructions: {uri}}}\n"),
        2 => format!("kind: Project\nspec:\n  rules:\n    - apply:\n        context:\n          references: [{uri}]\n"),
        _ => format!("kind: Check\nspec: {{schema: {uri}}}\n"),
    }.into_bytes()
}

fn save_failure(bytes: &[u8], count: u64) -> std::io::Result<()> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fuzz/regress/loader");
    fs::create_dir_all(&directory)?;
    fs::write(
        directory.join(format!("seed-4c4452-iteration-{count}.yaml")),
        bytes,
    )
}

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .map(|s| s.parse().expect("positive seconds"))
        .unwrap_or(60);
    assert!(seconds > 0, "positive seconds required");
    let fixture = Fixture::new();
    let seeds = seeds();
    let start = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let watch = active.clone();
    let current_iteration = Arc::new(AtomicU64::new(0));
    let watch_iteration = current_iteration.clone();
    let current_input = fixture.root.join("plugness.yaml");
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(10));
            let began = watch.load(Ordering::SeqCst);
            if began != 0 && start.elapsed().as_millis() as u64 + 1 >= began + 5000 {
                if let Ok(bytes) = fs::read(&current_input) {
                    if let Err(error) = save_failure(&bytes, watch_iteration.load(Ordering::SeqCst))
                    {
                        eprintln!("could not save watchdog input: {error}");
                    }
                }
                eprintln!("loader watchdog exceeded five seconds; current fixture retains input");
                std::process::exit(124);
            }
        }
    });
    let mut state = 0x4c4452u64;
    let mut count = 0;
    let mut longest = Duration::ZERO;
    let allowed = ["plugness.yaml", "include/a.yaml", "safe/text.txt"];
    while start.elapsed() < Duration::from_secs(seconds) {
        let candidate = &seeds[(next(&mut state) as usize) % seeds.len()];
        let mut bytes = document(candidate, next(&mut state));
        // Half the inputs preserve a structured reference to reach actual opens;
        // the remainder exercise malformed envelopes/scalars and path escapes.
        if next(&mut state) & 1 == 0 {
            for _ in 0..1 + next(&mut state) % 8 {
                let offset = next(&mut state) as usize % (bytes.len() + 1);
                match next(&mut state) % 3 {
                    0 if offset < bytes.len() => {
                        bytes[offset] = next(&mut state) as u8;
                    }
                    1 if offset < bytes.len() => {
                        bytes.remove(offset);
                    }
                    _ if bytes.len() < 1024 => bytes.insert(offset, next(&mut state) as u8),
                    _ => (),
                }
            }
        }
        assert!(bytes.len() <= 1024);
        fs::write(fixture.root.join("plugness.yaml"), &bytes).unwrap();
        let began = Instant::now();
        current_iteration.store(count, Ordering::SeqCst);
        active.store(start.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        let result = std::panic::catch_unwind(|| {
            if let Ok(project) = iac_loader::load(&fixture.root) {
                let known: Vec<_> = allowed
                    .iter()
                    .map(|p| fs::canonicalize(fixture.root.join(p)).unwrap())
                    .collect();
                for input in &project.inputs {
                    let path = fs::canonicalize(fixture.root.join(&input.path)).unwrap();
                    assert!(known.contains(&path), "unexpected input {}", input.path);
                    assert!(path.starts_with(&fixture.root));
                    assert_eq!(input.sha256.len(), 64);
                }
                for path in &project.read_order {
                    let real = fs::canonicalize(fixture.root.join(path)).unwrap();
                    assert!(known.contains(&real), "unexpected read {path}");
                }
            }
        });
        active.store(0, Ordering::SeqCst);
        let elapsed = began.elapsed();
        longest = longest.max(elapsed);
        if result.is_err() || elapsed >= Duration::from_secs(5) {
            if let Err(error) = save_failure(&bytes, count) {
                eprintln!("could not save failed input: {error}");
            }
        }
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
        assert!(
            elapsed < Duration::from_secs(5),
            "slow loader input {count}"
        );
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
