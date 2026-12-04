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
    MOVEFILE_WRITE_THROUGH, MoveFileExW,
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

    fn remove_file(&self, path: &Path) -> SysResult<()> {
        // Not `std::fs::remove_file`: it deletes read-only files too (it asks
        // to ignore the attribute). A user who made a file read-only meant to
        // protect it, and `replace` (MoveFileExW) refuses such a target, so
        // deleting must refuse it as well. DeleteFileW keeps that rule.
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
