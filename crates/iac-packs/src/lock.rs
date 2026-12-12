//! Pure packs.lock validation and advisory comparison. Never writes lock text.
use iac_syntax::{Node, Position, ScalarKind, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockEntry {
    pub name: String,
    pub version: u64,
    pub content_sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub entries: Vec<LockEntry>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockError {
    pub code: &'static str,
    pub key_path: String,
    pub message: String,
    pub position: Position,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockWarning {
    pub code: &'static str,
    pub name: String,
    pub version: u64,
    pub message: String,
    pub hint: String,
}

fn error(errors: &mut Vec<LockError>, node: &Node, code: &'static str, path: &str, detail: &str) {
    errors.push(LockError {
        code,
        key_path: path.into(),
        message: format!("{path}: {detail}"),
        position: node.position,
    });
}
fn text(node: &Node) -> Option<&str> {
    match &node.value {
        Value::Scalar(s) if s.kind == ScalarKind::String => Some(&s.text),
        _ => None,
    }
}
fn mapping<'a>(
    node: &'a Node,
    path: &str,
    keys: &[&str],
    errors: &mut Vec<LockError>,
) -> Option<BTreeMap<&'a str, &'a Node>> {
    let Value::Mapping(entries) = &node.value else {
        error(errors, node, "PLG-3106", path, "expected mapping");
        return None;
    };
    let mut result = BTreeMap::new();
    for (key, value) in entries {
        let name = text(key).expect("parser mapping keys are strings");
        if !keys.contains(&name) {
            error(errors, key, "PLG-3104", &join(path, name), "unknown key");
        }
        result.insert(name, value);
    }
    for key in keys {
        if !result.contains_key(key) {
            error(
                errors,
                node,
                "PLG-3105",
                &join(path, key),
                "required key is missing",
            );
        }
    }
    Some(result)
}
fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.into()
    } else {
        format!("{path}.{key}")
    }
}
fn integer(node: &Node, path: &str, errors: &mut Vec<LockError>) -> Option<u64> {
    match &node.value {
        Value::Scalar(s) => match s.kind {
            ScalarKind::Integer(n) if n > 0 => Some(n as u64),
            ScalarKind::Integer(_) => {
                error(errors, node, "PLG-3107", path, "expected positive integer");
                None
            }
            _ => {
                error(errors, node, "PLG-3106", path, "expected integer");
                None
            }
        },
        _ => {
            error(errors, node, "PLG-3106", path, "expected integer");
            None
        }
    }
}
fn string<'a>(node: &'a Node, path: &str, errors: &mut Vec<LockError>) -> Option<&'a str> {
    let value = text(node);
    if value.is_none() {
        error(errors, node, "PLG-3106", path, "expected string");
    }
    value
}

/// Parse one closed lock document. Syntax diagnostics retain their original positions.
pub fn parse(bytes: &[u8]) -> Result<Lock, Vec<LockError>> {
    let parsed = iac_syntax::parse(bytes);
    if !parsed.diagnostics.is_empty() {
        return Err(parsed
            .diagnostics
            .into_iter()
            .map(|d| LockError {
                code: d.code,
                key_path: String::new(),
                message: d.message,
                position: d.position,
            })
            .collect());
    }
    if parsed.documents.len() != 1 {
        return Err(vec![LockError {
            code: "PLG-3106",
            key_path: String::new(),
            message: "packs.lock must contain exactly one mapping document".into(),
            position: parsed.documents.get(1).or(parsed.documents.first()).map_or(
                Position {
                    line: 1,
                    column: 1,
                    offset: 0,
                },
                |n| n.position,
            ),
        }]);
    }
    let mut errors = Vec::new();
    let mut entries = Vec::new();
    let root = &parsed.documents[0];
    if let Some(fields) = mapping(root, "", &["lockVersion", "packs"], &mut errors) {
        if let Some(node) = fields.get("lockVersion") {
            if let Some(version) = integer(node, "lockVersion", &mut errors) {
                if version != 1 {
                    error(
                        &mut errors,
                        node,
                        "PLG-3107",
                        "lockVersion",
                        "unsupported lock version; expected 1",
                    );
                }
            }
        }
        if let Some(node) = fields.get("packs") {
            if let Value::Sequence(items) = &node.value {
                let mut seen = BTreeSet::new();
                for (index, item) in items.iter().enumerate() {
                    let path = format!("packs[{index}]");
                    let Some(fields) = mapping(
                        item,
                        &path,
                        &["name", "version", "contentSha256"],
                        &mut errors,
                    ) else {
                        continue;
                    };
                    let before = errors.len();
                    let name = fields
                        .get("name")
                        .and_then(|n| string(n, &join(&path, "name"), &mut errors));
                    if let Some(name) = name {
                        let valid = (1..=64).contains(&name.len())
                            && name
                                .bytes()
                                .next()
                                .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                            && name
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
                        if !valid {
                            error(
                                &mut errors,
                                fields["name"],
                                "PLG-3107",
                                &join(&path, "name"),
                                "invalid pack name",
                            );
                        }
                    }
                    let version = fields
                        .get("version")
                        .and_then(|n| integer(n, &join(&path, "version"), &mut errors));
                    let hash = fields
                        .get("contentSha256")
                        .and_then(|n| string(n, &join(&path, "contentSha256"), &mut errors));
                    if let Some(hash) = hash {
                        if hash.len() != 64
                            || !hash
                                .bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                        {
                            error(
                                &mut errors,
                                fields["contentSha256"],
                                "PLG-3107",
                                &join(&path, "contentSha256"),
                                "expected 64 lowercase hexadecimal characters",
                            );
                        }
                    }
                    if let (Some(name), Some(version), Some(hash)) = (name, version, hash) {
                        if !seen.insert((name.to_owned(), version)) {
                            error(&mut errors, item, "PLG-3107", &path, "duplicate pack entry");
                        }
                        if errors.len() == before {
                            entries.push(LockEntry {
                                name: name.into(),
                                version,
                                content_sha256: hash.into(),
                            });
                        }
                    }
                }
            } else {
                error(&mut errors, node, "PLG-3106", "packs", "expected list");
            }
        }
    }
    if errors.is_empty() {
        Ok(Lock { entries })
    } else {
        Err(errors)
    }
}

