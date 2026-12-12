//! Deterministic structured envelope/schema campaign using the actual C3 API.
use iac_model::{Layer, SourceDocument};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_INPUT: usize = 65_536;
const PROJECT: &str = "apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: sample}\nspec: {domains: [default], classes: {worker: {model: model, max_turns: 10}}}\n";

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
fn base_spec(kind: &str) -> Value {
    match kind {
        "Project" => {
            json!({"domains":["default"],"classes":{"worker":{"model":"model","max_turns":10}}})
        }
        "Blueprint" => json!({"instructions":"task","tools":["Read"]}),
        "Policy" => json!({"rules":[]}),
        "Brief" => json!({"template":"{{goal}}"}),
        "Check" => json!({"schema":{"type":"object","properties":{"$append":{"type":"string"}}}}),
        "Connector" => json!({"kind":"http","target":"secret://service","tools":[]}),
        "Egress" => json!({"allow":[]}),
        "Budget" => json!({"limits":{"session_usd":"2.00"}}),
        "Cache" => json!({"task_types":["review"]}),
        "Watch" => json!({"alarms":[]}),
        "Extension" => json!({"type":"rule","runtime":"wasm"}),
        _ => json!({}),
    }
}
fn seeds() -> Vec<Vec<u8>> {
    let mut result = Vec::new();
    for kind in iac_model::KINDS {
        for variation in 0..12 {
            let mut document = json!({"apiVersion":"plugness/v1alpha1","kind":kind,"metadata":{"name":"example"},"spec":base_spec(kind)});
            match variation {
                0 => (),
                1 => document["spec"]["toools"] = json!(["Read"]),
                2 => document["spec"] = Value::Null,
                3 => document["metadata"]["name"] = json!("-Bad_name"),
                4 => document["apiVersion"] = json!("plugness/v9"),
                5 => document["metadata"]["description"] = json!("한".repeat(513)),
                6 => document["spec"]["use"] = json!(["plugness:pack/base@1"]),
                7 => {
                    document["spec"]["rules"] = json!([{"match":{"argv":["git"],"path":{"glob":"src/**"}},"apply":{"tools":{"$append":["Read"]}}}])
                }
                8 => document["spec"]["tools"] = json!({"$append":["Read"],"$prepend":["Grep"]}),
                9 => {
                    document["spec"]["schema"] = json!({"$append":[1],"nested":{"file":"file://literal"},"properties":{"$prepend":{"type":"string"}}})
                }
                10 => {
                    let mut deep = json!("leaf");
                    for _ in 0..20 {
                        deep = json!({"next":deep});
                    }
                    document["spec"]["wrapped"] = deep;
                }
                _ => {
                    document["spec"]["limits"] =
                        json!({"session_usd":"__DECIMAL__","max_turns":1.5})
                }
            }
            let text = serde_json::to_string(&document)
                .unwrap()
                .replace("\"__DECIMAL__\"", "2.00");
            result.push(if *kind == "Project" {
                text.into_bytes()
            } else {
                format!("{PROJECT}---\n{text}").into_bytes()
            });
        }
    }
    for pattern in [
        "(?i)secret",
        "(?=x)",
        "(x)\\1",
        "a{1001}",
        "a++",
        "(?:ab)+\\b",
        "[sS][eE]cret",
        "[",
    ] {
        let text = serde_json::to_string(&json!({"apiVersion":"plugness/v1alpha1","kind":"Shield","metadata":{"name":"patterns"},"spec":{"output":{"patterns":[{"id":"p","regex":pattern}]}}})).unwrap();
        result.push(format!("{PROJECT}---\n{text}").into_bytes());
    }
    for spec in [
        "{rules: [{id: r, tool: Read, match: {path: {glob: 'src/**'}, argv: [git]}, decide: allow}]}",
        "{rules: [{id: r, tool: Read, match: {all: [], path: {within: workcell}}, decide: allow}]}",
    ] {
        result.push(format!("{PROJECT}---\napiVersion: plugness/v1alpha1\nkind: Policy\nmetadata: {{name: paths}}\nspec: {spec}\n").into_bytes());
    }
    result.push(format!("{PROJECT}---\napiVersion: plugness/v1alpha1\nkind: Blueprnt\nmetdata: {{name: typo}}\nspec: {{}}\n").into_bytes());
    assert!(result.len() >= 100);
    assert!(result.iter().all(|bytes| bytes.len() <= MAX_INPUT));
    result
}

