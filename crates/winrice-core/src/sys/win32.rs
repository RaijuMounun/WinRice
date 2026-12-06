//! Real system access through Win32 (ADR 0009). The only module that may use
//! `unsafe`, and only for the few calls the standard library doesn't offer.

#![allow(unsafe_code)]

use super::{Fs, Node, SysError, SysResult};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{
    DeleteFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileAttributeTagInfo, GetFileInformationByHandleEx, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW,
};

/// Win32 error codes the engine distinguishes.
mod code {
    pub const FILE_NOT_FOUND: i32 = 2;
    pub const PATH_NOT_FOUND: i32 = 3;
    pub const ACCESS_DENIED: i32 = 5;
    pub const SHARING_VIOLATION: i32 = 32;
    pub const LOCK_VIOLATION: i32 = 33;
    pub const HANDLE_DISK_FULL: i32 = 39;
    pub const FILE_EXISTS: i32 = 80;
    pub const DISK_FULL: i32 = 112;
    pub const DIR_NOT_EMPTY: i32 = 145;
    pub const ALREADY_EXISTS: i32 = 183;
    pub const UNABLE_TO_REMOVE_REPLACED: i32 = 1175;
    pub const UNABLE_TO_MOVE_REPLACEMENT: i32 = 1176;
    pub const CANT_ACCESS_FILE: i32 = 1920;
    /// `ERROR_CLOUD_FILE_*` lie in 358..=404 (winerror.h).
    pub const CLOUD_FIRST: i32 = 358;
    pub const CLOUD_LAST: i32 = 404;
    /// `ERROR_FILE_OFFLINE`, `ERROR_REMOTE_STORAGE_NOT_ACTIVE`.
    pub const FILE_OFFLINE: i32 = 4350;
    pub const REMOTE_STORAGE_NOT_ACTIVE: i32 = 4351;
}

/// Bit 29 of a reparse tag marks a name surrogate: symbolic links, junctions
/// and mount points (`IsReparseTagNameSurrogate` in winnt.h).
const NAME_SURROGATE_BIT: u32 = 0x2000_0000;

pub(crate) fn map_os(code: i32, message: String) -> SysError {
    match code {
        code::FILE_NOT_FOUND | code::PATH_NOT_FOUND => SysError::NotFound,
        code::ACCESS_DENIED => SysError::AccessDenied,
        code::SHARING_VIOLATION | code::LOCK_VIOLATION => SysError::SharingViolation,
        code::HANDLE_DISK_FULL | code::DISK_FULL => SysError::DiskFull,
        code::FILE_EXISTS | code::ALREADY_EXISTS => SysError::AlreadyExists,
        code::DIR_NOT_EMPTY => SysError::NotEmpty,
        code::CANT_ACCESS_FILE => SysError::LinkRefused,
        code::CLOUD_FIRST..=code::CLOUD_LAST
        | code::FILE_OFFLINE
        | code::REMOTE_STORAGE_NOT_ACTIVE => SysError::CloudUnavailable,
        _ => SysError::Os { code, message },
    }
}

fn map_io(e: io::Error) -> SysError {
    match e.raw_os_error() {
        Some(code) => map_os(code, e.to_string()),
        None => SysError::Os {
            code: -1,
            message: e.to_string(),
        },
    }
}

fn wide(path: &Path) -> SysResult<Vec<u16>> {
    let w: Vec<u16> = OsStr::new(path).encode_wide().collect();
    if w.contains(&0) {
        return Err(SysError::InvalidPath(path.display().to_string()));
    }
    Ok(w.into_iter().chain(std::iter::once(0)).collect())
}

/// Opens `path` itself (not what a link points to), with no data access, so
/// it works on directories and doesn't block other programs.
fn open_no_follow(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
}

fn reparse_tag(file: &File) -> SysResult<u32> {
    let mut info = FILE_ATTRIBUTE_TAG_INFO {
        FileAttributes: 0,
        ReparseTag: 0,
    };
    // SAFETY: the handle is open for the lifetime of `file`; `info` is a valid,
    // correctly sized out buffer for the FileAttributeTagInfo class.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileAttributeTagInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(map_io(io::Error::last_os_error()));
    }
    Ok(info.ReparseTag)
}

