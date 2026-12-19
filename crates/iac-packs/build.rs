#![allow(dead_code)]
#[path = "src/catalog.rs"]
mod catalog;
#[path = "src/resolver.rs"]
mod resolver;
use std::{fs, path::Path};
fn walk(root: &Path, dir: &Path, output: &mut Vec<(String, Vec<u8>)>, packs: bool) {
    for entry in fs::read_dir(dir).expect("asset directory") {
        let entry = entry.unwrap();
        let path = entry.path();
        assert!(!entry.file_type().unwrap().is_symlink(), "asset symlink");
        if path.is_dir() {
            if packs && entry.file_name() == "probe" {
                continue;
            }
            walk(root, &path, output, packs);
        } else {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            if packs && relative == "RELEASED.yaml" {
                continue;
            }
            output.push((relative, fs::read(path).unwrap()));
        }
    }
}
fn main() {
    let root = Path::new("../../plugness-iac");
    let mut files = Vec::new();
    walk(&root.join("packs"), &root.join("packs"), &mut files, true);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    println!("cargo:rerun-if-changed=../../plugness-iac/packs");
    println!("cargo:rerun-if-changed=../../plugness-iac/presets");
    let catalog = catalog::Catalog::from_files(&files)
        .unwrap_or_else(|e| panic!("pack build validation: {} {}", e.code, e.message));
    let descriptors = catalog.descriptors();
    for p in &catalog.packs {
        resolver::resolve(
            &descriptors,
            &[p.descriptor.id.reference()],
            &Default::default(),
        )
        .unwrap_or_else(|e| panic!("pack dependency validation: {}", e.message));
    }
    let released = fs::read_to_string(root.join("packs/RELEASED.yaml")).unwrap();
    let node = catalog::parse_one(&released).expect("release manifest YAML");
    let iac_syntax::Value::Sequence(entries) = &iac_model::field(&node, "packs")
        .expect("release manifest packs")
        .value
    else {
        panic!("release manifest list")
    };
    assert_eq!(
        entries.len(),
        catalog.packs.len(),
        "all and only released versions must be embedded"
    );
    let mut seen = std::collections::BTreeSet::new();
    for e in entries {
        let name = iac_model::scalar_text(iac_model::field(e, "name").unwrap()).unwrap();
        let version = iac_model::scalar_text(iac_model::field(e, "version").unwrap())
            .unwrap()
            .parse()
            .unwrap();
        assert!(seen.insert((name, version)), "duplicate released entry");
        let p = catalog
            .get(name, Some(version))
            .expect("released pack absent");
        assert_eq!(
            iac_model::scalar_text(iac_model::field(e, "contentSha256").unwrap()).unwrap(),
            p.descriptor.content_sha256,
            "released version mutated"
        );
    }
    let mut generated = String::from("pub(crate) static PACK_FILES: &[(&str, &[u8])] = &[\n");
    for (path, bytes) in files {
        generated.push_str(&format!("({path:?}, &{bytes:?}),\n"));
    }
    generated.push_str("];\n");
    // Distribution filters must not silently turn presets into Project-only stubs.
    for (preset, blueprint) in [
        ("starter", "assistant.yaml"),
        ("readonly", "explorer.yaml"),
        ("reviewer", "reviewer.yaml"),
        ("code-worker", "coder.yaml"),
        ("net-closed", "offline-worker.yaml"),
        ("shield-basic", "guarded.yaml"),
        ("multi-agent", "agents.yaml"),
        ("paper-writing", "lead.yaml"),
        ("market-research", "lead.yaml"),
        ("bug-fix", "lead.yaml"),
        ("data-analysis", "lead.yaml"),
        ("translation", "lead.yaml"),
        ("customer-support", "order-support.yaml"),
    ] {
        let project = root.join("presets").join(preset);
        assert!(
            project.join("plugness.yaml").is_file(),
            "missing preset Project: {preset}"
        );
        let asset = project.join(".plugness/blueprints").join(blueprint);
        assert!(
            fs::metadata(&asset).is_ok_and(|m| m.is_file() && m.len() > 0),
            "missing preset Blueprint asset: {}",
            asset.display()
        );
    }
    let mut presets = Vec::new();
    walk(
        &root.join("presets"),
        &root.join("presets"),
        &mut presets,
        false,
    );
    presets.sort_by(|a, b| a.0.cmp(&b.0));
    generated.push_str("pub(crate) static PRESET_FILES: &[(&str, &str)] = &[\n");
    for (path, bytes) in presets {
        let content = catalog::normalize(&bytes).unwrap();
        generated.push_str(&format!("({path:?}, {content:?}),\n"));
    }
    generated.push_str("];\n");
    fs::write(
        Path::new(&std::env::var("OUT_DIR").unwrap()).join("assets.rs"),
        generated,
    )
    .unwrap();
}
