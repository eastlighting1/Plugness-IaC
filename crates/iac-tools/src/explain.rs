//! Exact YAML-context explanation catalog from Annex D1 Table 8.5.
use serde_json::Value;
use std::sync::OnceLock;
pub fn catalog() -> &'static Vec<Value> {
    static CATALOG: OnceLock<Vec<Value>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("explain-catalog.json"))
            .expect("embedded explanation catalog")
    })
}
pub fn explain(code: &str) -> Option<Value> {
    catalog()
        .iter()
        .find(|entry| entry["code"] == code)
        .cloned()
}
#[cfg(test)]
mod tests {
    #[test]
    fn every_entry_has_actionable_fields_and_unknown_is_rejected() {
        let mut codes = std::collections::BTreeSet::new();
        for entry in super::catalog() {
            let code = entry["code"].as_str().unwrap();
            assert!(codes.insert(code));
            for key in ["cause", "resolution", "example"] {
                assert!(!entry[key].as_str().unwrap().is_empty());
            }
            assert_eq!(super::explain(code).as_ref(), Some(entry));
        }
        assert_eq!(codes.len(), 41);
        assert!(super::explain("PLG-9999").is_none());
    }
}