/// `DELETE` standard access right (winnt.h).
const DELETE_ACCESS: u32 = 0x0001_0000;

/// Renaming over or deleting a file that another program holds open without
/// `FILE_SHARE_DELETE` fails with ACCESS_DENIED, not SHARING_VIOLATION
/// (measured: win32_fs tests). That would make an antivirus scan look like a
/// permission problem and skip the retry. So on ACCESS_DENIED, try to open
/// each file involved for delete with full sharing: a sharing violation there
/// means "held by someone", which is retried; anything else stays a real
/// permission error (read-only file, ACL).
fn explain_access_denied(err: SysError, paths: &[&Path]) -> SysError {
    if err != SysError::AccessDenied {
        return err;
    }
    for path in paths {
        let probe = OpenOptions::new()
            .access_mode(DELETE_ACCESS)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path);
        if let Err(e) = probe
            && map_io(e) == SysError::SharingViolation
        {
            return SysError::SharingViolation;
        }
    }
    err
}

/// The real file system.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinFs;

impl Fs for WinFs {
    fn node(&self, path: &Path) -> SysResult<Node> {
        let file = match open_no_follow(path) {
            Ok(f) => f,
            Err(e) => {
                return match map_io(e) {
                    SysError::NotFound => Ok(Node::Absent),
                    other => Err(other),
                };
            }
        };
        let meta = file.metadata().map_err(map_io)?;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            && reparse_tag(&file)? & NAME_SURROGATE_BIT != 0
        {
            return Ok(Node::Link);
        }
        Ok(if meta.is_dir() {
            Node::Dir
        } else {
            Node::File { size: meta.len() }
        })
    }

    fn read(&self, path: &Path) -> SysResult<Vec<u8>> {
        match self.node(path)? {
            Node::File { .. } => std::fs::read(path).map_err(map_io),
            Node::Absent => Err(SysError::NotFound),
            Node::Dir => Err(SysError::AccessDenied),
            Node::Link => Err(SysError::LinkRefused),
        }
    }

