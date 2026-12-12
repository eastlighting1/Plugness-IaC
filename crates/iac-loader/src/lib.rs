//! Deterministic, root-contained YAML project loading.
use iac_syntax::{Node, Position, ScalarKind, Style, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
};
use unicode_casefold::UnicodeCaseFold;
use unicode_normalization::UnicodeNormalization;
pub mod references;
pub mod secure;

pub const MAX_FILE_BYTES: usize = 1_048_576;
pub const MAX_PROJECT_BYTES: usize = 16_777_216;
pub const MAX_FILES: usize = 1024;
pub const MAX_INCLUDE_ENTRIES: usize = 1024;
const KIND_FOLDERS: &[&str] = &[
    "blueprints",
    "policies",
    "shields",
    "briefs",
    "checks",
    "connectors",
    "egress",
    "routes",
    "budgets",
    "operations",
    "knowledge",
    "caches",
    "watch",
];

#[derive(Clone, Debug)]
pub struct LoadError {
    pub code: &'static str,
    pub path: String,
    pub message: String,
    pub hint: Option<String>,
    pub position: Option<Box<Position>>,
    /// Further diagnostics in file/group order; the primary diagnostic is self.
    pub related: Vec<LoadError>,
}
impl LoadError {
    pub fn new(code: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            path: path.into(),
            message: message.into(),
            hint: None,
            position: None,
            related: Vec::new(),
        }
    }
}
impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}: {}", self.code, self.path, self.message)
    }
}
impl std::error::Error for LoadError {}
type Result<T> = std::result::Result<T, LoadError>;

#[derive(Clone, Debug)]
pub struct Input {
    pub path: String,
    pub sha256: String,
}
#[derive(Clone, Debug)]
pub struct LoadedDocument {
    pub path: String,
    pub document_index: usize,
    pub node: Node,
}
#[derive(Debug)]
pub struct LoadedProject {
    pub documents: Vec<LoadedDocument>,
    /// Raw optional pack lock, read through the same bounded, handle-verified cache.
    pub packs_lock: Option<Vec<u8>>,
    pub inputs: Vec<Input>,
    pub read_order: Vec<String>,
}

/// A read cache shared by discovery and field references. Raw bytes are hashed
/// before decoding; repeated paths neither consume the count again nor reopen.
pub struct Context {
    pub source: String,
    secure: secure::SecureRoot,
    cache: BTreeMap<String, Vec<u8>>,
    names: BTreeMap<String, String>,
    inputs: Vec<Input>,
    read_order: Vec<String>,
    total: usize,
}
impl Context {
    pub fn new(root: &Path) -> Result<Self> {
        Ok(Self {
            source: String::new(),
            secure: secure::SecureRoot::new(root)?,
            cache: BTreeMap::new(),
            names: BTreeMap::new(),
            inputs: Vec::new(),
            read_order: Vec::new(),
            total: 0,
        })
    }
    fn register(&mut self, path: &str) -> Result<String> {
        let path = secure::validate_path(path)?;
        let mut prefix = String::new();
        for segment in path.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(segment);
            let key: String = prefix.nfc().case_fold().nfc().collect();
            if let Some(other) = self.names.get(&key) {
                if other != &prefix {
                    return Err(LoadError::new(
                        "PLG-1007",
                        &path,
                        format!("case-insensitive collision with {other}"),
                    ));
                }
            } else {
                self.names.insert(key, prefix.clone());
            }
        }
        Ok(path)
    }
    pub fn read(&mut self, path: &str, limit: usize) -> Result<Vec<u8>> {
        let path = self.register(path)?;
        let limit = limit.min(MAX_FILE_BYTES);
        if let Some(bytes) = self.cache.get(&path) {
            if bytes.len() > limit {
                return Err(size_error(&path, bytes.len(), limit));
            }
            return Ok(bytes.clone());
        }
        if self.cache.len() >= MAX_FILES {
            return Err(size_error("<project>", self.cache.len() + 1, MAX_FILES));
        }
        let file = self.secure.open(&path)?;
        let metadata = file.metadata().map_err(|e| io_error(&path, e))?;
        if metadata.len() > limit as u64 {
            return Err(size_error(
                &path,
                metadata.len().min(usize::MAX as u64) as usize,
                limit,
            ));
        }
        if metadata.len() > (MAX_PROJECT_BYTES - self.total) as u64 {
            return Err(size_error(
                "<project>",
                self.total + metadata.len() as usize,
                MAX_PROJECT_BYTES,
            ));
        }
        let mut bytes = Vec::new();
        file.take((limit + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| io_error(&path, e))?;
        if bytes.len() > limit {
            return Err(size_error(&path, bytes.len(), limit));
        }
        if self.total + bytes.len() > MAX_PROJECT_BYTES {
            return Err(size_error(
                "<project>",
                self.total + bytes.len(),
                MAX_PROJECT_BYTES,
            ));
        }
        self.total += bytes.len();
        self.inputs.push(Input {
            path: path.clone(),
            sha256: format!("{:x}", Sha256::digest(&bytes)),
        });
        self.read_order.push(path.clone());
        self.cache.insert(path, bytes.clone());
        Ok(bytes)
    }
    pub fn check_readable(&mut self, path: &str) -> Result<()> {
        let path = self.register(path)?;
        self.secure.open(&path)?;
        Ok(())
    }
}
fn io_error(path: &str, error: std::io::Error) -> LoadError {
    LoadError::new("PLG-1004", path, format!("cannot read \"{path}\": {error}"))
}
fn size_error(path: &str, size: usize, limit: usize) -> LoadError {
    LoadError::new(
        "PLG-1005",
        path,
        format!("file \"{path}\" is {size} bytes; the limit is {limit}"),
    )
}
pub fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
fn sort_paths(paths: &mut [String]) {
    paths.sort_by(|a, b| utf16_cmp(a, b));
}

