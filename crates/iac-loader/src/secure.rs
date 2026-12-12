//! Portable project paths and handle-verified reads. No file content is read here.
use crate::LoadError;
use std::{
    collections::VecDeque,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

fn denied(code: &'static str, path: &str, reason: impl std::fmt::Display) -> LoadError {
    LoadError::new(
        code,
        path,
        format!("path \"{path}\" is not allowed ({reason})"),
    )
}
fn unreadable(path: &str, error: impl std::fmt::Display) -> LoadError {
    LoadError::new("PLG-1004", path, format!("cannot read \"{path}\": {error}"))
}

/// Reject malformed paths rather than repairing them; one directory slash is allowed.
pub fn validate_path(path: &str) -> Result<String, LoadError> {
    if path.contains("${") {
        let mut error = LoadError::new(
            "PLG-3107",
            path,
            "environment variables are not interpolated; use secret://name",
        );
        error.hint = Some("environment variables are not interpolated; use secret://name".into());
        return Err(error);
    }
    if path.is_empty() || path.chars().count() > 240 {
        return Err(denied(
            "PLG-1007",
            path,
            "empty path or more than 240 characters",
        ));
    }
    if path.starts_with('/')
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
        || path.contains(['*', '?', '<', '>', '|', '"'])
    {
        return Err(denied("PLG-1007", path, "not a relative portable path"));
    }
    let normalized = path.strip_suffix('/').unwrap_or(path);
    let mut depth = 0usize;
    for segment in normalized.split('/') {
        if segment == ".." {
            if depth == 0 {
                return Err(denied("PLG-1002", path, "leaves the project root"));
            }
            depth -= 1;
        } else if segment != "." && !segment.is_empty() {
            depth += 1;
        }
    }
    for segment in normalized.split('/') {
        if matches!(segment, "" | "." | "..") {
            return Err(denied("PLG-1007", path, "empty, dot or parent segment"));
        }
        let stem = segment.split('.').next().unwrap_or("").to_ascii_uppercase();
        let numbered = |prefix: &str| {
            stem.strip_prefix(prefix)
                .is_some_and(|s| s.len() == 1 && matches!(s.as_bytes()[0], b'1'..=b'9'))
        };
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || numbered("COM")
            || numbered("LPT")
        {
            return Err(denied("PLG-1007", path, "reserved name"));
        }
        if segment.ends_with(['.', ' ']) {
            return Err(denied("PLG-1007", path, "segment ends in dot or space"));
        }
    }
    Ok(normalized.into())
}

#[derive(Clone, Debug)]
pub struct SecureRoot {
    real: PathBuf,
}
enum ResolveStep {
    Component(OsString),
    LinkEnd(PathBuf),
}
impl SecureRoot {
    pub fn new(root: &Path) -> Result<Self, LoadError> {
        let real = fs::canonicalize(root).map_err(|e| unreadable(&root.to_string_lossy(), e))?;
        if !real.is_dir() {
            return Err(unreadable(
                &root.to_string_lossy(),
                "project root is not a directory",
            ));
        }
        Ok(Self {
            real: native_path(&real),
        })
    }
    pub fn root(&self) -> &Path {
        &self.real
    }

    pub fn resolve(&self, path: &str) -> Result<PathBuf, LoadError> {
        let path = validate_path(path)?;
        let mut pending: VecDeque<ResolveStep> = path
            .split('/')
            .map(|s| ResolveStep::Component(OsString::from(s)))
            .collect();
        let mut current = self.real.clone();
        let mut visited: Vec<PathBuf> = Vec::new();
        let mut chain = Vec::new();
        let mut hops = 0;
        while let Some(step) = pending.pop_front() {
            let component = match step {
                ResolveStep::Component(part) => part,
                ResolveStep::LinkEnd(parent) => {
                    if within(&parent, &current) {
                        chain.push(
                            current
                                .strip_prefix(&self.real)
                                .unwrap_or(&current)
                                .to_string_lossy()
                                .into_owned(),
                        );
                        chain.push(chain[0].clone());
                        return Err(LoadError::new(
                            "PLG-1003",
                            &path,
                            format!("reference cycle: {}", chain.join(" -> ")),
                        ));
                    }
                    continue;
                }
            };
            if component == "." {
                continue;
            }
            if component == ".." {
                if same_path(&current, &self.real) {
                    return Err(denied("PLG-1006", &path, "link target leaves project root"));
                }
                current.pop();
                continue;
            }
            let candidate = current.join(component);
            let meta = fs::symlink_metadata(&candidate).map_err(|e| unreadable(&path, e))?;
            if is_link(&meta) {
                hops += 1;
                let label = candidate
                    .strip_prefix(&self.real)
                    .unwrap_or(&candidate)
                    .to_string_lossy()
                    .replace('\\', "/");
                chain.push(label);
                if hops > 40 || visited.iter().any(|seen| same_path(seen, &candidate)) {
                    return Err(LoadError::new(
                        "PLG-1003",
                        &path,
                        format!("reference cycle: {}", chain.join(" -> ")),
                    ));
                }
                visited.push(candidate.clone());
                let target = fs::read_link(&candidate).map_err(|e| {
                    denied(
                        "PLG-1006",
                        &path,
                        format!("unresolvable reparse point: {e}"),
                    )
                })?;
                let target = native_path(&target);
                let target = if target.is_absolute() {
                    target
                } else {
                    current.join(target)
                };
                if !within(&target, &self.real) {
                    return Err(denied(
                        "PLG-1006",
                        &path,
                        "link or junction leads outside the project root",
                    ));
                }
                let rest: Vec<_> = target
                    .components()
                    .skip(self.real.components().count())
                    .map(|c| c.as_os_str().to_os_string())
                    .collect();
                pending.push_front(ResolveStep::LinkEnd(current.clone()));
                for component in rest.into_iter().rev() {
                    pending.push_front(ResolveStep::Component(component));
                }
                current.clone_from(&self.real);
            } else {
                current = candidate;
            }
        }
        Ok(current)
    }

    pub fn open(&self, path: &str) -> Result<File, LoadError> {
        self.open_after_check(path, |_| {})
    }
    pub fn is_dir(&self, path: &str) -> Result<bool, LoadError> {
        let checked = self.resolve(path)?;
        let file = self.open_checked(path, &checked)?;
        Ok(file.metadata().map_err(|e| unreadable(path, e))?.is_dir())
    }
    fn open_after_check(&self, path: &str, after: impl FnOnce(&Path)) -> Result<File, LoadError> {
        let checked = self.resolve(path)?;
        after(&checked);
        let file = self.open_checked(path, &checked)?;
        if !file.metadata().map_err(|e| unreadable(path, e))?.is_file() {
            return Err(unreadable(path, "not a regular file"));
        }
        Ok(file)
    }
    fn open_checked(&self, path: &str, checked: &Path) -> Result<File, LoadError> {
        let mut options = OpenOptions::new();
        options.read(true);
        // Never block on a malicious FIFO before we can reject its file type.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(0x800);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x02000000);
        }
        let file = options.open(checked).map_err(|e| unreadable(path, e))?;
        self.verify_handle(path, checked, &file)?;
        Ok(file)
    }
    fn verify_handle(&self, path: &str, checked: &Path, file: &File) -> Result<(), LoadError> {
        let actual = handle_path(file).map_err(|e| {
            denied(
                "PLG-1006",
                path,
                format!("cannot verify opened handle: {e}"),
            )
        })?;
        let actual = native_path(&actual);
        if !same_path(&actual, checked) || !within(&actual, &self.real) {
            return Err(denied(
                "PLG-1006",
                path,
                "opened handle differs from checked path",
            ));
        }
        Ok(())
    }

    /// Return immediate logical child paths; callers choose permitted read origins.
    pub fn list(&self, path: &str) -> Result<Vec<String>, LoadError> {
        let mut entries = Vec::new();
        self.visit(path, |child| {
            entries.push(child);
            Ok(())
        })?;
        entries.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        Ok(entries)
    }
    /// Stream names through an opened directory handle. The caller bounds its
    /// candidate set and sorts selected files before reading content.
    pub fn visit(
        &self,
        path: &str,
        mut callback: impl FnMut(String) -> Result<(), LoadError>,
    ) -> Result<(), LoadError> {
        let normalized = if path.is_empty() {
            String::new()
        } else {
            validate_path(path)?
        };
        let real = if normalized.is_empty() {
            self.real.clone()
        } else {
            self.resolve(&normalized)?
        };
        let file = self.open_checked(path, &real)?;
        let visit = |name: OsString| -> Result<(), LoadError> {
            let name = name
                .into_string()
                .map_err(|_| denied("PLG-1007", path, "non-Unicode filename"))?;
            let child = if normalized.is_empty() {
                name
            } else {
                format!("{normalized}/{name}")
            };
            callback(validate_path(&child)?)
        };
        let mut visit = visit;
        directory_names(&file, &mut |name| visit(name).map_err(io::Error::other)).map_err(|e| {
            e.get_ref()
                .and_then(|inner| inner.downcast_ref::<LoadError>())
                .cloned()
                .unwrap_or_else(|| unreadable(path, e))
        })?;
        self.verify_handle(path, &real, &file)?;
        Ok(())
    }
}

