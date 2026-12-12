use iac_packs::catalog::{Catalog, File, content_hash, normalize};
use iac_packs::resolver::Scope;

const RESOURCE: &str =
    "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: pack-defaults}\nspec: {}\n";

fn raw_pack(name: &str, version: u64, resources: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    let files = resources
        .iter()
        .map(|(path, content)| File {
            path: (*path).into(),
            content: (*content).into(),
        })
        .collect::<Vec<_>>();
    let hash = content_hash(name, version, &Scope::Any, &[], &files).unwrap();
    let meta = format!(
        "apiVersion: plugness/v1alpha1\nkind: PackMeta\nname: {name}\nversion: {version}\ndescription: Test pack\nscope: any\nuses: []\ncontentSha256: {hash}\n"
    );
    std::iter::once((
        format!("{name}/{version}/pack.meta.yaml"),
        meta.into_bytes(),
    ))
    .chain(resources.iter().map(|(path, content)| {
        (
            format!("{name}/{version}/{path}"),
            content.as_bytes().to_vec(),
        )
    }))
    .collect()
}
fn mutate_meta(raw: &mut [(String, Vec<u8>)], from: &str, to: &str) {
    raw[0].1 = String::from_utf8(raw[0].1.clone())
        .unwrap()
        .replace(from, to)
        .into_bytes();
}

#[test]
fn yf_pck_04_independent_canonical_hash_and_dependency_order_vectors() {
    let unicode_files = ["\u{e000}.yaml", "\u{10000}.yaml"].map(|path| File {
        path: path.into(),
        content: "x".into(),
    });
    assert_eq!(
        content_hash("sample", 1, &Scope::Any, &[], &unicode_files).unwrap(),
        "fb6ab6352b71008c62bf2e823695f45d26e20352df32f7a7763f3964d39ab893"
    );
    // Independently computed using Node crypto over the literal JCS object:
    // {"files":[{"path":"a.yaml","sha256":"5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03"}],"name":"sample","scope":"any","uses":[],"version":1}
    let file = File {
        path: "a.yaml".into(),
        content: "hello\n".into(),
    };
    assert_eq!(
        content_hash("sample", 1, &Scope::Any, &[], std::slice::from_ref(&file)).unwrap(),
        "f8ec82f06b4377866e89179658b18741d9099d0eae8fdbb88eaa1a3634cdfc67"
    );
    for (uses, expected) in [
        (
            ["plugness:pack/a@1", "plugness:pack/b@1"],
            "f9d70d831194e5bc74898e10680de9d1b3c1b17fbeddf7dd710d588daeafc31e",
        ),
        (
            ["plugness:pack/b@1", "plugness:pack/a@1"],
            "b2677983a491ac7d6e8ae7bba716373445e42db6ab196aba309a77741635445f",
        ),
    ] {
        assert_eq!(
            content_hash(
                "sample",
                1,
                &Scope::Any,
                &uses.map(String::from),
                std::slice::from_ref(&file)
            )
            .unwrap(),
            expected
        );
    }
    let with_meta = [
        file.clone(),
        File {
            path: "pack.meta.yaml".into(),
            content: "arbitrary metadata never enters the hash".into(),
        },
    ];
    assert_eq!(
        content_hash("sample", 1, &Scope::Any, &[], &with_meta).unwrap(),
        content_hash("sample", 1, &Scope::Any, &[], &[file]).unwrap()
    );
}

#[test]
fn yf_pck_04_normalization_raw_bytes_and_description_exclusion() {
    assert_eq!(normalize(b"\xef\xbb\xbfhello\r\n").unwrap(), "hello\n");
    assert_eq!(normalize(b"hello\r").unwrap(), "hello\r");
    assert!(normalize(&[0xff]).is_err());
    let raw = raw_pack("sample", 1, &[("a.yaml", RESOURCE)]);
    let original = Catalog::from_files(&raw).unwrap();
    let mut equivalent = raw.clone();
    for (_, bytes) in &mut equivalent {
        *bytes = [
            vec![0xef, 0xbb, 0xbf],
            String::from_utf8(bytes.clone())
                .unwrap()
                .replace('\n', "\r\n")
                .into_bytes(),
        ]
        .concat();
    }
    let converted = Catalog::from_files(&equivalent).unwrap();
    assert_eq!(original.packs[0].files, converted.packs[0].files);
    let mut changed = raw.clone();
    mutate_meta(
        &mut changed,
        "description: Test pack",
        "description: Another description",
    );
    assert_eq!(
        Catalog::from_files(&changed).unwrap().packs[0]
            .descriptor
            .content_sha256,
        original.packs[0].descriptor.content_sha256
    );
    let mut lone_cr = raw;
    lone_cr[1].1.push(b'\r');
    assert_eq!(Catalog::from_files(&lone_cr).unwrap_err().code, "PLG-1201");
}

