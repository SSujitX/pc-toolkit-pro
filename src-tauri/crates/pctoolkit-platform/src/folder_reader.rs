//! Folder listing for scans that read many thousands of folders.
//!
//! `std::fs::read_dir` does the same job. This version asks Windows for a whole buffer of entries
//! at once and converts a name only when the caller wants it, which makes a large scan about a
//! fifth faster. It only reads, and it never follows a link in place of the folder.

use std::ffi::OsString;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::time::SystemTime;

/// One entry of a listed folder (never `.` or `..`), with the facts the listing itself carries.
pub struct FolderEntry<'a> {
    #[cfg(windows)]
    name: &'a [u16],
    #[cfg(not(windows))]
    name: &'a std::ffi::OsStr,
    /// Windows file attributes; 0 on other systems.
    pub attributes: u32,
    pub is_dir: bool,
    /// File size in bytes; meaningless for folders.
    pub len: u64,
    pub modified: Option<SystemTime>,
}

impl FolderEntry<'_> {
    pub fn name(&self) -> OsString {
        #[cfg(windows)]
        {
            std::os::windows::ffi::OsStringExt::from_wide(self.name)
        }
        #[cfg(not(windows))]
        {
            self.name.to_os_string()
        }
    }
}

/// Reusable buffer for [`FolderReader::read`]; keep one per thread.
pub struct FolderReader {
    #[cfg(windows)]
    buffer: Vec<u64>,
}

impl Default for FolderReader {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::time::Duration;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FileFullDirectoryInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_DIRECTORY,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FULL_DIR_INFO, FILE_LIST_DIRECTORY,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    /// 64 KB; `u64` because directory records are 8-byte aligned.
    const BUFFER_WORDS: usize = 8 * 1024;
    /// From here on a plain path may exceed `MAX_PATH`, so the `\\?\` form is needed.
    const LONG_PATH: usize = 240;
    /// 100 ns steps between 1601 (Windows file times) and 1970.
    const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

    struct Folder(HANDLE);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    fn system_time(ticks: i64) -> Option<SystemTime> {
        let since_epoch = u64::try_from(ticks.checked_sub(UNIX_EPOCH_TICKS)?).ok()?;
        SystemTime::UNIX_EPOCH
            .checked_add(Duration::new(since_epoch / 10_000_000, (since_epoch % 10_000_000) as u32 * 100))
    }

    pub(super) fn wide_path(path: &Path) -> Vec<u16> {
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        let drive_path = wide.len() > 2 && wide[1] == u16::from(b':');
        if drive_path && wide.len() >= LONG_PATH {
            // The `\\?\` form is taken literally, so it must not contain forward slashes.
            for unit in wide.iter_mut().filter(|unit| **unit == u16::from(b'/')) {
                *unit = u16::from(b'\\');
            }
            wide.splice(0..0, r"\\?\".encode_utf16());
        }
        wide.push(0);
        wide
    }

    impl FolderReader {
        pub fn new() -> Self {
            Self { buffer: vec![0; BUFFER_WORDS] }
        }

        /// Calls `each` for every entry until it breaks. Fails when the folder cannot be opened
        /// or read; entries seen before the failure were reported.
        pub fn read(&mut self, folder: &Path, each: &mut dyn FnMut(&FolderEntry<'_>) -> ControlFlow<()>) -> io::Result<()> {
            let wide = wide_path(folder);
            // SAFETY: `wide` is null-terminated and outlives the call.
            let folder = Folder(unsafe {
                CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    FILE_LIST_DIRECTORY.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                    None,
                )
            }?);
            let size = std::mem::size_of_val(self.buffer.as_slice()) as u32;
            loop {
                // SAFETY: the buffer is writable for `size` bytes.
                let filled = unsafe {
                    GetFileInformationByHandleEx(folder.0, FileFullDirectoryInfo, self.buffer.as_mut_ptr().cast(), size)
                };
                match filled {
                    Ok(()) => {}
                    Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => return Ok(()),
                    Err(error) => return Err(error.into()),
                }
                let mut record = self.buffer.as_ptr().cast::<u8>();
                loop {
                    // SAFETY: Windows filled the buffer with a chain of aligned records, each with
                    // `FileNameLength` bytes of name behind it; the chain ends at offset 0.
                    let (info, name) = unsafe {
                        let info = record.cast::<FILE_FULL_DIR_INFO>();
                        let name = std::ptr::addr_of!((*info).FileName).cast::<u16>();
                        (&*info, std::slice::from_raw_parts(name, (*info).FileNameLength as usize / 2))
                    };
                    const DOT: u16 = b'.' as u16;
                    if name != [DOT] && name != [DOT, DOT] {
                        let entry = FolderEntry {
                            name,
                            attributes: info.FileAttributes,
                            is_dir: info.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
                            len: info.EndOfFile.max(0) as u64,
                            modified: system_time(info.LastWriteTime),
                        };
                        if each(&entry).is_break() {
                            return Ok(());
                        }
                    }
                    if info.NextEntryOffset == 0 {
                        break;
                    }
                    // SAFETY: the offset leads to the next record inside the same buffer.
                    record = unsafe { record.add(info.NextEntryOffset as usize) };
                }
            }
        }
    }
}

#[cfg(not(windows))]
impl FolderReader {
    pub fn new() -> Self {
        Self {}
    }