fn same_component(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
    #[cfg(windows)]
    {
        windows_handle::same_component(a, b)
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}
fn within(path: &Path, root: &Path) -> bool {
    let mut parts = path.components();
    root.components().all(|r| {
        parts
            .next()
            .is_some_and(|p| same_component(p.as_os_str(), r.as_os_str()))
    })
}
fn same_path(a: &Path, b: &Path) -> bool {
    a.components().count() == b.components().count() && within(a, b)
}
fn native_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
            return PathBuf::from(format!("\\\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix("\\\\?\\") {
            return PathBuf::from(rest);
        }
    }
    path.into()
}
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}
#[cfg(target_os = "linux")]
fn handle_path(file: &File) -> io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}
#[cfg(windows)]
fn handle_path(file: &File) -> io::Result<PathBuf> {
    windows_handle::path(file)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn handle_path(_: &File) -> io::Result<PathBuf> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "handle path verification requires Windows or Linux",
    ))
}

#[cfg(target_os = "linux")]
fn directory_names(
    file: &File,
    visit: &mut dyn FnMut(OsString) -> io::Result<()>,
) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    for entry in fs::read_dir(format!("/proc/self/fd/{}", file.as_raw_fd()))? {
        visit(entry?.file_name())?;
    }
    Ok(())
}
#[cfg(windows)]
fn directory_names(
    file: &File,
    visit: &mut dyn FnMut(OsString) -> io::Result<()>,
) -> io::Result<()> {
    windows_handle::names(file, visit)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn directory_names(_: &File, _: &mut dyn FnMut(OsString) -> io::Result<()>) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "handle directory enumeration requires Windows or Linux",
    ))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_handle {
    use super::*;
    use std::os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::AsRawHandle,
    };
    use windows_sys::Win32::{
        Foundation::ERROR_NO_MORE_FILES,
        Globalization::{CSTR_EQUAL, CompareStringOrdinal},
        Storage::FileSystem::{
            FILE_ID_BOTH_DIR_INFO, FileIdBothDirectoryInfo, GetFileInformationByHandleEx,
            GetFinalPathNameByHandleW,
        },
    };
    pub(super) fn same_component(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
        let a: Vec<_> = a.encode_wide().collect();
        let b: Vec<_> = b.encode_wide().collect();
        let (Ok(a_len), Ok(b_len)) = (i32::try_from(a.len()), i32::try_from(b.len())) else {
            return false;
        };
        // SAFETY: both UTF-16 buffers remain live for the call and their explicit
        // lengths are checked i32 values; the API does not require NUL termination.
        unsafe { CompareStringOrdinal(a.as_ptr(), a_len, b.as_ptr(), b_len, 1) == CSTR_EQUAL }
    }
    pub(super) fn names(
        file: &File,
        visit: &mut dyn FnMut(OsString) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut buffer = vec![0u64; 8192];
        let bytes_len = buffer.len() * 8;
        loop {
            // SAFETY: file owns a live directory handle. The u64 buffer is aligned
            // and writable for bytes_len bytes for the duration of the call.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    file.as_raw_handle(),
                    FileIdBothDirectoryInfo,
                    buffer.as_mut_ptr().cast(),
                    bytes_len as u32,
                )
            };
            if ok == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                    return Ok(());
                }
                return Err(error);
            }
            // SAFETY: the initialized allocation contains exactly bytes_len bytes.
            let bytes =
                unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), bytes_len) };
            let mut offset = 0;
            loop {
                if offset + std::mem::size_of::<FILE_ID_BOTH_DIR_INFO>() > bytes.len() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid directory record",
                    ));
                }
                // SAFETY: bounds above include the complete fixed-size header;
                // read_unaligned avoids assuming the OS record offset alignment.
                let header = unsafe {
                    std::ptr::read_unaligned(
                        bytes.as_ptr().add(offset).cast::<FILE_ID_BOTH_DIR_INFO>(),
                    )
                };
                let start = offset + std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
                let end = start
                    .checked_add(header.FileNameLength as usize)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "directory name overflow")
                    })?;
                if end > bytes.len() || header.FileNameLength % 2 != 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid directory name",
                    ));
                }
                let units: Vec<u16> = bytes[start..end]
                    .chunks_exact(2)
                    .map(|b| u16::from_ne_bytes([b[0], b[1]]))
                    .collect();
                let name = OsString::from_wide(&units);
                if name != "." && name != ".." {
                    visit(name)?;
                }
                if header.NextEntryOffset == 0 {
                    break;
                }
                if (header.NextEntryOffset as usize) < std::mem::size_of::<FILE_ID_BOTH_DIR_INFO>()
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid directory record offset",
                    ));
                }
                offset = offset
                    .checked_add(header.NextEntryOffset as usize)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "directory offset overflow")
                    })?;
            }
        }
    }
    pub(super) fn path(file: &File) -> io::Result<PathBuf> {
        let mut buffer = vec![0u16; 512];
        loop {
            // SAFETY: File owns a live handle; buffer is writable for exactly its stated length.
            let size = unsafe {
                GetFinalPathNameByHandleW(
                    file.as_raw_handle(),
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    0,
                )
            };
            if size == 0 {
                return Err(io::Error::last_os_error());
            }
            if size as usize >= buffer.len() {
                if size > 32768 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "handle path exceeds Windows path limit",
                    ));
                }
                buffer.resize(size as usize + 1, 0);
            } else {
                buffer.truncate(size as usize);
                return Ok(PathBuf::from(OsString::from_wide(&buffer)));
            }
        }
    }
}

#[cfg(test)]
#[path = "secure_tests.rs"]
mod tests;
