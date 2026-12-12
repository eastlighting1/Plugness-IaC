use iac_tools::brief::render;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn yf_brf_04_05_12_shared_render_vectors() {
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/core/brief/render");
    let manifest: Value =
        serde_json::from_slice(&fs::read(directory.join("manifest.json")).unwrap()).unwrap();
    let vectors = manifest["vectors"].as_array().unwrap();
    assert!(vectors.len() >= 40);
    let mut names = BTreeSet::new();
    for vector in vectors {
        let name = vector["name"].as_str().unwrap();
        assert!(names.insert(name));
        let source = fs::read_to_string(directory.join(format!("{name}.template.txt"))).unwrap();
        let values: Value = serde_json::from_slice(
            &fs::read(directory.join(format!("{name}.values.json"))).unwrap(),
        )
        .unwrap();
        let required: Vec<_> = vector["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let optional: Vec<_> = vector["optional"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let actual = render(&source, &required, &optional, values.as_object().unwrap());
        assert_eq!(
            actual,
            render(&source, &required, &optional, values.as_object().unwrap()),
            "determinism: {name}"
        );
        let expected_error = directory.join(format!("{name}.expected.error"));
        let expected_text = directory.join(format!("{name}.expected.txt"));
        assert_ne!(
            expected_error.exists(),
            expected_text.exists(),
            "exactly one oracle: {name}"
        );
        if expected_error.exists() {
            let expected: Value =
                serde_json::from_slice(&fs::read(expected_error).unwrap()).unwrap();
            let actual = actual.unwrap_err();
            assert_eq!(actual.code, expected["code"].as_str().unwrap(), "{name}");
            assert_eq!(
                actual.key_path,
                expected["key_path"].as_str().unwrap(),
                "{name}"
            );
        } else {
            assert_eq!(
                actual.unwrap().as_bytes(),
                fs::read(expected_text).unwrap(),
                "{name}"
            );
        }
    }
    let discovered = fs::read_dir(directory)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".template.txt"))
        .count();
    assert_eq!(discovered, vectors.len(), "unlisted vector");
}

#[test]
fn yf_brf_04_reference_work_and_canonical_byte_bounds() {
    let values = json!({"xs": ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]});
    let template = format!("{}{}", "{{#each xs}}".repeat(8), "{{/each}}".repeat(8));
    assert_eq!(
        render(&template, &[], &[], values.as_object().unwrap())
            .unwrap_err()
            .code,
        "PLG-8407"
    );
    let values = json!({"x": format!("{}{}", "a".repeat(8191), "\n".repeat(10000))});
    assert_eq!(
        render("{{x}}", &[], &[], values.as_object().unwrap())
            .unwrap()
            .len(),
        8192
    );
    let values = json!({"a": "x\r", "b": "\ny"});
    assert_eq!(
        render("{{a}}{{b}}", &[], &[], values.as_object().unwrap()).unwrap(),
        "x\ny\n"
    );
}