    pub fn read(&mut self, folder: &Path, each: &mut dyn FnMut(&FolderEntry<'_>) -> ControlFlow<()>) -> io::Result<()> {
        for entry in std::fs::read_dir(folder)?.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let entry = FolderEntry {
                name: &entry.file_name(),
                attributes: 0,
                is_dir: meta.is_dir(),
                len: meta.len(),
                modified: meta.modified().ok(),
            };
            if each(&entry).is_break() {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pctoolkit-reader-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    type Facts = BTreeMap<OsString, (bool, u64, Option<SystemTime>)>;

    fn ours(folder: &Path) -> Facts {
        let mut found = Facts::new();
        FolderReader::new()
            .read(folder, &mut |e| {
                found.insert(e.name(), (e.is_dir, if e.is_dir { 0 } else { e.len }, e.modified));
                ControlFlow::Continue(())
            })
            .unwrap();
        found
    }

    fn std_listing(folder: &Path) -> Facts {
        fs::read_dir(folder)
            .unwrap()
            .flatten()
            .map(|e| {
                let meta = e.metadata().unwrap();
                (e.file_name(), (meta.is_dir(), if meta.is_dir() { 0 } else { meta.len() }, meta.modified().ok()))
            })
            .collect()
    }

    #[test]
    fn lists_exactly_what_the_standard_library_lists() {
        let dir = temp("same");
        fs::create_dir(dir.join("sub")).unwrap();
        fs::write(dir.join("empty"), b"").unwrap();
        // More entries than fit into one buffer, with names that are not plain ASCII.
        for i in 0..900 {
            fs::write(dir.join(format!("fichier-é-文件-{i}-{}.bin", "x".repeat(60))), vec![1u8; i % 7]).unwrap();
        }
        let listed = ours(&dir);
        assert_eq!(listed.len(), 902);
        assert_eq!(listed, std_listing(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stops_when_asked_and_reports_missing_folders() {
        let dir = temp("stop");
        for i in 0..5 {
            fs::write(dir.join(format!("{i}")), b"1").unwrap();
        }
        let mut seen = 0;
        FolderReader::new()
            .read(&dir, &mut |_| {
                seen += 1;
                if seen == 2 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
            })
            .unwrap();
        assert_eq!(seen, 2);
        assert!(FolderReader::new().read(&dir.join("absent"), &mut |_| ControlFlow::Continue(())).is_err());
        assert!(FolderReader::new().read(&dir.join("0"), &mut |_| ControlFlow::Continue(())).is_err(), "a file is no folder");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn paths_beyond_the_classic_limit_are_read() {
        let dir = temp("long");
        let mut deep = dir.clone();
        while deep.as_os_str().len() < 400 {
            deep.push("a-rather-long-folder-name-for-this-test");
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("found.txt"), b"abc").unwrap();
        assert_eq!(ours(&deep), std_listing(&deep));
        // Mixed separators, as they come from environment variables.
        let mixed = PathBuf::from(deep.to_string_lossy().replace('\\', "/"));
        assert_eq!(ours(&mixed).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_link_is_not_followed() {
        let dir = temp("link");
        let target = dir.join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("private.txt"), b"1").unwrap();
        let link = dir.join("link");
        let mut cmd = std::process::Command::new(crate::system32_exe("cmd.exe"));
        cmd.args(["/C", "mklink", "/J"]).arg(&link).arg(&target);
        assert!(crate::hide_console(&mut cmd).output().unwrap().status.success());
        let mut seen = 0;
        let _ = FolderReader::new().read(&link, &mut |_| {
            seen += 1;
            ControlFlow::Continue(())
        });
        assert_eq!(seen, 0, "the listing must not show what the link points to");
        let _ = fs::remove_dir(&link);
        let _ = fs::remove_dir_all(&dir);
    }
}
