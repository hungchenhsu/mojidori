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
    #[cfg(not(unix))]
    {
        let _ = target;
        false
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

/// Give `tmp`, which is about to replace `target`, what `target` has besides
/// its content and mode: creation date, and on macOS also extended
/// attributes (Finder tags and comments) and the access control list.
///
/// Best effort: some volumes support none of these, and that is no reason to
/// refuse a save.
pub(crate) fn carry_over(target: &Path, tmp: &File) {
    let Ok(old) = File::open(target) else { return };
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

    pub fn copy_attributes(old: &File, new: &File) {
        // SAFETY: both descriptors stay open for the calls, a null state is
        // allowed, and the name is NUL-terminated.
        unsafe {
            fcopyfile(
                old.as_raw_fd(),
                new.as_raw_fd(),
                std::ptr::null_mut(),
                COPYFILE_ACL | COPYFILE_XATTR,
            );
            // Describes the old content. TextEdit trusts it over the bytes,
            // so it would show garbage after a save in another encoding.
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

    #[cfg(unix)]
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