#[test]
fn yf_pck_01_02_metadata_identity_types_and_shape_rejections() {
    for (from, to, code) in [
        ("kind: PackMeta", "kind: Project", "PLG-3107"),
        ("name: sample", "name: other", "PLG-3107"),
        ("version: 1", "version: 2", "PLG-3107"),
        ("version: 1", "version: '1'", "PLG-3106"),
        ("description: Test pack\n", "", "PLG-3105"),
        ("description: Test pack", "description: ''", "PLG-3107"),
        ("scope: any", "scope: local", "PLG-3107"),
        ("uses: []", "uses: {}", "PLG-3106"),
        ("uses: []", "uses: [true]", "PLG-3106"),
        (
            "uses: []",
            "uses: [plugness:pack/a@1, plugness:pack/a@1]",
            "PLG-3107",
        ),
        ("uses: []", "uses: []\nextra: true", "PLG-3104"),
    ] {
        let mut raw = raw_pack("sample", 1, &[("a.yaml", RESOURCE)]);
        mutate_meta(&mut raw, from, to);
        assert_eq!(
            Catalog::from_files(&raw).unwrap_err().code,
            code,
            "{from} -> {to}"
        );
    }
    let mut raw = raw_pack("sample", 1, &[("a.yaml", RESOURCE)]);
    mutate_meta(
        &mut raw,
        "description: Test pack",
        &format!("description: {}", "x".repeat(257)),
    );
    assert_eq!(Catalog::from_files(&raw).unwrap_err().code, "PLG-3107");
    let mut raw = raw_pack("sample", 1, &[("a.yaml", RESOURCE)]);
    raw[0].0 = "sample/01/pack.meta.yaml".into();
    assert!(Catalog::from_files(&raw).is_err());
}

#[test]
fn yf_pck_03_rejects_unsupported_files_fragments_and_surface_keys() {
    for (path, content, code) in [
        ("a.txt", RESOURCE, "PLG-3107"),
        (
            "a.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Shield\nmetadata: {name: pack-defaults}\nspec: {}\n",
            "PLG-3108",
        ),
        (
            "a.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: ordinary}\nspec: {}\n",
            "PLG-3114",
        ),
        (
            "a.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: pack-defaults}\nspec: {use: [plugness:pack/a@1]}\n",
            "PLG-3107",
        ),
        (
            "a.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: pack-defaults}\nspec: {rules: []}\n",
            "PLG-3107",
        ),
        (
            "a.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: pack-defaults}\nspec: {include: []}\n",
            "PLG-3107",
        ),
        (
            "a.yaml",
            "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: pack-defaults}\nspec: {unknown: true}\n",
            "PLG-3104",
        ),
    ] {
        assert_eq!(
            Catalog::from_files(&raw_pack("sample", 1, &[(path, content)]))
                .unwrap_err()
                .code,
            code,
            "{path}: {content}"
        );
    }
    assert_eq!(
        Catalog::from_files(&raw_pack(
            "sample",
            1,
            &[("a.yaml", RESOURCE), ("b.yaml", RESOURCE)]
        ))
        .unwrap_err()
        .code,
        "PLG-3109"
    );
    assert_eq!(
        Catalog::from_files(&raw_pack("sample", 1, &[]))
            .unwrap_err()
            .code,
        "PLG-3105"
    );
    let alias = "apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: &meta {name: pack-defaults}\nspec: *meta\n";
    assert!(Catalog::from_files(&raw_pack("sample", 1, &[("a.yaml", alias)])).is_err());
}

#[test]
fn yf_pck_03_resource_metadata_description_uses_envelope_contract() {
    let valid = RESOURCE.replace(
        "metadata: {name: pack-defaults}",
        &format!(
            "metadata: {{name: pack-defaults, description: {}}}",
            "가".repeat(512)
        ),
    );
    assert!(Catalog::from_files(&raw_pack("sample", 1, &[("a.yaml", &valid)])).is_ok());
    for description in ["true".to_owned(), "''".to_owned(), "x".repeat(513)] {
        let resource = RESOURCE.replace(
            "metadata: {name: pack-defaults}",
            &format!("metadata: {{name: pack-defaults, description: {description}}}"),
        );
        assert!(
            Catalog::from_files(&raw_pack("sample", 1, &[("a.yaml", &resource)])).is_err(),
            "description {description}"
        );
    }
}

#[test]
fn yf_pck_05_06_17_retains_old_versions_and_rejects_tampering() {
    let mut raw = raw_pack("sample", 1, &[("a.yaml", RESOURCE)]);
    let old = raw.clone();
    raw.extend(raw_pack("sample", 2, &[("a.yaml", RESOURCE)]));
    let catalog = Catalog::from_files(&raw).unwrap();
    assert_eq!(
        catalog.get("sample", None).unwrap().descriptor.id.version,
        2
    );
    assert_eq!(
        catalog.get("sample", Some(1)).unwrap().files,
        Catalog::from_files(&old).unwrap().packs[0].files
    );
    assert_eq!(
        catalog.get("sample", Some(3)).unwrap_err().code,
        "unknown_pack"
    );
    raw[1].1.extend_from_slice(b"# changed\n");
    assert_eq!(Catalog::from_files(&raw).unwrap_err().code, "PLG-1201");
}
