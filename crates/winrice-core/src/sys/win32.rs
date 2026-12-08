//! Real system access through Win32 (ADR 0009). The only module that may use
//! `unsafe`, and only for the few calls the standard library doesn't offer.

#![allow(unsafe_code)]

use super::{Fs, Held, Node, SysError, SysResult};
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
    pub const UNABLE_TO_MOVE_REPLACEMENT_2: i32 = 1177;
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

/// A NUL-terminated wide path for the raw Win32 calls, in verbatim form
/// (`\\?\C:\...`, `\\?\UNC\server\...`) so paths over 260 characters work.
/// The standard library does the same for its own calls; without it, a deep
/// folder could be written by `write_new` but never replaced or deleted.
fn wide(path: &Path) -> SysResult<Vec<u16>> {
    let invalid = || SysError::InvalidPath(path.display().to_string());
    let s = path.to_str().ok_or_else(invalid)?;
    if s.contains('\0') {
        return Err(invalid());
    }
    let verbatim = if s.starts_with(r"\\?\") {
        s.to_owned()
    } else {
        // Verbatim paths skip all normalisation, so normalise first
        // (GetFullPathNameW: separators, `.` and `..`).
        let full = std::path::absolute(path).map_err(map_io)?;
        let full = full.to_str().ok_or_else(invalid)?;
        match full.strip_prefix(r"\\") {
            Some(unc) => format!(r"\\?\UNC\{unc}"),
            None => format!(r"\\?\{full}"),
        }
    };
    Ok(OsStr::new(&verbatim)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect())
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

    fn replace(&self, from: &Path, to: &Path, backup: &Path) -> SysResult<()> {
        let (from_w, to_w) = (wide(from)?, wide(to)?);
        match self.node(to)? {
            Node::File { .. } => {}
            Node::Absent => return move_into_place(&from_w, &to_w, from, to),
            Node::Dir => return Err(SysError::AccessDenied),
            Node::Link => return Err(SysError::LinkRefused),
        }
        // ReplaceFileW would silently overwrite an existing backup file.
        if self.node(backup)? != Node::Absent {
            return Err(SysError::AlreadyExists);
        }
        let backup_w = wide(backup)?;
        // An existing target keeps its ACL, attributes (hidden, system) and
        // other file identity: ReplaceFileW copies them onto the new content
        // before swapping (spec 003 §3.2). MoveFileExW would give the file the
        // temp file's inherited ACL and drop explicit entries (measured).
        //
        // The backup name is not optional for us. Without one, documented
        // failures lose the old file: ERROR_UNABLE_TO_MOVE_REPLACEMENT deletes
        // it, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 leaves it under a name nobody
        // knows. With one, 1175 and 1176 change nothing, and 1177 leaves the
        // old file at `backup`, which we try to move back.
        // SAFETY: all three buffers are NUL-terminated UTF-16 and outlive the
        // call; the reserved arguments are null as documented.
        let ok = unsafe {
            ReplaceFileW(
                to_w.as_ptr(),
                from_w.as_ptr(),
                backup_w.as_ptr(),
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
                Some(code::UNABLE_TO_MOVE_REPLACEMENT_2) => {
                    // SAFETY: both buffers are NUL-terminated UTF-16 and
                    // outlive the call. No REPLACE_EXISTING: `to` is absent.
                    let back = unsafe {
                        MoveFileExW(backup_w.as_ptr(), to_w.as_ptr(), MOVEFILE_WRITE_THROUGH)
                    };
                    if back == 0 {
                        return Err(SysError::ReplaceIncomplete);
                    }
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

    fn flush_dir(&self, path: &Path) -> SysResult<()> {
        // A folder opens with backup semantics; FlushFileBuffers needs write
        // access to it. No reparse point is followed.
        let dir = OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(map_io)?;
        dir.sync_all().map_err(map_io)
    }

    fn hold(&self, path: &Path) -> SysResult<Held<'_>> {
        // A junction to a folder would only fail with ACCESS_DENIED below;
        // name it for what it is. The tag check after opening covers a link
        // made in between.
        if self.node(path)? == Node::Link {
            return Err(SysError::LinkRefused);
        }
        // Share mode 0: every other open that reads, writes or deletes fails
        // with a sharing violation while this handle lives. Attribute-only
        // opens (`node`) still work.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(map_io)?;
        if reparse_tag(&file)? & NAME_SURROGATE_BIT != 0 {
            return Err(SysError::LinkRefused);
        }
        Ok(Held::new(file))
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

use super::{HkcuKey, KeyNames, RegKind, RegValue, Registry};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_CREATE_SUB_KEY, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE,
    REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_OPENED_EXISTING_KEY,
    REG_OPTION_NON_VOLATILE, REG_QWORD, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW, RegFlushKey,
    RegOpenKeyExW, RegQueryInfoKeyW,
};

use windows_sys::Wdk::System::Registry::{
    KeyValuePartialInformation, NtQueryValueKey, NtSetValueKey,
};
use windows_sys::Win32::Foundation::{RtlNtStatusToDosError, UNICODE_STRING};

const STATUS_BUFFER_OVERFLOW: u32 = 0x8000_0005;
const STATUS_BUFFER_TOO_SMALL: u32 = 0xC000_0023;
const STATUS_OBJECT_NAME_NOT_FOUND: u32 = 0xC000_0034;

/// A value name as the NT registry calls take it (counted, no terminator).
struct ValueName(Vec<u16>);

impl ValueName {
    /// Borrows the name; valid while `self` lives.
    fn unicode(&self) -> UNICODE_STRING {
        // Length fits: checked in `value_name`.
        let len = (self.0.len() * 2) as u16;
        UNICODE_STRING {
            Length: len,
            MaximumLength: len,
            Buffer: self.0.as_ptr().cast_mut(),
        }
    }
}

fn value_name(name: &str) -> SysResult<ValueName> {
    let w: Vec<u16> = name.encode_utf16().collect();
    if w.contains(&0) || w.len() * 2 > usize::from(u16::MAX) {
        return Err(SysError::InvalidPath(name.escape_debug().to_string()));
    }
    Ok(ValueName(w))
}

fn nt_error(status: i32) -> SysError {
    // SAFETY: plain conversion of a status code.
    let code = unsafe { RtlNtStatusToDosError(status) } as i32;
    map_os(code, io::Error::from_raw_os_error(code).to_string())
}

/// The bytes of a `u32` buffer, in memory order.
fn as_bytes(buf: &[u32]) -> &[u8] {
    // SAFETY: any u32 slice is a valid u8 slice of four times the length;
    // u8 has alignment 1 and the lifetime is tied to `buf`.
    unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), buf.len() * 4) }
}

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
        // Not RegQueryValueExW: like RegSetValueExW (see `set_value`) it
        // adjusts string data around a missing terminating NUL. Drift
        // detection compares bytes, so a read must return exactly what is
        // stored, and NtQueryValueKey does.
        let k = open(key, KEY_QUERY_VALUE)?;
        let name_w = value_name(name)?;
        let unicode_name = name_w.unicode();
        // KEY_VALUE_PARTIAL_INFORMATION: TitleIndex, Type, DataLength, Data.
        const HEADER: usize = 12;
        // u32 elements keep the buffer aligned for the header.
        let mut buf: Vec<u32> = vec![0; 64];
        loop {
            let size = u32::try_from(buf.len() * 4)
                .map_err(|_| SysError::Unsupported("registry value too large".into()))?;
            let mut needed: u32 = 0;
            // SAFETY: `k.0` is an open key handle (registry handles are NT
            // handles); `unicode_name` points into `name_w`, which outlives the
            // call; `buf` holds `size` writable, 4-byte aligned bytes.
            let status = unsafe {
                NtQueryValueKey(
                    k.0.cast(),
                    &unicode_name,
                    KeyValuePartialInformation,
                    buf.as_mut_ptr().cast(),
                    size,
                    &mut needed,
                )
            };
            match status as u32 {
                0 => {
                    let ty = buf[1];
                    let len = buf[2] as usize;
                    let bytes = as_bytes(&buf).get(HEADER..HEADER + len).ok_or_else(|| {
                        SysError::Unsupported("registry value larger than reported".into())
                    })?;
                    let kind = kind_from(ty)?;
                    return Ok(Some(RegValue {
                        kind,
                        data: bytes.to_vec(),
                    }));
                }
                // The value is larger than the buffer (or grew in between).
                STATUS_BUFFER_OVERFLOW | STATUS_BUFFER_TOO_SMALL => {
                    buf.resize((needed as usize).div_ceil(4).max(buf.len() + 1), 0);
                }
                STATUS_OBJECT_NAME_NOT_FOUND => return Ok(None),
                _ => return Err(nt_error(status)),
            }
        }
    }

    fn set_value(&self, key: &HkcuKey, name: &str, value: &RegValue) -> SysResult<()> {
        // Not RegSetValueExW: for string types it appends a NUL when the data
        // doesn't end with one, and decides that by reading past the buffer,
        // so the stored bytes vary from call to call (measured: a 2-byte REG_SZ
        // came back as 4 bytes about one write in four). Values are stored
        // exactly as given (spec 003 §3.2), so write through NtSetValueKey.
        let k = open(key, KEY_SET_VALUE)?;
        let name_w = value_name(name)?;
        let unicode_name = name_w.unicode();
        let len = u32::try_from(value.data.len())
            .map_err(|_| SysError::Unsupported("registry value too large".into()))?;
        // SAFETY: `k.0` is an open key handle; `unicode_name` points into
        // `name_w`, which outlives the call; `data` holds `len` readable bytes.
        let status = unsafe {
            NtSetValueKey(
                k.0.cast(),
                &unicode_name,
                0,
                kind_to(value.kind),
                value.data.as_ptr().cast(),
                len,
            )
        };
        if status != 0 {
            return Err(nt_error(status));
        }
        Ok(())
    }

    fn delete_value(&self, key: &HkcuKey, name: &str) -> SysResult<()> {
        let k = open(key, KEY_SET_VALUE)?;
        let name = wide_str(name)?;
        // SAFETY: `name` is NUL-terminated.
        check(unsafe { RegDeleteValueW(k.0, name.as_ptr()) })
    }

    fn flush(&self) -> SysResult<()> {
        // SAFETY: a predefined key handle.
        check(unsafe { RegFlushKey(HKEY_CURRENT_USER) })
    }

    fn list_key(&self, key: &HkcuKey) -> SysResult<KeyNames> {
        let k = open(key, KEY_READ)?;
        Ok(KeyNames {
            subkeys: enum_names(|i, buf, len| {
                // SAFETY: `buf` holds `*len` u16s; unused outputs are null.
                unsafe {
                    RegEnumKeyExW(
                        k.0,
                        i,
                        buf,
                        len,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                }
            })?,
            values: enum_names(|i, buf, len| {
                // SAFETY: `buf` holds `*len` u16s; unused outputs are null.
                unsafe {
                    RegEnumValueW(
                        k.0,
                        i,
                        buf,
                        len,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                }
            })?,
        })
    }
}

/// Names from `RegEnumKeyExW` or `RegEnumValueW`, index by index until
/// `ERROR_NO_MORE_ITEMS`. A name longer than the buffer grows it and is read
/// again. Key and value names are at most 255 and 16,383 characters.
fn enum_names(mut call: impl FnMut(u32, *mut u16, *mut u32) -> u32) -> SysResult<Vec<String>> {
    const ERROR_MORE_DATA: u32 = 234;
    const ERROR_NO_MORE_ITEMS: u32 = 259;
    let mut names = Vec::new();
    let mut buf = vec![0u16; 256];
    let mut i = 0;
    loop {
        let mut len = buf.len() as u32;
        match call(i, buf.as_mut_ptr(), &mut len) {
            0 => {
                let name = String::from_utf16(&buf[..len as usize]).map_err(|_| {
                    SysError::Unsupported("a registry name that isn't UTF-16".into())
                })?;
                names.push(name);
                i += 1;
            }
            ERROR_NO_MORE_ITEMS => return Ok(names),
            ERROR_MORE_DATA if buf.len() < 32_768 => buf.resize(32_768, 0),
            status => return check(status).map(|()| names),
        }
    }
}
