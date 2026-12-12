//! Validate captured real frontend corpus results through the production core boundary.
use serde_json::{Value, json};

fn main() {
    let path = std::env::args_os()
        .nth(1)
        .expect("usage: m1_wire_validate REPORT.json");
    let report: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(
        report["failures"].as_array().unwrap().is_empty(),
        "wire tuple corpus failed"
    );
    let cases = report["wire_results"]
        .as_array()
        .expect("report must retain wire_results");
    assert_eq!(cases.len() as u64, report["cases"].as_u64().unwrap());
    assert!(cases.len() >= 61, "full invalid corpus required");
    // The verified executable identity is supplied by the core, never trusted
    // from the producer. A fixed valid digest is sufficient for this boundary.
    let hash = "0".repeat(64).parse::<plugness_types::Sha256>().unwrap();
    let mut errors = 0;
    let mut warnings = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let result = plugness_core::frontend_result::compile(
            &case["result"],
            "yaml",
            iac_protocol::VERSION,
            &hash,
        )
        .unwrap_or_else(|reason| panic!("{name}: ResultProtocol: {reason}"));
        assert!(
            result.schema_errors.is_empty(),
            "{name}: {:?}",
            result.schema_errors
        );
        assert!(result.rejected_document.is_none(), "{name}: rejected IR");
        if case["result"]["ir"].is_null() {
            assert!(result.ir.is_none());
            errors += 1;
        } else {
            assert!(result.ir.is_some(), "{name}: warning lost IR");
            warnings += 1;
        }
    }
    println!(
        "{}",
        json!({"cases":cases.len(),"error_results":errors,"successful_results":warnings,"core_wire_valid":true,"schema_errors":0})
    );
}