fn save_failure(bytes: &[u8], count: u64) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fuzz/regress/model");
    let saved = fs::create_dir_all(&directory).and_then(|()| {
        fs::write(
            directory.join(format!("seed-43334d-iteration-{count}.yaml")),
            bytes,
        )
    });
    if let Err(error) = saved {
        eprintln!("could not save model fuzz input: {error}");
    }
}

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .map(|value| value.parse().expect("positive seconds"))
        .unwrap_or(60);
    assert!(seconds > 0, "positive seconds required");
    let seeds = seeds();
    let start = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let input = Arc::new(Mutex::new((0u64, Vec::<u8>::new())));
    let watch = active.clone();
    let watched_input = input.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(10));
            let began = watch.load(Ordering::SeqCst);
            if began != 0 && start.elapsed().as_millis() as u64 + 1 >= began + 5000 {
                if let Ok(current) = watched_input.try_lock() {
                    save_failure(&current.1, current.0);
                }
                eprintln!("model watchdog exceeded five seconds");
                std::process::exit(124);
            }
        }
    });
    let mut state = 0x43334du64;
    let mut count = 0u64;
    let mut validated = 0u64;
    let mut accepted = 0u64;
    let mut longest = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(seconds) {
        let mut bytes = seeds[next(&mut state) as usize % seeds.len()].clone();
        // Most inputs retain envelopes/structured types to reach C3. A minority
        // also exercise malformed UTF-8, syntax, quoted values and long text.
        if next(&mut state) % 4 == 0 {
            for _ in 0..1 + next(&mut state) % 12 {
                let offset = next(&mut state) as usize % (bytes.len() + 1);
                match next(&mut state) % 4 {
                    0 if offset < bytes.len() => {
                        bytes[offset] = next(&mut state) as u8;
                    }
                    1 if offset < bytes.len() => {
                        bytes.remove(offset);
                    }
                    2 if bytes.len() < MAX_INPUT => {
                        bytes.insert(offset, next(&mut state) as u8);
                    }
                    _ if bytes.len() * 2 <= MAX_INPUT => {
                        bytes.extend_from_within(..);
                    }
                    _ => (),
                }
            }
        }
        assert!(bytes.len() <= MAX_INPUT);
        *input.lock().unwrap() = (count, bytes.clone());
        let began = Instant::now();
        active.store(start.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        let result = std::panic::catch_unwind(|| {
            let parsed = iac_syntax::parse(&bytes);
            if !parsed.is_valid() {
                return (false, false);
            }
            let documents = parsed
                .documents
                .into_iter()
                .map(|node| SourceDocument {
                    file: "plugness.yaml".into(),
                    node,
                    layer: Layer::Project,
                })
                .collect::<Vec<_>>();
            let report = iac_model::validate_documents(&documents);
            if !report.is_valid() {
                assert!(report.resources.is_empty());
            }
            for error in &report.diagnostics {
                assert!(error.code.starts_with("PLG-"));
                assert!(error.position.line > 0 && error.position.column > 0);
            }
            if count % 32 == 0 {
                let repeated = iac_model::validate_documents(&documents);
                assert_eq!(report.diagnostics, repeated.diagnostics);
                assert_eq!(
                    report
                        .resources
                        .iter()
                        .map(|r| (&r.kind, &r.name, &r.spec))
                        .collect::<Vec<_>>(),
                    repeated
                        .resources
                        .iter()
                        .map(|r| (&r.kind, &r.name, &r.spec))
                        .collect::<Vec<_>>()
                );
            }
            (true, report.is_valid())
        });
        active.store(0, Ordering::SeqCst);
        let elapsed = began.elapsed();
        longest = longest.max(elapsed);
        if result.is_err() || elapsed >= Duration::from_secs(5) {
            save_failure(&bytes, count);
        }
        let (did_validate, valid) = match result {
            Ok(value) => value,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        assert!(elapsed < Duration::from_secs(5), "slow model input {count}");
        validated += u64::from(did_validate);
        accepted += u64::from(valid);
        count += 1;
        if count % 1000 == 0 {
            eprintln!(
                "iterations={count} validated_calls={validated} accepted={accepted} elapsed_ms={} max_input_us={}",
                start.elapsed().as_millis(),
                longest.as_micros()
            );
        }
    }
    assert!(
        validated > 0 && accepted > 0,
        "campaign must reach actual C3 and valid resources"
    );
    println!(
        "iterations={count} validated_calls={validated} accepted={accepted} elapsed_ms={} max_input_us={} seeds={}",
        start.elapsed().as_millis(),
        longest.as_micros(),
        seeds.len()
    );
}
