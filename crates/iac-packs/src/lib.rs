//! Bundled packs: pure resolution, catalog, lock checks and returned file plans.
pub mod catalog;
pub mod lock;
pub mod resolver;
include!(concat!(env!("OUT_DIR"), "/assets.rs"));
use std::sync::OnceLock;
pub fn bundled() -> &'static catalog::Catalog {
    static CATALOG: OnceLock<catalog::Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        catalog::Catalog::from_files(
            &PACK_FILES
                .iter()
                .map(|(p, b)| (p.to_string(), b.to_vec()))
                .collect::<Vec<_>>(),
        )
        .expect("build validated bundled packs")
    })
}
pub mod prepare;
pub mod presentation;
