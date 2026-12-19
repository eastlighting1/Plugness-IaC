//! Sequential read-only JSON-RPC frontend. Configuration errors belong in results.
pub mod compile;
pub mod tools;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const IR_VERSION: &str = "plugness.dev/ir/v1alpha1";
pub const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;
const PRESETS: &[&str] = &[
    "starter",
    "readonly",
    "code-worker",
    "reviewer",
    "net-closed",
    "shield-basic",
    "multi-agent",
    "paper-writing",
    "market-research",
    "bug-fix",
    "data-analysis",
    "translation",
    "customer-support",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileParams {
    pub root: PathBuf,
    pub domain: Option<String>,
    pub blueprint: Option<String>,
    pub sets: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub reason: String,
    pub details: Map<String, Value>,
}
impl RpcError {
    pub fn new(code: i32, message: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            reason: reason.into(),
            details: Map::new(),
        }
    }
    pub fn failure(message: impl Into<String>) -> Self {
        Self::new(-32004, message, "frontend_failure")
    }
    pub fn detail(mut self, key: &str, value: Value) -> Self {
        self.details.insert(key.into(), value);
        self
    }
    fn params(message: impl Into<String>) -> Self {
        Self::new(-32602, message, "invalid_params")
    }
}
fn object<'a>(value: &'a Value, allowed: &[&str]) -> Result<&'a Map<String, Value>, RpcError> {
    let object = value
        .as_object()
        .ok_or_else(|| RpcError::params("params must be an object"))?;
    if let Some(key) = object.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(RpcError::params(format!("unknown parameter {key}")));
    }
    Ok(object)
}
fn root(object: &Map<String, Value>) -> Result<PathBuf, RpcError> {
    let root = object
        .get("root")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::params("root must be an absolute path"))?;
    let path = PathBuf::from(root);
    if !path.is_absolute() || root.contains('\0') {
        return Err(RpcError::params("root must be an absolute path"));
    }
    Ok(path)
}
fn nullable(object: &Map<String, Value>, key: &str) -> Result<Option<String>, RpcError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        _ => Err(RpcError::params(format!("{key} must be a string or null"))),
    }
}
pub fn compile_params(value: &Value) -> Result<CompileParams, RpcError> {
    let params = object(value, &["root", "selector", "args"])?;
    let mut result = CompileParams {
        root: root(params)?,
        domain: None,
        blueprint: None,
        sets: Vec::new(),
    };
    if let Some(selector) = params.get("selector") {
        let selector = object(selector, &["domain", "blueprint"])?;
        result.domain = nullable(selector, "domain")?;
        result.blueprint = nullable(selector, "blueprint")?;
    }
    if let Some(args) = params.get("args") {
        let args = object(args, &["set"])?;
        if let Some(sets) = args.get("set") {
            let values = sets
                .as_array()
                .ok_or_else(|| RpcError::params("args.set must be an array of strings"))?;
            for value in values {
                result.sets.push(
                    value
                        .as_str()
                        .ok_or_else(|| RpcError::params("args.set must be an array of strings"))?
                        .to_string(),
                );
            }
        }
    }
    Ok(result)
}
type Compiler = fn(&CompileParams, &str) -> Result<Value, RpcError>;
pub struct Server {
    initialized: bool,
    binary_hash: Option<String>,
    executable: PathBuf,
    init_root: PathBuf,
    compiler: Compiler,
}
impl Server {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            initialized: false,
            binary_hash: None,
            executable: std::env::current_exe()?,
            init_root: std::env::current_dir()?,
            compiler: compile::compile,
        })
    }
    fn binary_hash(&mut self) -> Result<&str, RpcError> {
        if self.binary_hash.is_none() {
            let mut file = File::open(&self.executable)
                .map_err(|_| RpcError::failure("cannot read running executable"))?;
            let mut hash = Sha256::new();
            let mut block = [0u8; 65536];
            loop {
                let count = file
                    .read(&mut block)
                    .map_err(|_| RpcError::failure("cannot read running executable"))?;
                if count == 0 {
                    break;
                }
                hash.update(&block[..count]);
            }
            self.binary_hash = Some(format!("{:x}", hash.finalize()));
        }
        Ok(self.binary_hash.as_deref().expect("assigned binary hash"))
    }
    fn dispatch(&mut self, method: &str, params: &Value) -> Result<Value, RpcError> {
        if method != "handshake" && !self.initialized {
            return Err(RpcError::new(
                -32001,
                "handshake must be first",
                "fep_not_initialized",
            ));
        }
        match method {
            "handshake" => {
                let fields = object(params, &["protocol", "irVersions", "core"])?;
                if !fields
                    .get("protocol")
                    .is_some_and(|v| v.is_i64() || v.is_u64())
                {
                    return Err(RpcError::params("protocol must be an integer"));
                }
                let versions = fields
                    .get("irVersions")
                    .and_then(Value::as_array)
                    .filter(|a| !a.is_empty() && a.iter().all(Value::is_string))
                    .ok_or_else(|| {
                        RpcError::params("irVersions must be a non-empty string array")
                    })?;
                let _ = versions;
                let core = object(
                    fields
                        .get("core")
                        .ok_or_else(|| RpcError::params("core is required"))?,
                    &["name", "version"],
                )?;
                if core.get("name").and_then(Value::as_str) != Some("plugness")
                    || !core
                        .get("version")
                        .and_then(Value::as_str)
                        .is_some_and(|version| {
                            version.parse::<plugness_ir::version::Version>().is_ok()
                        })
                {
                    return Err(RpcError::params("invalid core identity"));
                }
                // Version incompatibility is decided by the core (IF-FEP-17).
                self.initialized = true;
                Ok(
                    json!({"name":"yaml","version":VERSION,"protocol":1,"irVersion":IR_VERSION,"irVersions":[IR_VERSION],"capabilities":["init","packs.list","packs.show","packs.eject","fmt","migrate","export","schema","explain"]}),
                )
            }
            "detect" => {
                let path = root(object(params, &["root"])?)?;
                Ok(json!({"entry":iac_loader::detect(&path)}))
            }
            "compile" => {
                let params = compile_params(params)?;
                let compiler = self.compiler;
                let hash = self.binary_hash()?;
                compiler(&params, hash)
            }
            "packs.list" => {
                object(params, &[])?;
                let packs = iac_packs::presentation::list(iac_packs::bundled());
                Ok(
                    json!({"packs":packs.into_iter().map(|p|json!({"name":p.name,"version":p.version,"contentSha256":p.content_sha256,"description":p.description})).collect::<Vec<_>>()}),
                )
            }
            "packs.show" | "packs.eject" => {
                let params = object(params, &["name", "version"])?;
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcError::params("name must be a string"))?;
                let version = params
                    .get("version")
                    .map(|v| {
                        if v.as_i64().is_some_and(|n| n < 0) {
                            return Err(RpcError::new(
                                -32602,
                                "unknown pack version",
                                "unknown_pack",
                            ));
                        }
                        v.as_u64()
                            .ok_or_else(|| RpcError::params("version must be an integer"))
                    })
                    .transpose()?;
                let catalog = iac_packs::bundled();
                let pack = catalog
                    .get(name, version)
                    .map_err(|e| RpcError::new(-32602, e.message, "unknown_pack"))?;
                if method == "packs.eject" {
                    let files = iac_packs::presentation::eject(catalog, name, version)
                        .map_err(|e| RpcError::new(-32602, e.message, "pack_eject_failed"))?;
                    return Ok(
                        json!({"files":files.into_iter().map(|file|json!({"path":file.path,"content":file.content})).collect::<Vec<_>>()}),
                    );
                }
                let shown = iac_packs::presentation::show(catalog, name, version)
                    .map_err(|e| RpcError::new(-32602, e.message, "unknown_pack"))?;
                Ok(
                    json!({"name":name,"version":pack.descriptor.id.version,"contentSha256":shown.content_sha256,"files":shown.files.into_iter().map(|file|json!({"path":file.path,"content":file.content})).collect::<Vec<_>>()}),
                )
            }
            "schema" => {
                object(params, &[])?;
                Ok(iac_tools::schema::bundle())
            }
            "explain" => {
                let params = object(params, &["code"])?;
                let code = params
                    .get("code")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcError::params("code is required"))?;
                iac_tools::explain::explain(code)
                    .ok_or_else(|| RpcError::new(-32602, "unknown code", "unknown_code"))
            }
            "fmt" => {
                let params = object(params, &["files"])?;
                tools::format(&self.init_root, params, false)
            }
            "migrate" => {
                let params = object(params, &["files", "targetVersion"])?;
                tools::format(&self.init_root, params, true)
            }
            "export" => {
                let params = object(params, &["ir"])?;
                tools::export(
                    params
                        .get("ir")
                        .ok_or_else(|| RpcError::params("ir is required"))?,
                )
            }
            "init" => {
                let params = object(params, &["preset"])?;
                let preset = params
                    .get("preset")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcError::params("preset is required"))?;
                if !PRESETS.contains(&preset) {
                    return Err(RpcError::new(-32602, "unknown preset", "unknown_preset"));
                }
                let files =
                    iac_packs::presentation::init(preset, &self.init_root.to_string_lossy())
                        .map_err(|e| RpcError::failure(e.message))?;
                Ok(
                    json!({"files":files.into_iter().map(|file|json!({"path":file.path,"content":file.content})).collect::<Vec<_>>()}),
                )
            }
            _ => Err(RpcError::new(
                -32601,
                "method not found",
                "method_not_found",
            )),
        }
    }
    pub fn handle(&mut self, request: &Value) -> Value {
        let id = request
            .get("id")
            .filter(|id| id.is_string() || id.is_i64() || id.is_u64())
            .cloned()
            .unwrap_or(Value::Null);
        let Some(fields) = request.as_object() else {
            return response_error(
                id,
                RpcError::new(-32600, "request must be an object", "invalid_request"),
            );
        };
        if id.is_null()
            || fields.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || fields
                .keys()
                .any(|k| !["jsonrpc", "id", "method", "params"].contains(&k.as_str()))
        {
            return response_error(
                id,
                RpcError::new(-32600, "invalid JSON-RPC request", "invalid_request"),
            );
        }
        let Some(method) = fields.get("method").and_then(Value::as_str) else {
            return response_error(
                id,
                RpcError::new(-32600, "method is required", "invalid_request"),
            );
        };
        let empty = json!({});
        let params = fields.get("params").unwrap_or(&empty);
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.dispatch(method, params)
        })) {
            Ok(Ok(result)) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Ok(Err(error)) => response_error(id, error),
            Err(_) => response_error(id, RpcError::failure("request panicked")),
        }
    }
}
fn response_error(id: Value, error: RpcError) -> Value {
    let mut data = json!({"reason":error.reason});
    data.as_object_mut().unwrap().extend(error.details);
    if error.reason == "unknown_preset" {
        data["available"] = json!(PRESETS);
    }
    json!({"jsonrpc":"2.0","id":id,"error":{"code":error.code,"message":error.message,"data":data}})
}
/// Read with a fixed cap, discard an oversized line, then recover at the next LF.
pub fn serve(input: impl BufRead, output: impl Write, server: &mut Server) -> io::Result<()> {
    serve_bounded(input, output, server, MAX_REQUEST_BYTES)
}
fn serve_bounded(
    mut input: impl BufRead,
    mut output: impl Write,
    server: &mut Server,
    limit: usize,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let mut oversized = false;
        let mut saw_bytes = false;
        let mut terminated = false;
        loop {
            let buffer = input.fill_buf()?;
            if buffer.is_empty() {
                break;
            }
            saw_bytes = true;
            let end = buffer.iter().position(|b| *b == b'\n').map(|n| n + 1);
            let count = end.unwrap_or(buffer.len());
            if !oversized {
                if line.len().saturating_add(count) > limit {
                    oversized = true;
                    line.clear();
                } else {
                    line.extend_from_slice(&buffer[..count]);
                }
            }
            input.consume(count);
            if end.is_some() {
                terminated = true;
                break;
            }
        }
        if !saw_bytes {
            break;
        }
        let response = if oversized {
            response_error(
                Value::Null,
                RpcError::new(-32600, "request line exceeds limit", "invalid_request"),
            )
        } else if !terminated {
            response_error(
                Value::Null,
                RpcError::new(
                    -32600,
                    "request line is not LF-terminated",
                    "invalid_request",
                ),
            )
        } else {
            match plugness_ir::document::parse_unique_json(&line) {
                Ok(value) => server.handle(&value),
                Err(_) => response_error(
                    Value::Null,
                    RpcError::new(-32700, "invalid JSON", "parse_error"),
                ),
            }
        };
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}
#[cfg(test)]
mod tests;