    fn write_new(&self, path: &Path, data: &[u8]) -> SysResult<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(map_io)?;
        // `sync_all` is FlushFileBuffers: the content is on disk before the
        // rename that publishes it (ADR 0003 §6).
        let written = file.write_all(data).and_then(|()| file.sync_all());
        if let Err(e) = written {
            drop(file);
            // Best effort: a leftover temp file is also deleted by recovery,
            // which knows every temp name from the journal.
            let _ = std::fs::remove_file(path);
            return Err(map_io(e));
        }
        Ok(())
    }

    fn replace(&self, from: &Path, to: &Path) -> SysResult<()> {
        let (from_w, to_w) = (wide(from)?, wide(to)?);
        match self.node(to)? {
            Node::File { .. } => {}
            Node::Absent => return move_into_place(&from_w, &to_w, from, to),
            Node::Dir => return Err(SysError::AccessDenied),
            Node::Link => return Err(SysError::LinkRefused),
        }
        // An existing target keeps its ACL, attributes (hidden, system) and
        // other file identity: ReplaceFileW copies them onto the new content
        // before swapping (spec 003 §3.2). MoveFileExW would give the file the
        // temp file's inherited ACL and drop explicit entries (measured).
        // Without a backup name, a failure leaves both files under their own
        // names (ERROR_UNABLE_TO_REMOVE_REPLACED, _MOVE_REPLACEMENT).
        // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call;
        // the optional arguments are null as documented.
        let ok = unsafe {
            ReplaceFileW(
                to_w.as_ptr(),
                from_w.as_ptr(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if ok == 0 {
            let err = io::Error::last_os_error();
            let err = match err.raw_os_error() {
                Some(code::UNABLE_TO_REMOVE_REPLACED | code::UNABLE_TO_MOVE_REPLACEMENT) => {
                    SysError::AccessDenied
                }
                _ => map_io(err),
            };
            return Err(explain_access_denied(err, &[to, from]));
        }
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> SysResult<()> {
        // Not `std::fs::remove_file`: it deletes read-only files too (it asks
        // to ignore the attribute). A user who made a file read-only meant to
        // protect it, and `replace` refuses such a target, so deleting must
        // refuse it as well. DeleteFileW keeps that rule.
        let w = wide(path)?;
        // SAFETY: `w` is NUL-terminated UTF-16 and outlives the call.
        let ok = unsafe { DeleteFileW(w.as_ptr()) };
        if ok == 0 {
            let err = map_io(io::Error::last_os_error());
            return Err(explain_access_denied(err, &[path]));
        }
        Ok(())
    }

    fn create_dir(&self, path: &Path) -> SysResult<()> {
        std::fs::create_dir(path).map_err(map_io)
    }

    fn remove_dir(&self, path: &Path) -> SysResult<()> {
        std::fs::remove_dir(path).map_err(map_io)
    }

    fn list_dir(&self, path: &Path) -> SysResult<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(path).map_err(map_io)? {
            let name = entry.map_err(map_io)?.file_name();
            let name = name
                .into_string()
                .map_err(|n| SysError::Unsupported(format!("file name {}", n.display())))?;
            names.push(name);
        }
        Ok(names)
    }
}

/// Publishes a new file where none exists.
fn move_into_place(from_w: &[u16], to_w: &[u16], from: &Path, to: &Path) -> SysResult<()> {
    // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call.
    let ok = unsafe {
        MoveFileExW(
            from_w.as_ptr(),
            to_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        let err = map_io(io::Error::last_os_error());
        return Err(explain_access_denied(err, &[to, from]));
    }
    Ok(())
}

// ---- Registry (HKCU only) ----

use super::{HkcuKey, RegKind, RegValue, Registry};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_CREATE_SUB_KEY, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE,
    REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_OPENED_EXISTING_KEY,
    REG_OPTION_NON_VOLATILE, REG_QWORD, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegQueryValueExW, RegSetValueExW,
};

const ERROR_MORE_DATA: u32 = 234;

/// Registry functions return the error code instead of setting the last error.
fn check(status: u32) -> SysResult<()> {
    if status == 0 {
        return Ok(());
    }
    let code = status as i32;
    Err(map_os(code, io::Error::from_raw_os_error(code).to_string()))
}

fn wide_str(s: &str) -> SysResult<Vec<u16>> {
    if s.contains('\0') {
        return Err(SysError::InvalidPath(s.replace('\0', "\\0")));
    }
    Ok(s.encode_utf16().chain(std::iter::once(0)).collect())
}

/// An open key, closed on drop.
struct OpenKey(HKEY);

impl Drop for OpenKey {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful open or create and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn open(key: &HkcuKey, access: REG_SAM_FLAGS) -> SysResult<OpenKey> {
    let path = wide_str(key.as_str())?;
    let mut handle: HKEY = std::ptr::null_mut();
    // SAFETY: `path` is NUL-terminated and `handle` is a valid out pointer.
    check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut handle) })?;
    Ok(OpenKey(handle))
}

fn kind_from(ty: REG_VALUE_TYPE) -> SysResult<RegKind> {
    Ok(match ty {
        REG_SZ => RegKind::Sz,
        REG_EXPAND_SZ => RegKind::ExpandSz,
        REG_MULTI_SZ => RegKind::MultiSz,
        REG_DWORD => RegKind::Dword,
        REG_QWORD => RegKind::Qword,
        REG_BINARY => RegKind::Binary,
        other => {
            return Err(SysError::Unsupported(format!(
                "registry value type {other}"
            )));
        }
    })
}

fn kind_to(kind: RegKind) -> REG_VALUE_TYPE {
    match kind {
        RegKind::Sz => REG_SZ,
        RegKind::ExpandSz => REG_EXPAND_SZ,
        RegKind::MultiSz => REG_MULTI_SZ,
        RegKind::Dword => REG_DWORD,
        RegKind::Qword => REG_QWORD,
        RegKind::Binary => REG_BINARY,
    }
}

/// The real registry, limited to `HKEY_CURRENT_USER` by [`HkcuKey`].
/// Values are read and written as raw bytes: nothing is expanded, converted
/// or NUL-terminated on WinRice's behalf (spec 003 §3.2).
#[derive(Debug, Default, Clone, Copy)]
pub struct WinRegistry;

