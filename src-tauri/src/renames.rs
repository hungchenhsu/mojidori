//! Finds an open file again after another program renamed it (issue #280).
//!
//! The watcher only learns that the old name is gone. Rename events can't be
//! paired reliably, and keeping the file open would block renames of its
//! folder on Windows (docs/rename-handle-probe.md). So the watcher remembers
//! which file a path stood for, and when the path is gone, the same folder
//! is searched for that file. One moved to another folder counts as removed.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The same for every name of one file, and different for any other file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Identity {
    volume: u64,
    index: u64,
    /// Some file systems use an index again as soon as it is free.
    created: SystemTime,
}

/// None for anything but a regular file, and where the file system doesn't
/// tell enough to be sure (network drives, older Linux ones). A symlink has
/// its own name, which says nothing about that of the file it leads to. And
/// if a file has several names (hard links), removing one looks the same as
/// renaming it to another.
pub(crate) fn identify(path: &Path) -> Option<Identity> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    // macOS reports 1970 for a missing date, and Windows 1601.
    let created = meta
        .created()
        .ok()
        .filter(|date| *date > SystemTime::UNIX_EPOCH)?;
    let (volume, index) = volume_and_index(path, &meta)?;
    (index != 0).then_some(Identity {
        volume,
        index,
        created,
    })
}

#[cfg(unix)]
fn volume_and_index(_: &Path, meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() <= 1).then(|| (meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn volume_and_index(path: &Path, _: &std::fs::Metadata) -> Option<(u64, u64)> {
    // Not the 128-bit id that the probe recommends: only ReFS needs it, and
    // there the creation date and the search for a single match remain.
    let info = crate::filemeta::windows::information(path)?;
    (info.links <= 1).then(|| (info.volume.into(), info.index))
}

#[cfg(not(any(unix, windows)))]
fn volume_and_index(_: &Path, _: &std::fs::Metadata) -> Option<(u64, u64)> {
    None
}

/// Names for an old version, whose place a new file is about to take, maybe
/// much later (`app.log.1`, `a.txt~`, `data.csv.prev`). Following a document
/// there would be wrong.
fn is_put_aside(old_name: &str, new_name: &str) -> bool {
    (new_name.starts_with('.') && !old_name.starts_with('.'))
        || new_name.starts_with(old_name)
        || new_name.rsplit_once('.').is_some_and(|(_, extension)| {
            ["bak", "old", "orig", "tmp"].contains(&extension.to_lowercase().as_str())
        })
}

/// Where the file that was at `path` is now, if `path` is gone and exactly
/// one name in the same folder leads to that file.
pub(crate) fn find(path: &Path, identity: Identity) -> Option<PathBuf> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return None,
    }
    let old_name = path.file_name()?.to_str()?;
    let mut found = None;
    for entry in std::fs::read_dir(path.parent()?).ok()?.flatten() {
        // Compared first because it is cheap, while the index means opening
        // the file on Windows.
        let same_date = entry
            .metadata()
            .is_ok_and(|meta| meta.created().is_ok_and(|date| date == identity.created));
        if !same_date || identify(&entry.path()) != Some(identity) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(entry.path());
    }
    let new_name = found.as_ref()?.file_name()?.to_str()?;
    if is_put_aside(old_name, new_name) {
        return None;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = crate::testutil::temp_path(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_a_renamed_file_among_others() {
        let dir = folder("renames-basic");
        let old = dir.join("a.txt");
        std::fs::write(&old, "same").unwrap();
        let identity = identify(&old).unwrap();
        // Looks the same, but is another file.
        std::fs::copy(&old, dir.join("a - Copy.txt")).unwrap();
        assert_eq!(find(&old, identity), None, "still there");

        let new = dir.join("測試 b.md");
        std::fs::rename(&old, &new).unwrap();
        std::fs::write(&new, "edited since").unwrap();
        assert_eq!(find(&old, identity), Some(new.clone()));

        std::fs::remove_file(&new).unwrap();
        assert_eq!(find(&old, identity), None, "deleted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn does_not_follow_into_another_folder_or_to_a_backup_name() {
        let dir = folder("renames-refused");
        let old = dir.join("a.txt");
        std::fs::write(&old, "x").unwrap();
        let identity = identify(&old).unwrap();
        for name in ["a.txt~", "a.txt.1", ".a.txt", "a.old", "a.BAK"] {
            let new = dir.join(name);
            std::fs::rename(&old, &new).unwrap();
            assert_eq!(find(&old, identity), None, "{name}");
            std::fs::rename(&new, &old).unwrap();
        }
        let sub = dir.join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::rename(&old, sub.join("a.txt")).unwrap();
        assert_eq!(find(&old, identity), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn two_names_for_the_file_are_ambiguous() {
        let dir = folder("renames-ambiguous");
        let old = dir.join("a.txt");
        std::fs::write(&old, "x").unwrap();
        let identity = identify(&old).unwrap();
        std::fs::hard_link(&old, dir.join("b.txt")).unwrap();
        std::fs::rename(&old, dir.join("c.txt")).unwrap();
        assert_eq!(find(&old, identity), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn a_file_with_two_names_has_no_identity() {
        let dir = folder("renames-hard-link");
        let path = dir.join("a.txt");
        std::fs::write(&path, "x").unwrap();
        std::fs::hard_link(&path, dir.join("b.txt")).unwrap();
        assert_eq!(identify(&path), None);
        std::fs::remove_file(dir.join("b.txt")).unwrap();
        assert!(identify(&path).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_file_without_a_creation_date_has_no_identity() {
        use std::os::macos::fs::FileTimesExt;
        let dir = folder("renames-no-date");
        let path = dir.join("a.txt");
        let file = std::fs::File::create(&path).unwrap();
        assert!(identify(&path).is_some());
        let times = std::fs::FileTimes::new().set_created(SystemTime::UNIX_EPOCH);
        file.set_times(times).unwrap();
        assert_eq!(identify(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_has_no_identity_of_its_own() {
        let dir = folder("renames-symlink");
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink(dir.join("a.txt"), &link).unwrap();
        assert_eq!(identify(&link), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
