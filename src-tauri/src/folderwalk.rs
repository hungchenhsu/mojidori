//! The folder walk shared by Find in Files, Replace in Files, and Batch
//! Conversion. The three used to have a copy each, and fixes to one didn't
//! always reach the others. What differs between them (size limit, extension
//! filter, file cap, stopping early) is the caller's `accept`.

use serde::Serialize;
use std::fs::Metadata;
use std::path::{Path, PathBuf};

/// Directory names never descended into, besides those starting with a dot.
const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "dist",
    "build",
];

/// Something in the folder that could not be read, reported instead of
/// silently skipped (issues #116, #130): results may be missing whatever
/// `path` contained. `path` is a directory that couldn't be listed, or one
/// entry; `message` is the OS error text or a reason.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScanError {
    pub path: String,
    pub message: String,
}

impl ScanError {
    pub fn new(path: &Path, message: impl ToString) -> Self {
        Self {
            path: path.to_string_lossy().into_owned(),
            message: message.to_string(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Walk {
    /// In the order the OS lists them, each folder's contents in place.
    pub files: Vec<PathBuf>,
    pub scan_errors: Vec<ScanError>,
}

/// Collect every regular file under `folder` that `accept` returns true for.
/// Symlinks are never followed; files with a leading dot are included. An
/// `Err` from `accept` ends the walk at once.
///
/// `folder` itself being unreadable is an `Err`: an empty result would look
/// like "nothing there". A subfolder or entry that can't be read is recorded
/// in [`Walk::scan_errors`] and the walk goes on.
pub fn collect_files(
    folder: &str,
    mut accept: impl FnMut(&Path, &Metadata) -> Result<bool, String>,
) -> Result<Walk, String> {
    std::fs::read_dir(folder).map_err(|e| format!("Cannot read folder {folder}: {e}"))?;
    let mut walk = Walk::default();
    visit(Path::new(folder), &mut accept, &mut walk)?;
    Ok(walk)
}

fn visit(
    dir: &Path,
    accept: &mut impl FnMut(&Path, &Metadata) -> Result<bool, String>,
    walk: &mut Walk,
) -> Result<(), String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            walk.scan_errors.push(ScanError::new(dir, e));
            return Ok(());
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                // No entry to name, only the directory being listed.
                walk.scan_errors.push(ScanError::new(dir, e));
                continue;
            }
        };
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                walk.scan_errors.push(ScanError::new(&path, e));
                continue;
            }
        };
        if path.is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_ref()) {
                visit(&path, accept, walk)?;
            }
        } else if meta.is_file() && accept(&path, &meta)? {
            walk.files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::temp_path;

    fn names(walk: &Walk) -> Vec<String> {
        let mut names: Vec<String> = walk
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn skips_dot_and_dependency_folders_but_keeps_dot_files() {
        let dir = temp_path("mojidori-walk-skip");
        for sub in ["src/deep", ".git", ".cache", "node_modules", "target"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            std::fs::write(dir.join(sub).join("inner.txt"), "x").unwrap();
        }
        std::fs::write(dir.join(".env"), "x").unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let walk = collect_files(&dir.to_string_lossy(), |_, _| Ok(true)).unwrap();
        assert_eq!(names(&walk), [".env", "a.txt", "inner.txt"]);
        assert!(walk.files.contains(&dir.join("src/deep/inner.txt")));
        assert!(walk.scan_errors.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_symlinks() {
        let dir = temp_path("mojidori-walk-links");
        let outside = temp_path("mojidori-walk-outside");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("linked-dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), dir.join("linked.txt")).unwrap();
        // A link to its own parent would otherwise recurse forever.
        std::os::unix::fs::symlink(&dir, dir.join("loop")).unwrap();
        let walk = collect_files(&dir.to_string_lossy(), |_, _| Ok(true)).unwrap();
        assert!(walk.files.is_empty(), "{:?}", walk.files);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn accept_filters_files_and_its_error_ends_the_walk() {
        let dir = temp_path("mojidori-walk-accept");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            std::fs::write(dir.join(format!("{i}.txt")), vec![b'x'; i]).unwrap();
        }
        let folder = dir.to_string_lossy();
        let walk = collect_files(&folder, |_, meta| Ok(meta.len() <= 2)).unwrap();
        assert_eq!(names(&walk), ["0.txt", "1.txt", "2.txt"]);

        let mut asked = 0;
        let err = collect_files(&folder, |_, _| {
            asked += 1;
            if asked == 3 {
                return Err("enough".into());
            }
            Ok(true)
        })
        .unwrap_err();
        assert_eq!((err.as_str(), asked), ("enough", 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_root_is_an_error() {
        let missing = temp_path("mojidori-walk-missing");
        let err = collect_files(&missing.to_string_lossy(), |_, _| Ok(true)).unwrap_err();
        assert!(err.contains("Cannot read folder"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_subfolder_is_recorded_and_the_rest_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_path("mojidori-walk-locked");
        let locked = dir.join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root ignores permissions, so there is nothing to see in that case.
        let readable_anyway = std::fs::read_dir(&locked).is_ok();
        let walk = collect_files(&dir.to_string_lossy(), |_, _| Ok(true)).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(names(&walk), ["a.txt"]);
        if !readable_anyway {
            assert_eq!(walk.scan_errors.len(), 1);
            assert_eq!(walk.scan_errors[0].path, locked.to_string_lossy());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