impl Registry for WinRegistry {
    fn key_exists(&self, key: &HkcuKey) -> SysResult<bool> {
        match open(key, KEY_QUERY_VALUE) {
            Ok(_) => Ok(true),
            Err(SysError::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn create_key(&self, key: &HkcuKey) -> SysResult<()> {
        // Create exactly one level: open the parent, then create the leaf in it,
        // so a missing parent is an error instead of being created silently.
        let (parent, leaf) = match key.as_str().rsplit_once('\\') {
            Some((p, l)) => (Some(HkcuKey::new(p)?), l),
            None => (None, key.as_str()),
        };
        let parent = match parent {
            Some(p) => Some(open(&p, KEY_CREATE_SUB_KEY)?),
            None => None,
        };
        let base = parent.as_ref().map_or(HKEY_CURRENT_USER, |k| k.0);
        let leaf = wide_str(leaf)?;
        let mut handle: HKEY = std::ptr::null_mut();
        let mut disposition = 0;
        // SAFETY: `leaf` is NUL-terminated; the out pointers are valid; class and
        // security attributes are null as documented.
        check(unsafe {
            RegCreateKeyExW(
                base,
                leaf.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ,
                std::ptr::null(),
                &mut handle,
                &mut disposition,
            )
        })?;
        drop(OpenKey(handle));
        if disposition == REG_OPENED_EXISTING_KEY {
            return Err(SysError::AlreadyExists);
        }
        Ok(())
    }

    fn delete_key(&self, key: &HkcuKey) -> SysResult<()> {
        {
            let k = open(key, KEY_READ)?;
            let (mut subkeys, mut values) = (0u32, 0u32);
            // SAFETY: the key is open; unused outputs are null as documented.
            check(unsafe {
                RegQueryInfoKeyW(
                    k.0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &mut subkeys,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut values,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            })?;
            if subkeys > 0 || values > 0 {
                return Err(SysError::NotEmpty);
            }
        }
        let path = wide_str(key.as_str())?;
        // SAFETY: `path` is NUL-terminated. RegDeleteKeyW never deletes subkeys.
        check(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, path.as_ptr()) })
    }

    fn get_value(&self, key: &HkcuKey, name: &str) -> SysResult<Option<RegValue>> {
        let k = open(key, KEY_QUERY_VALUE)?;
        let name = wide_str(name)?;
        let mut data: Vec<u8> = Vec::new();
        loop {
            let mut ty: REG_VALUE_TYPE = 0;
            let mut len = u32::try_from(data.len())
                .map_err(|_| SysError::Unsupported("registry value too large".into()))?;
            let ptr = if data.is_empty() {
                std::ptr::null_mut()
            } else {
                data.as_mut_ptr()
            };
            // SAFETY: `name` is NUL-terminated; `ptr` is null or points to `len`
            // writable bytes; the other out pointers are valid.
            let status = unsafe {
                RegQueryValueExW(k.0, name.as_ptr(), std::ptr::null(), &mut ty, ptr, &mut len)
            };
            match status {
                0 if !data.is_empty() || len == 0 => {
                    data.truncate(len as usize);
                    let kind = kind_from(ty)?;
                    return Ok(Some(RegValue { kind, data }));
                }
                // First call (size query) or the value grew in between: resize.
                0 | ERROR_MORE_DATA => data.resize(len.max(1) as usize, 0),
                other => {
                    return match check(other) {
                        Err(SysError::NotFound) | Ok(()) => Ok(None),
                        Err(e) => Err(e),
                    };
                }
            }
        }
    }

    fn set_value(&self, key: &HkcuKey, name: &str, value: &RegValue) -> SysResult<()> {
        let k = open(key, KEY_SET_VALUE)?;
        let name = wide_str(name)?;
        let len = u32::try_from(value.data.len())
            .map_err(|_| SysError::Unsupported("registry value too large".into()))?;
        // SAFETY: `name` is NUL-terminated; `data` holds `len` readable bytes.
        check(unsafe {
            RegSetValueExW(
                k.0,
                name.as_ptr(),
                0,
                kind_to(value.kind),
                value.data.as_ptr(),
                len,
            )
        })
    }

    fn delete_value(&self, key: &HkcuKey, name: &str) -> SysResult<()> {
        let k = open(key, KEY_SET_VALUE)?;
        let name = wide_str(name)?;
        // SAFETY: `name` is NUL-terminated.
        check(unsafe { RegDeleteValueW(k.0, name.as_ptr()) })
    }
}
