use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
const PROJECT: &str = "apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: sample}\nspec: {domains: [main], classes: {standard: {model: model, max_turns: 10}}}\n";
struct Temp {
    root: PathBuf,
    parent: PathBuf,
}
impl Temp {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&p).unwrap();
        let parent = p.canonicalize().unwrap();
        let root = parent.join(format!(
            "invalid-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self { root, parent }
    }
    fn write(&self, p: &str, s: &[u8]) {
        let path = self.root.join(p);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, s).unwrap();
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        assert_eq!(self.root.parent(), Some(self.parent.as_path()));
        assert_eq!(self.root.canonicalize().unwrap(), self.root);
        fs::remove_dir_all(&self.root).unwrap();
    }
}
fn tuple(error: iac_loader::LoadError, root: &Path) -> Value {
    let path = error
        .path
        .replace(root.to_str().unwrap(), ".")
        .replace('\\', "/");
    json!({"code":error.code,"file":path,"line":error.position.as_ref().map(|p|p.line),"column":error.position.as_ref().map(|p|p.column)})
}
#[test]
fn yf_tst_04_dynamic_loader_invalid_corpus() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/yaml/invalid");
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("dynamic.json")).unwrap()).unwrap();
    for case in cases.iter().filter(|c| c["stage"] == "loader") {
        let t = Temp::new();
        let recipe = case["recipe"].as_str().unwrap();
        if recipe != "missing-entry" {
            t.write("plugness.yaml", PROJECT.as_bytes());
        }
        match recipe{
 "missing-entry"=>(),
 "missing-include"=>t.write("plugness.yaml",PROJECT.replace("spec: {","spec: {include: [missing.yaml], ").as_bytes()),
 "outside-reference"=>t.write(".plugness/blueprints/a.yaml",b"apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a}\nspec: {instructions: file://../secret.txt, tools: [Read]}\n"),
 "oversize-file"=>t.write("plugness.yaml",&vec![b'x';1_048_577]),
 "forbidden-extension"=>t.write(".plugness/policies/bad.yml",b"x"),
 "empty-include"=>{fs::create_dir(t.root.join("empty")).unwrap();t.write("plugness.yaml",PROJECT.replace("spec: {","spec: {include: [empty/], ").as_bytes());},
 "nonmapping"=>t.write("plugness.yaml",b"1\n"),
 _=>panic!("unknown recipe"),
 }
        let result = tuple(iac_loader::load(&t.root).unwrap_err(), &t.root);
        assert_eq!(result, case["expected"], "{recipe}");
    }
}
#[test]
fn yf_tst_04_dynamic_pack_and_shape_corpus() {
    use iac_packs::resolver::{self, PackDescriptor, PackId, Scope};
    let catalog = iac_packs::bundled()
        .packs
        .iter()
        .map(|p| p.descriptor.clone())
        .collect::<Vec<_>>();
    for (reference, code) in [
        ("plugness:pack/starter", "PLG-1101"),
        ("plugness:pack/unknown@1", "PLG-1102"),
        ("plugness:pack/starter@99", "PLG-1103"),
        ("https://example.invalid/p@1", "PLG-1401"),
    ] {
        let e = resolver::resolve(&catalog, &[reference.into()], &BTreeMap::new()).unwrap_err();
        assert_eq!(e.code, code);
    }
    let cyc = PackDescriptor {
        id: PackId {
            name: "cycle".into(),
            version: 1,
        },
        scope: Scope::Any,
        uses: vec!["plugness:pack/cycle@1".into()],
        content_sha256: "0".repeat(64),
    };
    assert_eq!(
        resolver::resolve(&[cyc], &["plugness:pack/cycle@1".into()], &BTreeMap::new())
            .unwrap_err()
            .code,
        "PLG-1003"
    );
    use iac_merge::kernel::{Origin, Tracked, merge};
    let tracked = |value, source: &str| Tracked {
        value,
        origins: BTreeMap::from([(
            "spec".into(),
            Origin {
                layer: "project".into(),
                source: source.into(),
                key_path: Some("spec".into()),
                line: Some(1),
                column: Some(1),
            },
        )]),
    };
    let e = merge(
        "Blueprint",
        &tracked(json!({"class":{}}), "base.yaml"),
        &tracked(json!({"class":"standard"}), "overlay.yaml"),
    )
    .unwrap_err();
    assert_eq!(e.code, "PLG-5001");
    assert_eq!(e.origins.len(), 2);
    let warning = iac_packs::lock::compare(
        &[iac_packs::lock::LockEntry {
            name: "starter".into(),
            version: 1,
            content_sha256: "0".repeat(64),
        }],
        None,
    );
    assert_eq!(warning[0].code, "PLG-1201");
}
#[test]
fn yf_tst_04_three_parser_limit_and_encoding_cases() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/yaml/invalid");
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("bounds.json")).unwrap()).unwrap();
    for case in cases {
        let bytes = match case["recipe"].as_str().unwrap() {
            "long-scalar" => vec![b'x'; 65_537],
            "long-key" => {
                let mut v = vec![b'a'; 257];
                v.extend_from_slice(b": x");
                v
            }
            "long-file" => vec![b'x'; 1_048_577],
            "invalid-utf8" => vec![0xff],
            "control" => vec![1],
            "utf16" => vec![0xff, 0xfe, b'x', 0],
            _ => panic!("unknown recipe"),
        };
        let r = iac_syntax::parse(&bytes);
        assert_eq!(r.diagnostics.len(), 1);
        let d = &r.diagnostics[0];
        assert_eq!(
            json!({"code":d.code,"file":case["expected"]["file"],"line":d.position.line,"column":d.position.column}),
            case["expected"]
        );
    }
}

