//! What an atomic save has to know about the file it replaces.
//!
//! The rename puts a new file in the old one's place, so anything that isn't
//! copied over by hand is lost, and the permissions of the old file itself
//! never get asked.

use std::fs::File;
use std::io;
use std::path::Path;

/// Fail if `target` exists and its permissions don't allow writing. The
/// rename alone would succeed on Unix, since it only needs a writable folder.
/// This also covers ACLs and files locked in the Finder.
pub(crate) fn ensure_writable(target: &Path) -> io::Result<()> {
    // Anything unclear is left for the write itself to report.
    let Ok(meta) = std::fs::metadata(target) else {
        return Ok(());
    };
    if meta.is_file() && !is_writable(target, &meta) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn is_writable(target: &Path, _: &std::fs::Metadata) -> bool {
    // Opening changes nothing without truncating or writing.
    match std::fs::OpenOptions::new().write(true).open(target) {
        Ok(_) => true,
        Err(e) => !matches!(
            e.kind(),
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
        ),
    }
}

#[cfg(not(unix))]
fn is_writable(_: &Path, meta: &std::fs::Metadata) -> bool {
    !meta.permissions().readonly()
}

/// Whether the same file also exists under another name. An atomic save
/// leaves the old content there.
fn has_other_names(target: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(target).is_ok_and(|m| m.is_file() && m.nlink() > 1)
    }
    #[cfg(windows)]
    {
        windows::information(target).is_some_and(|info| info.links > 1)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = target;
        false
    }
}

#[cfg(windows)]
pub(crate) mod windows {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    /// `BY_HANDLE_FILE_INFORMATION` consists of thirteen `DWORD`s.
    const FIELDS: usize = 13;

    pub struct Information {
        pub volume: u32,
        pub links: u32,
        /// Identifies the file on its volume.
        pub index: u64,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(file: *mut c_void, information: *mut [u32; FIELDS]) -> i32;
    }

    pub fn information(path: &std::path::Path) -> Option<Information> {
        let file = std::fs::File::open(path).ok()?;
        let mut information = [0; FIELDS];
        // SAFETY: the handle stays open for the call, and the array has the
        // size and alignment of the structure.
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) };
        (ok != 0).then(|| Information {
            volume: information[7],
            links: information[10],
            index: u64::from(information[11]) << 32 | u64::from(information[12]),
        })
    }
}

/// Why saving to `path` needs a word with the user first, if it does.
#[tauri::command(async)]
pub fn save_obstacle(path: String) -> Option<&'static str> {
    let target = Path::new(&path);
    if ensure_writable(target).is_err() {
        Some("readOnly")
    } else if has_other_names(target) {
        Some("hardLink")
    } else {
        None
    }
}

/// The access control list of a file that is being replaced (macOS).
#[must_use]
pub(crate) struct AccessList {
    #[cfg(target_os = "macos")]
    files: Option<(File, File)>,
}

impl AccessList {
    /// Only for after the rename. The list can deny deleting or changing the
    /// file, which must not get in the way of the rename, or of removing the
    /// temporary file when the save fails.
    pub(crate) fn apply(self) {
        #[cfg(target_os = "macos")]
        if let Some((old, new)) = &self.files {
            macos::copy_access_list(old, new);
        }
    }
}

