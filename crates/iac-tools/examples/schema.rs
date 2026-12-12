fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/yaml");
    let check = args.iter().any(|s| s == "--check");
    if !check {
        std::fs::create_dir_all(&root).unwrap();
    }
    for entry in iac_tools::schema::bundle()["schemas"].as_array().unwrap() {
        let path = root.join(entry["file"].as_str().unwrap());
        let bytes = iac_tools::schema::bytes(&entry["schema"]);
        if check {
            assert_eq!(
                std::fs::read(&path).unwrap(),
                bytes,
                "schema drift: {}",
                path.display()
            );
        } else {
            std::fs::write(path, bytes).unwrap();
        }
    }
}