/// Stand-alone entry discovery, without reading/parsing entry contents.
pub fn locate(start: &Path) -> Result<PathBuf> {
    let mut directory =
        std::path::absolute(start).map_err(|e| io_error(&start.display().to_string(), e))?;
    loop {
        if directory.join("plugness.yaml").is_file() {
            return Ok(directory);
        }
        if !directory.pop() {
            break;
        }
    }
    Err(LoadError::new(
        "PLG-1001",
        start.display().to_string(),
        format!("no entry file found from {} upward", start.display()),
    ))
}
/// Cheap root-only detection. Symlink escapes and unreadable roots yield None.
pub fn detect(root: &Path) -> Option<&'static str> {
    let secure = secure::SecureRoot::new(root).ok()?;
    // Verify the opened entry handle as well; never parse or read its content.
    secure.open("plugness.yaml").ok()?;
    Some("plugness.yaml")
}
pub(crate) fn field<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    let Value::Mapping(items) = &node.value else {
        return None;
    };
    items.iter().find_map(|(k, v)| match &k.value {
        Value::Scalar(s) if s.text == key => Some(v),
        _ => None,
    })
}
pub(crate) fn text(node: &Node) -> Option<&str> {
    if let Value::Scalar(s) = &node.value {
        Some(&s.text)
    } else {
        None
    }
}
#[derive(Clone)]
struct Include {
    path: String,
    file: String,
    position: Position,
}
fn includes(entry: &[LoadedDocument], errors: &mut Option<LoadError>) -> Vec<Include> {
    let mut paths = Vec::new();
    let mut count = 0;
    for document in entry {
        if field(&document.node, "kind").and_then(text) != Some("Project") {
            continue;
        }
        let Some(include) = field(&document.node, "spec").and_then(|s| field(s, "include")) else {
            continue;
        };
        let Value::Sequence(items) = &include.value else {
            let mut e = LoadError::new("PLG-3106", &document.path, "spec.include must be an array");
            e.position = Some(Box::new(include.position));
            append_error(errors, e);
            continue;
        };
        for item in items {
            count += 1;
            let result = (|| -> Result<String> {
                if count > MAX_INCLUDE_ENTRIES {
                    return Err(LoadError::new(
                        "PLG-2006",
                        &document.path,
                        "include_entries 1025 exceeds the limit 1024",
                    ));
                }
                let Value::Scalar(s) = &item.value else {
                    return Err(LoadError::new(
                        "PLG-3106",
                        &document.path,
                        "spec.include must contain strings",
                    ));
                };
                if s.kind != ScalarKind::String {
                    return Err(LoadError::new(
                        "PLG-3106",
                        &document.path,
                        "spec.include must contain strings",
                    ));
                }
                references::validate_pattern_value("ProjectPath", &s.text, "spec.include")?;
                secure::validate_path(&s.text)
            })();
            match result {
                Ok(path) => paths.push(Include {
                    path,
                    file: document.path.clone(),
                    position: item.position,
                }),
                Err(mut e) => {
                    e.path = document.path.clone();
                    e.position = Some(Box::new(item.position));
                    append_error(errors, e);
                }
            }
            if count > MAX_INCLUDE_ENTRIES {
                return paths;
            }
        }
    }
    paths.sort_by(|a, b| utf16_cmp(&a.path, &b.path));
    paths.dedup_by(|a, b| a.path == b.path);
    paths
}
fn parse_file(context: &mut Context, path: &str) -> Result<Vec<LoadedDocument>> {
    let bytes = context.read(path, MAX_FILE_BYTES)?;
    let parsed = iac_syntax::parse(&bytes);
    if let Some(error) = parsed.diagnostics.first() {
        let mut result = LoadError::new(error.code, path, error.message.clone());
        result.position = Some(Box::new(error.position));
        result.related = parsed
            .diagnostics
            .iter()
            .skip(1)
            .map(|d| {
                let mut e = LoadError::new(d.code, path, d.message.clone());
                e.position = Some(Box::new(d.position));
                e
            })
            .collect();
        return Err(result);
    }
    context.source = parsed.source;
    let mut documents = Vec::new();
    let mut errors = None;
    for (index, node) in parsed.documents.into_iter().enumerate() {
        if matches!(&node.value,Value::Scalar(s) if s.kind==ScalarKind::Null && s.text.is_empty())
            && node.style == Style::Plain
        {
            continue;
        }
        if !matches!(node.value, Value::Mapping(_)) {
            let mut error = LoadError::new(
                "PLG-2008",
                path,
                format!("document {} of \"{path}\" is not a mapping", index + 1),
            );
            error.position = Some(Box::new(node.position));
            append_error(&mut errors, error);
            continue;
        }
        documents.push(LoadedDocument {
            path: path.into(),
            document_index: index + 1,
            node,
        });
    }
    if let Some(error) = errors {
        return Err(error);
    }
    Ok(documents)
}
fn directory_files(context: &mut Context, path: &str, strict: bool) -> Result<Vec<String>> {
    let mut files = Vec::new();
    context.secure.clone().visit(path, |child| {
        // Metadata classification must not open ignored non-YAML files.
        if context.secure.resolve(&child)?.is_dir() {
            if strict {
                return Err(LoadError::new(
                    "PLG-1007",
                    child,
                    "subdirectory; list its files in spec.include",
                ));
            }
        } else if child.ends_with(".yaml") {
            files.push(child);
            if files.len() > MAX_FILES {
                return Err(size_error("<project>", files.len(), MAX_FILES));
            }
        } else if strict {
            return Err(LoadError::new(
                "PLG-1007",
                child,
                "only .yaml files are read",
            ));
        }
        Ok(())
    })?;
    sort_paths(&mut files);
    Ok(files)
}
fn exists(context: &Context, path: &str) -> Result<bool> {
    match context.secure.resolve(path) {
        Ok(p) => Ok(p.exists()),
        Err(error) => {
            if error.code == "PLG-1004"
                && context
                    .secure
                    .root()
                    .join(path)
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                Ok(false)
            } else {
                Err(error)
            }
        }
    }
}
fn append_error(errors: &mut Option<LoadError>, mut error: LoadError) {
    if let Some(first) = errors {
        let related = std::mem::take(&mut error.related);
        first.related.push(error);
        first.related.extend(related);
    } else {
        *errors = Some(error);
    }
}
fn merge_candidates(
    group: &mut Vec<String>,
    found: Vec<String>,
    loaded: &std::collections::BTreeSet<String>,
) -> Result<()> {
    let mut unique: std::collections::BTreeSet<_> = group.iter().cloned().collect();
    for path in found {
        if !loaded.contains(&path) && unique.insert(path.clone()) {
            group.push(path);
            if unique.len() + loaded.len() > MAX_FILES {
                return Err(size_error(
                    "<project>",
                    unique.len() + loaded.len(),
                    MAX_FILES,
                ));
            }
        }
    }
    Ok(())
}
fn parse_group(
    context: &mut Context,
    mut paths: Vec<String>,
    loaded: &mut std::collections::BTreeSet<String>,
    documents: &mut Vec<LoadedDocument>,
    errors: &mut Option<LoadError>,
) -> Result<()> {
    sort_paths(&mut paths);
    for path in paths {
        if loaded.insert(path.clone()) {
            match parse_file(context, &path) {
                Ok(found) => documents.extend(found),
                Err(error) => append_error(errors, error),
            }
        }
    }
    Ok(())
}
/// Keep only diagnostics from the earliest failing compilation phase.
fn earliest(error: LoadError) -> LoadError {
    let mut pending = vec![error];
    let mut all = Vec::new();
    while let Some(mut e) = pending.pop() {
        let related = std::mem::take(&mut e.related);
        all.push(e);
        pending.extend(related.into_iter().rev());
    }
    let phase = |e: &LoadError| {
        if e.code.starts_with("PLG-1") {
            0
        } else if e.code.starts_with("PLG-2") {
            1
        } else {
            2
        }
    };
    let first = all.iter().map(phase).min().unwrap_or(0);
    let mut kept = all.into_iter().filter(|e| phase(e) == first);
    let mut result = kept.next().expect("at least one error");
    result.related = kept.collect();
    result
}
pub fn load(root: &Path) -> Result<LoadedProject> {
    let (loaded, error) = load_internal(root, true)?;
    match error {
        Some(e) => Err(e),
        None => Ok(loaded),
    }
}
/// Source discovery for editor tools. It retains unreadable/invalid source
/// diagnostics without resolving field references or opening pack locks.
pub fn source_files(root: &Path) -> Result<(Vec<String>, Option<LoadError>)> {
    let (loaded, error) = load_internal(root, false)?;
    Ok((loaded.read_order, error))
}
fn load_internal(root: &Path, resolve: bool) -> Result<(LoadedProject, Option<LoadError>)> {
    let mut context = Context::new(root)?;
    let mut documents = Vec::new();
    let mut errors = None;
    let mut loaded = std::collections::BTreeSet::new();
    parse_group(
        &mut context,
        vec!["plugness.yaml".into()],
        &mut loaded,
        &mut documents,
        &mut errors,
    )?;
    let include = includes(&documents, &mut errors);
    let mut group = Vec::new();
    for folder in KIND_FOLDERS {
        let folder = format!(".plugness/{folder}");
        let result = (|| -> Result<()> {
            if exists(&context, &folder)? {
                let files = directory_files(&mut context, &folder, true)?;
                merge_candidates(&mut group, files, &loaded)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            append_error(&mut errors, e);
        }
    }
    parse_group(
        &mut context,
        group,
        &mut loaded,
        &mut documents,
        &mut errors,
    )?;
    let mut group = Vec::new();
    for include in include {
        let path = &include.path;
        let result = (|| -> Result<()> {
            if !exists(&context, path)? {
                return Err(LoadError::new(
                    "PLG-1301",
                    path,
                    format!("include path \"{path}\" matches no file"),
                ));
            }
            if context.secure.resolve(path)?.is_dir() {
                let found = directory_files(&mut context, path, false)?;
                if found.is_empty() {
                    return Err(LoadError::new(
                        "PLG-1301",
                        path,
                        format!("include path \"{path}\" matches no file"),
                    ));
                }
                merge_candidates(&mut group, found, &loaded)?;
            } else if !path.ends_with(".yaml") {
                return Err(LoadError::new(
                    "PLG-1007",
                    path,
                    "only .yaml files are read",
                ));
            } else {
                merge_candidates(&mut group, vec![path.clone()], &loaded)?;
            }
            Ok(())
        })();
        if let Err(mut e) = result {
            e.path = include.file;
            e.position = Some(Box::new(include.position));
            append_error(&mut errors, e);
        }
    }
    parse_group(
        &mut context,
        group,
        &mut loaded,
        &mut documents,
        &mut errors,
    )?;
    let mut group = Vec::new();
    let extensions = (|| -> Result<()> {
        if exists(&context, "plugness_ext")? {
            context.secure.clone().visit("plugness_ext", |child| {
                let result = (|| -> Result<()> {
                    if !context.secure.resolve(&child)?.is_dir() {
                        return Ok(());
                    }
                    let name = child.rsplit('/').next().unwrap_or("");
                    if name.parse::<plugness_types::Name>().is_err() {
                        return Err(LoadError::new(
                            "PLG-1007",
                            &child,
                            "invalid extension directory Name",
                        ));
                    }
                    let declaration = format!("{child}/extension.yaml");
                    if exists(&context, &declaration)? {
                        merge_candidates(&mut group, vec![declaration], &loaded)?;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    append_error(&mut errors, e);
                }
                Ok(())
            })?;
        }
        Ok(())
    })();
    if let Err(e) = extensions {
        append_error(&mut errors, e);
    }
    parse_group(
        &mut context,
        group,
        &mut loaded,
        &mut documents,
        &mut errors,
    )?;
    for document in documents.iter_mut().filter(|_| resolve) {
        let bytes = context.cache.get(&document.path).expect("loaded source");
        context.source =
            std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
                .expect("parsed UTF-8")
                .to_owned();
        if let Err(mut e) = references::resolve_document(&mut document.node, &mut context) {
            fn authored(e: &mut LoadError, file: &str) {
                if e.code.starts_with("PLG-1") || e.code.starts_with("PLG-3") {
                    e.path = file.into();
                }
                for e in &mut e.related {
                    authored(e, file);
                }
            }
            authored(&mut e, &document.path);
            append_error(&mut errors, e);
        }
    }
    let packs_lock = match (|| -> Result<Option<Vec<u8>>> {
        if resolve && exists(&context, ".plugness/packs.lock")? {
            Ok(Some(context.read(".plugness/packs.lock", MAX_FILE_BYTES)?))
        } else {
            Ok(None)
        }
    })() {
        Ok(v) => v,
        Err(e) => {
            append_error(&mut errors, e);
            None
        }
    };
    let errors = errors.map(earliest);
    context.inputs.sort_by(|a, b| utf16_cmp(&a.path, &b.path));
    Ok((
        LoadedProject {
            documents,
            packs_lock,
            inputs: context.inputs,
            read_order: context.read_order,
        },
        errors,
    ))
}