/// Give `tmp`, which is about to replace `target`, what `target` has besides
/// its content and mode: creation date, and on macOS also extended
/// attributes (Finder tags and comments). The access control list follows
/// with [`AccessList::apply`].
///
/// Best effort: some volumes support none of these, and that is no reason to
/// refuse a save.
pub(crate) fn carry_over(target: &Path, tmp: &File) -> AccessList {
    let Ok(old) = File::open(target) else {
        return AccessList {
            #[cfg(target_os = "macos")]
            files: None,
        };
    };
    #[cfg(target_os = "macos")]
    macos::copy_attributes(&old, tmp);
    #[cfg(any(target_os = "macos", windows))]
    {
        #[cfg(target_os = "macos")]
        use std::os::macos::fs::FileTimesExt;
        #[cfg(windows)]
        use std::os::windows::fs::FileTimesExt;
        if let Ok(created) = old.metadata().and_then(|m| m.created()) {
            let _ = tmp.set_times(std::fs::FileTimes::new().set_created(created));
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = (old, tmp);
    AccessList {
        #[cfg(target_os = "macos")]
        files: tmp.try_clone().ok().map(|new| (old, new)),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_int, c_void};
    use std::fs::File;
    use std::os::fd::AsRawFd;

    // <copyfile.h>
    const COPYFILE_ACL: u32 = 1 << 0;
    const COPYFILE_XATTR: u32 = 1 << 2;

    extern "C" {
        fn fcopyfile(from: c_int, to: c_int, state: *mut c_void, flags: u32) -> c_int;
        fn fremovexattr(fd: c_int, name: *const c_char, options: c_int) -> c_int;
    }

    fn copy(old: &File, new: &File, what: u32) {
        // SAFETY: both descriptors stay open for the call, and a null state
        // is allowed.
        unsafe {
            fcopyfile(old.as_raw_fd(), new.as_raw_fd(), std::ptr::null_mut(), what);
        }
    }

    pub fn copy_access_list(old: &File, new: &File) {
        copy(old, new, COPYFILE_ACL);
    }

    pub fn copy_attributes(old: &File, new: &File) {
        copy(old, new, COPYFILE_XATTR);
        // Describes the old content. TextEdit trusts it over the bytes, so it
        // would show garbage after a save in another encoding.
        // SAFETY: the descriptor stays open for the call, and the name is
        // NUL-terminated.
        unsafe {
            fremovexattr(new.as_raw_fd(), c"com.apple.TextEncoding".as_ptr(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::temp_path;

    #[test]
    fn a_missing_or_ordinary_file_is_writable() {
        let path = temp_path("filemeta-writable.txt");
        let _ = std::fs::remove_file(&path);
        assert!(ensure_writable(&path).is_ok());
        std::fs::write(&path, "x").unwrap();
        assert!(ensure_writable(&path).is_ok());
        assert_eq!(save_obstacle(path.to_string_lossy().into_owned()), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_read_only_file_is_refused_and_left_alone() {
        let path = temp_path("filemeta-read-only.txt");
        std::fs::write(&path, "original").unwrap();
        let writable = std::fs::metadata(&path).unwrap().permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).unwrap();

        assert_eq!(
            crate::resolve_write_destination(&path).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            save_obstacle(path.to_string_lossy().into_owned()),
            Some("readOnly")
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"original");

        std::fs::set_permissions(&path, writable).unwrap();
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn a_second_name_is_reported_until_a_save_separates_them() {
        let path = temp_path("filemeta-hard-link.txt");
        let other = temp_path("filemeta-hard-link-other.txt");
        let _ = std::fs::remove_file(&other);
        std::fs::write(&path, "old").unwrap();
        std::fs::hard_link(&path, &other).unwrap();
        let name = path.to_string_lossy().into_owned();
        assert_eq!(save_obstacle(name.clone()), Some("hardLink"));
        crate::atomic_write(&path, b"new").unwrap();
        assert_eq!(save_obstacle(name), None);
        assert_eq!(std::fs::read(&other).unwrap(), b"old");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&other);
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn a_save_keeps_the_creation_date() {
        let path = temp_path("filemeta-created.txt");
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, "old").unwrap();
        let created = std::fs::metadata(&path).unwrap().created().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        crate::atomic_write(&path, b"new").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(meta.created().unwrap(), created);
        assert!(meta.modified().unwrap() > created);
        let _ = std::fs::remove_file(&path);
    }

    /// Copied before the rename, this list made the save leave an
    /// undeletable temporary file behind.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_failed_save_of_an_undeletable_file_leaves_nothing_behind() {
        let dir = temp_path("filemeta-undeletable");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, "old").unwrap();
        let acl = |args: &[&str]| {
            let status = std::process::Command::new("/bin/chmod")
                .args(args)
                .arg(&path)
                .status();
            assert!(status.unwrap().success());
        };
        acl(&["+a", "everyone deny delete"]);

        assert!(crate::atomic_write(&path, b"new").is_err());

        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        acl(&["-N"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_save_keeps_tags_and_acls_but_not_the_encoding_hint() {
        use std::process::Command;
        let run = |program: &str, args: &[&str]| {
            let output = Command::new(program).args(args).output().unwrap();
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        let path = temp_path("filemeta-attributes.txt");
        std::fs::write(&path, "old").unwrap();
        let name = path.to_str().unwrap();
        run("/usr/bin/xattr", &["-w", "com.example.tag", "blue", name]);
        run(
            "/usr/bin/xattr",
            &["-w", "com.apple.TextEncoding", "utf-8;134217984", name],
        );
        run("/bin/chmod", &["+a", "everyone deny execute", name]);

        crate::atomic_write(&path, b"new").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let attributes = run("/usr/bin/xattr", &["-l", name]);
        assert!(attributes.contains("com.example.tag: blue"), "{attributes}");
        assert!(!attributes.contains("TextEncoding"), "{attributes}");
        let acl = run("/bin/ls", &["-le", name]);
        assert!(acl.contains("everyone deny execute"), "{acl}");
        let _ = std::fs::remove_file(&path);
    }
}