/// Warnings never turn an otherwise valid compile into a failure. Unused lock
/// entries are ignored; the core owns refreshing and writing the lock.
pub fn compare(effective: &[LockEntry], lock: Option<&Lock>) -> Vec<LockWarning> {
    let recorded: BTreeMap<_, _> = lock
        .into_iter()
        .flat_map(|l| &l.entries)
        .map(|e| ((e.name.as_str(), e.version), e.content_sha256.as_str()))
        .collect();
    let sorted: BTreeMap<_, _> = effective
        .iter()
        .map(|e| ((e.name.as_str(), e.version), e))
        .collect();
    sorted
        .into_iter()
        .filter_map(|((name, version), entry)| {
            let (message, hint) = match recorded.get(&(name, version)) {
                Some(hash) if *hash == entry.content_sha256 => return None,
                Some(_) => (
                    format!("content of pack {name}@{version} differs from packs.lock"),
                    "review the pack change, then run plugness pack lock",
                ),
                None => (
                    format!("pack {name}@{version} is not recorded in packs.lock"),
                    "run plugness pack lock",
                ),
            };
            Some(LockWarning {
                code: "PLG-1201",
                name: name.into(),
                version,
                message,
                hint: hint.into(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(name: &str, version: u64, hash: char) -> LockEntry {
        LockEntry {
            name: name.into(),
            version,
            content_sha256: hash.to_string().repeat(64),
        }
    }
    fn yaml(name: &str, version: &str, hash: &str) -> String {
        format!(
            "# generated by core\nlockVersion: 1\npacks:\n  - name: {name}\n    version: {version}\n    contentSha256: '{hash}'\n"
        )
    }
    #[test]
    fn yf_pck_13_lock_closed_positioned_schema() {
        let source = yaml("readonly", "1", &"a".repeat(64));
        assert_eq!(
            parse(source.as_bytes()).unwrap().entries,
            vec![entry("readonly", 1, 'a')]
        );
        let errors = parse(
            source
                .replace("    version: 1", "    version: '1'\n    extra: true")
                .as_bytes(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "PLG-3104" && e.position.line == 6 && e.position.column == 5)
        );
        assert!(errors.iter().any(|e| e.code == "PLG-3106"
            && e.key_path == "packs[0].version"
            && e.position.line == 5));
        assert_eq!(parse(b"lockVersion: 1\n").unwrap_err()[0].code, "PLG-3105");
        assert!(
            parse(b"lockVersion: 1\npacks: []\n")
                .unwrap()
                .entries
                .is_empty()
        );
    }
    #[test]
    fn yf_pck_13_lock_rejects_bad_values_and_duplicate_entries() {
        for (name, version, hash) in [
            ("Bad", "1", "a".repeat(64)),
            ("ok", "0", "a".repeat(64)),
            ("ok", "1", "A".repeat(64)),
            ("ok", "1", "a".repeat(63)),
        ] {
            assert!(
                parse(yaml(name, version, &hash).as_bytes())
                    .unwrap_err()
                    .iter()
                    .any(|e| e.code == "PLG-3107")
            );
        }
        let source = yaml("ok", "1", &"a".repeat(64));
        let duplicate = format!("{source}{}", source.split_once("packs:\n").unwrap().1);
        assert!(
            parse(duplicate.as_bytes())
                .unwrap_err()
                .iter()
                .any(|e| e.message.contains("duplicate pack"))
        );
        assert!(parse(b"lockVersion: 2\npacks: []").is_err());
        assert!(parse(b"lockVersion: 1\npacks: []\n---\n{}").is_err());
        assert!(
            parse(b"lockVersion: 1\nlockVersion: 1\npacks: []")
                .unwrap_err()
                .iter()
                .any(|e| e.code == "PLG-2001")
        );
    }
    #[test]
    fn yf_pck_14_missing_changed_matching_and_stale_lock_entries() {
        let effective = vec![entry("reviewer", 1, 'a'), entry("readonly", 1, 'b')];
        let missing = compare(&effective, None);
        assert_eq!(missing.len(), 2);
        assert_eq!(missing[0].name, "readonly");
        assert_eq!(
            missing[0].message,
            "pack readonly@1 is not recorded in packs.lock"
        );
        assert_eq!(missing[0].hint, "run plugness pack lock");
        let lock = Lock {
            entries: vec![
                entry("reviewer", 1, 'a'),
                entry("readonly", 1, 'c'),
                entry("starter", 1, 'd'),
            ],
        };
        let changed = compare(&effective, Some(&lock));
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].code, "PLG-1201");
        assert_eq!(
            changed[0].message,
            "content of pack readonly@1 differs from packs.lock"
        );
        assert_eq!(
            changed[0].hint,
            "review the pack change, then run plugness pack lock"
        );
        assert!(compare(&[], Some(&lock)).is_empty());
    }
}
