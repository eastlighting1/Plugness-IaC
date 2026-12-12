//! Deterministic merge/run property campaign; no filesystem or network access.
use iac_merge::{
    kernel::{self, Origin, Tracked},
    run,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn tracked(value: Value, layer: &str) -> Tracked {
    Tracked {
        value,
        origins: BTreeMap::from([(
            "spec".into(),
            Origin {
                layer: layer.into(),
                source: if layer == "pack" {
                    "plugness:pack/fuzz@1".into()
                } else {
                    "blueprints/fuzz.yaml".into()
                },
                key_path: Some("spec".into()),
                line: None,
                column: None,
            },
        )]),
    }
}
fn words(s: &mut u64) -> Vec<Value> {
    (0..next(s) % 12)
        .map(|_| {
            json!(["Read", "Write", "Glob", "Bash", "\u{e000}", "\u{10000}"][next(s) as usize % 6])
        })
        .collect()
}
fn main() {
    let seconds = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "60".into())
        .parse::<u64>()
        .expect("seconds");
    assert!(seconds > 0);
    let started = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let watch = active.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let began = watch.load(Ordering::SeqCst);
            if began != 0 && started.elapsed().as_millis() as u64 + 1 >= began + 5000 {
                eprintln!("merge input watchdog exceeded5seconds");
                std::process::exit(124)
            }
        }
    });
    let mut state = 0x4d524731u64;
    let (mut count, mut merged, mut set_calls, mut accepted_sets) = (0u64, 0u64, 0u64, 0u64);
    let mut longest = Duration::ZERO;
    while started.elapsed() < Duration::from_secs(seconds) {
        active.store(started.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        let begin = Instant::now();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match count % 7 {
            0 => {
                let a = words(&mut state);
                let p = words(&mut state);
                let z = words(&mut state);
                let b = tracked(json!({"tools":a}), "pack");
                let o = tracked(json!({"tools":{"$prepend":p,"$append":z}}), "blueprint");
                let r = kernel::merge("Blueprint", &b, &o).unwrap();
                let mut expected: Vec<_> = p
                    .into_iter()
                    .chain(a)
                    .chain(z)
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                expected.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
                assert_eq!(r.value["tools"], json!(expected));
                let mut repeat = r.clone();
                kernel::canonicalize("Blueprint", &mut repeat).unwrap();
                assert_eq!(r, repeat);
                merged += 1;
            }
            1 => {
                let a = words(&mut state);
                let p = words(&mut state);
                let z = words(&mut state);
                let b = tracked(json!({"rules":a}), "pack");
                let o = tracked(json!({"rules":{"$prepend":p,"$append":z}}), "project");
                let r = kernel::merge("Policy", &b, &o).unwrap();
                assert_eq!(
                    r.value["rules"],
                    json!(p.into_iter().chain(a).chain(z).collect::<Vec<_>>())
                );
                merged += 1;
            }
            2 => {
                let n = next(&mut state) % 100;
                let b = tracked(
                    json!({"classes":{"standard":{"model":"sonnet","max_turns":40}}}),
                    "pack",
                );
                let o = tracked(json!({"classes":{"standard":{"max_turns":n}}}), "project");
                let r = kernel::merge("Project", &b, &o).unwrap();
                assert_eq!(r.value["classes"]["standard"]["max_turns"], n);
                assert_eq!(r.value["classes"]["standard"]["model"], "sonnet");
                merged += 1;
            }
            3 => {
                let b = tracked(json!({"schema":{"old":true}}), "pack");
                let values = [
                    json!({"$append":[1]}),
                    json!([]),
                    json!("text"),
                    json!({"required":["z","a","a"]}),
                ];
                let i = next(&mut state) as usize % values.len();
                let o = tracked(json!({"schema":values[i]}), "project");
                let r = kernel::merge("Check", &b, &o).unwrap();
                if i == 3 {
                    assert_eq!(r.value["schema"]["required"], json!(["a", "z"]))
                } else {
                    assert_eq!(r.value["schema"], values[i])
                }
                merged += 1;
            }
            4 => {
                let b = tracked(json!({"tools":"wrong-kind"}), "pack");
                let o = tracked(json!({"tools":{"$append":[]}}), "blueprint");
                assert_eq!(
                    kernel::merge("Blueprint", &b, &o).unwrap_err().code,
                    "PLG-5002"
                );
                merged += 1;
            }
            5 => {
                let b = tracked(
                    json!({"limits":{"deny_rules":[{"id":"p","decide":"deny"}]}}),
                    "pack",
                );
                let o = tracked(json!({"limits":{"deny_rules":[]}}), "project");
                assert_eq!(
                    kernel::merge("Project", &b, &o).unwrap().value["limits"]["deny_rules"]
                        .as_array()
                        .unwrap()
                        .len(),
                    1
                );
                merged += 1;
            }
            _ => {
                let mut resources = BTreeMap::from([(
                    ("Blueprint".into(), "a".into()),
                    tracked(
                        json!({"tools":["Read"],"instructions":"hi","shield":[]}),
                        "blueprint",
                    ),
                )]);
                let original = resources.clone();
                let keys = [
                    "spec.tools.$append",
                    "spec.instructions",
                    "spec.class",
                    "spec.policy",
                    "spec.use",
                    "spec.fence.fs",
                    "spec.tools[Read]",
                    "spec..bad",
                ];
                let values = [
                    "[Write]", "[]", "on", "null", "{a: 1}", "'hi'", "[*alias]", "[{x:]",
                ];
                let arg = format!(
                    "{}={}",
                    keys[next(&mut state) as usize % keys.len()],
                    values[next(&mut state) as usize % values.len()]
                );
                let args = vec![arg];
                let r = run::apply(&mut resources, Some("a"), &args);
                if r.is_err() {
                    assert_eq!(resources, original)
                } else {
                    accepted_sets += 1
                }
                let mut replay = original;
                let again = run::apply(&mut replay, Some("a"), &args);
                assert_eq!(r.is_ok(), again.is_ok());
                assert_eq!(resources, replay);
                set_calls += 1;
            }
        }));
        active.store(0, Ordering::SeqCst);
        longest = longest.max(begin.elapsed());
        if let Err(p) = result {
            eprintln!("panic_iteration={count} state={state}");
            std::panic::resume_unwind(p)
        }
        count += 1;
        if count % 10000 == 0 {
            println!(
                "iterations={count} merges={merged} set_calls={set_calls} accepted_sets={accepted_sets} elapsed_ms={} max_input_us={}",
                started.elapsed().as_millis(),
                longest.as_micros()
            )
        }
    }
    println!(
        "iterations={count} merges={merged} set_calls={set_calls} accepted_sets={accepted_sets} elapsed_ms={} max_input_us={} families=7",
        started.elapsed().as_millis(),
        longest.as_micros()
    );
}
