//! One embedded release schema set shared by surface conversion and metadata.
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::OnceLock};
pub const IR_VERSION: &str = "plugness.dev/ir/v1alpha1";
pub const SCHEMA_VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn schema(kind: &str) -> Option<&'static Value> {
    static SCHEMAS: OnceLock<BTreeMap<&'static str, Value>> = OnceLock::new();
    SCHEMAS
        .get_or_init(|| {
            macro_rules! item {
                ($name:literal) => {
                    (
                        $name,
                        include_str!(concat!(
                            "../../../.sdk/spec/ir/",
                            $name,
                            ".schema.json"
                        )),
                    )
                };
            }
            [
                item!("Project"),
                item!("Blueprint"),
                item!("Policy"),
                item!("Shield"),
                item!("Brief"),
                item!("Check"),
                item!("Connector"),
                item!("Egress"),
                item!("Routes"),
                item!("Budget"),
                item!("Operations"),
                item!("Knowledge"),
                item!("Cache"),
                item!("Watch"),
                item!("Extension"),
            ]
            .into_iter()
            .map(|(k, v)| (k, serde_json::from_str(v).expect("trusted embedded schema")))
            .collect()
        })
        .get(kind)
}
pub fn build_metadata() -> Value {
    json!({"version":format!("{}+core-schema.{SCHEMA_VERSION}",env!("CARGO_PKG_VERSION")),"irVersion":IR_VERSION,"schemaAsset":format!("plugness-ir-schema-{SCHEMA_VERSION}")})
}
pub fn explain() -> String {
    format!("embedded plugness-ir-schema-{SCHEMA_VERSION}; irVersion {IR_VERSION}")
}
pub fn verify_handshake_ir_version(version: &str) -> bool {
    version == IR_VERSION
}
