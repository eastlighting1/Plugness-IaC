//! Explicit local golden-candidate generator; review snapshots before replacing checked-in oracles.
use serde_json::json;
fn main() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/yaml/scenarios");
    let mut all = serde_json::Map::new();
    for name in ["minimal-project", "code-worker-basic", "readonly-reviewer"] {
        let loaded = iac_loader::load(&base.join(name)).unwrap();
        let prepared = iac_packs::prepare::prepare(iac_packs::bundled(), &loaded).unwrap();
        let out = iac_merge::resolve(
            &prepared,
            iac_packs::bundled(),
            None,
            &[],
            Some(&iac_rules::Compiler),
        )
        .unwrap();
        let resources: Vec<_> = out
            .resources
            .iter()
            .map(|r| json!({"kind":r.kind,"name":r.name,"spec":r.spec}))
            .collect();
        all.insert(name.into(), json!(resources));
    }
    println!("{}", serde_json::to_string_pretty(&all).unwrap());
}
