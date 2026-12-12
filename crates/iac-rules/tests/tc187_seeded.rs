//! TC187: reproducible 1000-case campaigns at the actual pure production boundaries.
use iac_merge::kernel::{Origin, Tracked};
use serde_json::{Value, json};
use std::collections::BTreeMap;
const SEED: u64 = 0x1870_2026_1202;
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn count(&mut self, max: usize) -> usize {
        (self.next() % max as u64) as usize
    }
    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            let j = self.count(i + 1);
            values.swap(i, j);
        }
    }
}
fn tracked(value: Value) -> Tracked {
    Tracked {
        value,
        origins: BTreeMap::from([(
            "spec".into(),
            Origin {
                layer: "project".into(),
                source: "fixture.yaml".into(),
                key_path: Some("spec".into()),
                line: Some(1),
                column: Some(1),
            },
        )]),
    }
}
fn envelope(kind: &str, name: &str, spec: Value) -> String {
    json!({"apiVersion":"plugness/v1alpha1","kind":kind,"metadata":{"name":name},"spec":spec})
        .to_string()
}
fn compile(files: &[(String, String)]) -> Value {
    let mut documents = Vec::new();
    for (path, text) in files {
        let parsed = iac_syntax::parse(text.as_bytes());
        assert!(parsed.is_valid());
        for (document_index, node) in parsed.documents.into_iter().enumerate() {
            documents.push(iac_loader::LoadedDocument {
                path: path.clone(),
                document_index,
                node,
            });
        }
    }
    let loaded = iac_loader::LoadedProject {
        documents,
        packs_lock: None,
        inputs: vec![],
        read_order: vec![],
    };
    let prepared = iac_packs::prepare::prepare(iac_packs::bundled(), &loaded).unwrap();
    let output = iac_merge::resolve(
        &prepared,
        iac_packs::bundled(),
        None,
        &[],
        Some(&iac_rules::Compiler),
    )
    .unwrap();
    json!(
        output
            .resources
            .iter()
            .map(|r| json!({"kind":r.kind,"name":r.name,"spec":r.spec}))
            .collect::<Vec<_>>()
    )
}
#[test]
fn tc187_file_order_1000() {
    let mut rng = Random(SEED);
    for case in 0..1000 {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let n = 2 + rng.count(6);
            let mut files = vec![(
                "plugness.yaml".into(),
                envelope(
                    "Project",
                    "app",
                    json!({"domains":["main"],"classes":{"standard":{"model":format!("m{case}"),"max_turns":1+rng.count(100)}}}),
                ),
            )];
            for i in 0..n {
                files.push((
                    format!(".plugness/blueprints/b{i}.yaml"),
                    envelope(
                        "Blueprint",
                        &format!("b{i}"),
                        json!({"instructions":format!("Task {case} item {i}"),"tools":["Read"]}),
                    ),
                ));
            }
            let expected = compile(&files);
            rng.shuffle(&mut files);
            let actual = compile(&files);
            assert_eq!(
                actual, expected,
                "seed={SEED:#x} property=file-order case={case}"
            );
        }));
        if let Err(error) = result {
            eprintln!(
                "TC187 failure base_seed={SEED:#x} case={case}; property seed is base XOR its documented index"
            );
            std::panic::resume_unwind(error);
        }
    }
    println!("seed={SEED:#x} property=file-order cases=1000");
}
#[test]
fn tc187_canonical_set_order_1000() {
    let mut rng = Random(SEED ^ 1);
    for case in 0..1000 {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let n = 1 + rng.count(16);
            let tools: Vec<_> = (0..n).map(|i| format!("tool{case}-{i}")).collect();
            let mut shuffled = tools.clone();
            rng.shuffle(&mut shuffled);
            let mut a = tracked(json!({"tools":tools}));
            let mut b = tracked(json!({"tools":shuffled}));
            iac_merge::kernel::canonicalize("Blueprint", &mut a).unwrap();
            iac_merge::kernel::canonicalize("Blueprint", &mut b).unwrap();
            assert_eq!(
                a.value,
                b.value,
                "seed={:#x} property=set-order case={case}",
                SEED ^ 1
            );
            let before = a.value.clone();
            iac_merge::kernel::canonicalize("Blueprint", &mut a).unwrap();
            assert_eq!(a.value, before);
        }));
        if let Err(error) = result {
            eprintln!(
                "TC187 failure base_seed={SEED:#x} case={case}; property seed is base XOR its documented index"
            );
            std::panic::resume_unwind(error);
        }
    }
    println!("seed={:#x} property=set-order cases=1000", SEED ^ 1);
}
#[test]
fn tc187_prepend_append_formula_1000() {
    let mut rng = Random(SEED ^ 2);
    for case in 0..1000 {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut sequence = |prefix: &str| -> Vec<Value> {
                (0..rng.count(12))
                .map(|i| json!({"id":format!("{prefix}{case}-{i}"),"tool":"Read","decide":"allow"}))
                .collect()
            };
            let base = sequence("base");
            let prepend = sequence("pre");
            let append = sequence("post");
            let expected: Vec<_> = prepend
                .iter()
                .chain(&base)
                .chain(&append)
                .cloned()
                .collect();
            let output = iac_merge::kernel::merge(
                "Policy",
                &tracked(json!({"rules":base})),
                &tracked(json!({"rules":{"$append":append,"$prepend":prepend}})),
            )
            .unwrap();
            assert_eq!(
                output.value["rules"],
                json!(expected),
                "seed={:#x} property=list-formula case={case}",
                SEED ^ 2
            );
        }));
        if let Err(error) = result {
            eprintln!(
                "TC187 failure base_seed={SEED:#x} case={case}; property seed is base XOR its documented index"
            );
            std::panic::resume_unwind(error);
        }
    }
    println!("seed={:#x} property=list-formula cases=1000", SEED ^ 2);
}
#[test]
fn tc187_pack_hash_lf_crlf_bom_1000() {
    use iac_packs::catalog::{Catalog, File, content_hash};
    use iac_packs::resolver::Scope;
    let mut rng = Random(SEED ^ 3);
    for case in 0..1000 {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let content = format!(
                "# seeded {}\n{}\n",
                rng.next(),
                envelope(
                    "Blueprint",
                    "pack-defaults",
                    json!({"instructions":format!("Line {case}\nUnicode 한글 {}",rng.next()),"tools":["Read"]})
                )
            );
            let files = vec![File {
                path: "defaults.yaml".into(),
                content: content.clone(),
            }];
            let hash = content_hash("generated", 1, &Scope::Any, &[], &files).unwrap();
            let metadata = format!(
                "apiVersion: plugness/v1alpha1\nkind: PackMeta\nname: generated\nversion: 1\ndescription: Generated\nscope: any\nuses: []\ncontentSha256: {hash}\n"
            );
            let lf: Vec<(String, Vec<u8>)> = vec![
                ("generated/1/defaults.yaml".into(), content.into_bytes()),
                ("generated/1/pack.meta.yaml".into(), metadata.into_bytes()),
            ];
            let mut crlf: Vec<_> = lf
                .iter()
                .map(|(p, b)| {
                    let mut out = if case % 2 == 0 {
                        vec![0xef, 0xbb, 0xbf]
                    } else {
                        vec![]
                    };
                    out.extend(
                        String::from_utf8(b.clone())
                            .unwrap()
                            .replace('\n', "\r\n")
                            .as_bytes(),
                    );
                    (p.clone(), out)
                })
                .collect();
            rng.shuffle(&mut crlf);
            let a = Catalog::from_files(&lf).unwrap();
            let b = Catalog::from_files(&crlf).unwrap();
            assert_eq!(
                a.packs[0].descriptor.content_sha256,
                b.packs[0].descriptor.content_sha256,
                "seed={:#x} property=pack-newlines case={case}",
                SEED ^ 3
            );
            assert_eq!(a.packs[0].files, b.packs[0].files);
        }));
        if let Err(error) = result {
            eprintln!(
                "TC187 failure base_seed={SEED:#x} case={case}; property seed is base XOR its documented index"
            );
            std::panic::resume_unwind(error);
        }
    }
    println!("seed={:#x} property=pack-newlines cases=1000", SEED ^ 3);
}
#[test]
fn tc187_single_edit_suggestions_1000() {
    let mut rng = Random(SEED ^ 4);
    let candidates: Vec<String> = [
        "instructions",
        "tools",
        "policy",
        "domains",
        "budget",
        "delegate",
        "fence",
        "context",
        "check",
        "shield",
        "handle",
        "egress",
        "rules",
        "class",
        "web",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for case in 0..1000 {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let original = &candidates[rng.count(candidates.len())];
            let mut chars: Vec<_> = original.chars().collect();
            let index = rng.count(chars.len());
            match case % 4 {
                0 => {
                    chars.insert(index, 'z');
                }
                1 => {
                    chars.remove(index);
                }
                2 => {
                    chars[index] = 'z';
                }
                _ => {
                    let other = (index + 1) % chars.len();
                    chars.swap(index, other);
                    if index == chars.len() - 1 {
                        chars.swap(index, other);
                        chars.insert(index, 'z');
                    }
                }
            }
            let typo: String = chars.into_iter().collect();
            let mut reversed = candidates.clone();
            rng.shuffle(&mut reversed);
            let a = iac_model::hints::suggestion(&typo, &candidates);
            let b = iac_model::hints::suggestion(&typo, &reversed);
            assert_eq!(
                a,
                Some(original.clone()),
                "seed={:#x} property=single-edit case={case} typo={typo}",
                SEED ^ 4
            );
            assert_eq!(a, b, "candidate order affected suggestion at case={case}");
        }));
        if let Err(error) = result {
            eprintln!(
                "TC187 failure base_seed={SEED:#x} case={case}; property seed is base XOR its documented index"
            );
            std::panic::resume_unwind(error);
        }
    }
    println!("seed={:#x} property=single-edit cases=1000", SEED ^ 4);
}