#[test]
fn yf_tst_04_dynamic_link_escape_has_exact_diagnostic_tuple() {
    let t = Temp::new();
    let outside = Temp::new();
    outside.write("secret.yaml", b"private");
    let link = t.root.join("outside");
    #[cfg(windows)]
    {
        let target = outside.root.to_str().unwrap().trim_start_matches(r"\\?\");
        let link_text = link.to_str().unwrap().trim_start_matches(r"\\?\");
        let out = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J", link_text, target])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside.root, &link).unwrap();
    let secure = iac_loader::secure::SecureRoot::new(&t.root).unwrap();
    let result = tuple(secure.open("outside/secret.yaml").unwrap_err(), &t.root);
    assert_eq!(
        result,
        json!({"code":"PLG-1006","file":"outside/secret.yaml","line":null,"column":null})
    );
    #[cfg(windows)]
    fs::remove_dir(&link).unwrap();
    #[cfg(unix)]
    fs::remove_file(&link).unwrap();
    assert_eq!(
        fs::read(outside.root.join("secret.yaml")).unwrap(),
        b"private"
    );
}
#[test]
fn yf_tst_04_pure_catalog_cycle_and_shape_wire_corpus() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/yaml/invalid");
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("pure.json")).unwrap()).unwrap();
    for case in cases {
        let d = if case["stage"] == "resolver" {
            use iac_packs::resolver::{self, PackDescriptor, PackId, Scope};
            let catalog: Vec<_> = case["catalog"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| PackDescriptor {
                    id: PackId {
                        name: p["name"].as_str().unwrap().into(),
                        version: p["version"].as_u64().unwrap(),
                    },
                    scope: Scope::Any,
                    uses: p["uses"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().into())
                        .collect(),
                    content_sha256: "0".repeat(64),
                })
                .collect();
            let e = resolver::resolve(
                &catalog,
                &["plugness:pack/cycle@1".into()],
                &BTreeMap::new(),
            )
            .unwrap_err();
            iac_diagnostics::from_pack(&iac_packs::catalog::PackError::new(e.code, e.message))
        } else {
            use iac_merge::kernel::{Origin, Tracked, merge};
            let tracked = |value, source: &str| Tracked {
                value,
                origins: BTreeMap::from([(
                    "spec".into(),
                    Origin {
                        layer: "project".into(),
                        source: source.into(),
                        key_path: Some("spec".into()),
                        line: Some(1),
                        column: Some(1),
                    },
                )]),
            };
            let e = merge(
                "Blueprint",
                &tracked(case["base"].clone(), "base.yaml"),
                &tracked(case["overlay"].clone(), "overlay.yaml"),
            )
            .unwrap_err();
            iac_diagnostics::from_merge(&e, None)
        };
        assert_eq!(
            json!({"code":d.code,"file":d.file,"line":d.line,"column":d.column}),
            case["expected"]
        );
    }
}
