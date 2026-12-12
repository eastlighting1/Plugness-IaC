//! Local performance evidence; writes only owned fixtures below workspace target.
use iac_protocol::{CompileParams, compile::compile};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
struct Fixture {
    root: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&parent).unwrap();
        let parent = parent.canonicalize().unwrap();
        let root = parent.join(format!("m1-performance-{}-{name}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { root, parent }
    }
    fn write(&self, path: &str, text: &str) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.root.parent(), Some(self.parent.as_path()));
        assert_eq!(self.root.canonicalize().unwrap(), self.root);
        fs::remove_dir_all(&self.root).unwrap();
    }
}
fn project() -> String {
    "apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: performance}\nspec:\n  use: [plugness:pack/starter@1]\n  domains: [main]\n".into()
}
fn doc(kind: &str, name: &str, spec: &serde_json::Value) -> String {
    format!(
        "{}\n",
        json!({"apiVersion":"plugness/v1alpha1","kind":kind,"metadata":{"name":name},"spec":spec})
    )
}
fn bytes(root: &Path) -> u64 {
    fs::read_dir(root)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                bytes(&e.path())
            } else {
                e.metadata().unwrap().len()
            }
        })
        .sum()
}
fn main() {
    let timer = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let a = active.clone();
    let d = done.clone();
    std::thread::spawn(move || {
        while !d.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            let started = a.load(Ordering::Relaxed);
            if started != 0 && timer.elapsed().as_millis() as u64 + 1 > started + 30000 {
                eprintln!("compile exceeded30seconddeadline");
                std::process::exit(2);
            }
        }
    });
    // Values are rounded upward so every advertised near-limit case reaches 90%.
    // Sealed catalog pack depth and OS-dependent link hops have separate boundary
    // tests; they cannot be supplied as portable, valid authoring configurations.
    for case in [
        "combined",
        "single-file",
        "scalar",
        "depth",
        "documents",
        "collection",
        "key",
        "nodes",
        "ir-bytes",
        "includes",
        "sets",
        "template-depth",
        "diagnostics",
    ] {
        let fixture = Fixture::new(case);
        fixture.write("plugness.yaml", &project());
        let mut requested_resources = 1usize;
        let mut files = 1usize;
        let mut sets = Vec::new();
        let mut blueprint = None;
        let mut target = json!({});
        match case {
            "combined" => {
                let target_total = 15 * 1024 * 1024usize;
                let file_size = (target_total - project().len()) / 921;
                for n in 0..921 {
                    let mut text = doc("Shield", &format!("s-{}", 2 * n), &json!({}));
                    text.push_str("---\n");
                    text.push_str(&doc("Shield", &format!("s-{}", 2 * n + 1), &json!({})));
                    if text.len() < file_size {
                        text.push('#');
                        text.push_str(&"x".repeat(file_size - text.len() - 1));
                        text.push('\n');
                    }
                    fixture.write(&format!(".plugness/shields/{n}.yaml"), &text);
                }
                files = 922;
                requested_resources = 1843;
            }
            "single-file" => {
                let mut text = doc("Shield", "single", &json!({}));
                let size = 943718;
                let padding = size - text.len() - 2;
                text.push('#');
                text.push_str(&"x".repeat(padding));
                text.push('\n');
                fixture.write(".plugness/shields/single.yaml", &text);
                files += 1;
                requested_resources += 1;
            }
            "scalar" => {
                fixture.write(
                    ".plugness/briefs/template.yaml",
                    &doc("Brief", "long", &json!({"template":"x".repeat(58982)})),
                );
                files += 1;
                requested_resources += 1;
            }
            "depth" => {
                let mut value = json!({"argv":[{"any":["git"]}]});
                for _ in 0..7 {
                    value = json!({"all":[value]});
                }
                fixture.write(
                    ".plugness/policies/deep.yaml",
                    &doc("Policy", "deep", &json!({"rules":[{"id":"deep","tool":"Bash","match":value,"decide":"allow"}]})),
                );
                target = json!({"yaml_collection_depth":22,"limit":24,"condition_depth":8});
                files += 1;
                requested_resources += 1;
            }
            "documents" | "nodes" => {
                let mut text = String::new();
                for n in 0..231 {
                    if n != 0 {
                        text.push_str("---\n");
                    }
                    text.push_str(&if case == "nodes" {
                        doc(
                            "Check",
                            &format!("check-{n}"),
                            &json!({"schema":{"const":vec![0;380]}}),
                        )
                    } else {
                        doc("Shield", &format!("shield-{n}"), &json!({}))
                    });
                }
                let directory = if case == "nodes" { "checks" } else { "shields" };
                fixture.write(&format!(".plugness/{directory}/many.yaml"), &text);
                target = if case == "nodes" {
                    json!({"ast_nodes":231*395,"limit":100000})
                } else {
                    json!({"documents":231,"limit":256})
                };
                files += 1;
                requested_resources += 231;
            }
            "collection" | "key" => {
                let value = if case == "collection" {
                    json!(vec![0; 7373])
                } else {
                    let mut value = serde_json::Map::new();
                    value.insert("k".repeat(231), json!("x"));
                    serde_json::Value::Object(value)
                };
                fixture.write(
                    ".plugness/checks/large.yaml",
                    &doc("Check", "large", &json!({"schema":{"const":value}})),
                );
                target = if case == "collection" {
                    json!({"collection_items":7373,"limit":8192})
                } else {
                    json!({"key_bytes":231,"limit":256})
                };
                files += 1;
                requested_resources += 1;
            }
            "ir-bytes" => {
                for n in 0..120 {
                    fixture.write(
                        &format!(".plugness/briefs/b-{n}.yaml"),
                        &doc(
                            "Brief",
                            &format!("b-{n}"),
                            &json!({"template":"x".repeat(63000)}),
                        ),
                    );
                }
                target = json!({"minimum_ir_bytes":7549748,"limit":8388608});
                files += 120;
                requested_resources += 120;
            }
            "includes" => {
                let includes: Vec<_> = (0..922).map(|n| format!("extra/s-{n}.yaml")).collect();
                fixture.write("plugness.yaml", &doc("Project", "performance", &json!({"use":["plugness:pack/starter@1"],"domains":["main"],"include":includes})));
                for (n, path) in includes.iter().enumerate() {
                    fixture.write(path, &doc("Shield", &format!("s-{n}"), &json!({})));
                }
                target = json!({"include_entries":922,"limit":1024});
                files += 922;
                requested_resources += 922;
            }
            "sets" => {
                fixture.write(
                    ".plugness/blueprints/worker.yaml",
                    &doc(
                        "Blueprint",
                        "worker",
                        &json!({"instructions":"Task","tools":["Read"]}),
                    ),
                );
                sets = (0..231)
                    .map(|n| format!("spec.instructions=step-{n}"))
                    .collect();
                blueprint = Some("worker".into());
                target = json!({"set_args":231,"limit":256});
                files += 1;
                requested_resources += 1;
            }
            "template-depth" => {
                let template = format!("{}x{}", "{{#if goal}}".repeat(8), "{{/if}}".repeat(8));
                fixture.write(
                    ".plugness/briefs/nested.yaml",
                    &doc("Brief", "nested", &json!({"template":template})),
                );
                target = json!({"template_depth":8,"limit":8});
                files += 1;
                requested_resources += 1;
            }
            "diagnostics" => {
                fixture.write(
                    ".plugness/checks/shared.yaml",
                    &doc("Check", "shared", &json!({"schema":{"type":"object"}})),
                );
                for group in 0..4 {
                    let rules: Vec<_> = (0..230).map(|n| json!({"id":format!("fields_{group}_{n}"),"when":"on_complete","apply":{"output":{"required_fields":[format!("field_{group}_{n}")]}}})).collect();
                    fixture.write(&format!(".plugness/blueprints/worker-{group}.yaml"), &doc("Blueprint", &format!("worker-{group}"), &json!({"instructions":"Task","tools":["Read"],"check":"shared","rules":rules})));
                }
                target = json!({"shared_check_warnings":920,"limit":1000});
                files += 5;
                requested_resources += 5;
            }
            _ => unreachable!(),
        }
        let total_bytes = bytes(&fixture.root);
        let params = CompileParams {
            root: fixture.root.clone(),
            domain: None,
            blueprint,
            sets,
        };
        active.store(timer.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
        let begin = Instant::now();
        let result = compile(&params, &"0".repeat(64)).expect("protocol compilation failure");
        let elapsed = begin.elapsed();
        active.store(0, Ordering::Relaxed);
        assert!(elapsed < Duration::from_secs(30));
        let accepted = !result["ir"].is_null();
        let ir_bytes = serde_json::to_vec(&result["ir"]).unwrap().len();
        println!(
            "{}",
            json!({"case":case,"target":target,"ir_bytes":ir_bytes,"files":files,"requested_resources":requested_resources,"source_bytes":total_bytes,"elapsed_ms":elapsed.as_millis(),"under_10_second_margin":elapsed<Duration::from_secs(10),"under_30_second_deadline":true,"accepted":accepted,"emitted_resources":result["ir"]["resources"].as_array().map(Vec::len),"diagnostic_codes":result["diagnostics"].as_array().unwrap().iter().map(|d|d["code"].clone()).collect::<Vec<_>>()})
        );
        if case == "ir-bytes" {
            assert!((7549748..=8388608).contains(&ir_bytes));
        }
        if case == "diagnostics" {
            assert_eq!(
                result["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|d| d["code"] == "PLG-5004")
                    .count(),
                920
            );
        }
        if case == "sets" {
            let worker = result["ir"]["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "Blueprint" && r["name"] == "worker")
                .unwrap();
            assert_eq!(worker["spec"]["instructions"], "step-230");
        }
        assert!(
            accepted,
            "performance fixture must compile successfully: {case}"
        );
    }
    done.store(true, Ordering::Relaxed);
}
