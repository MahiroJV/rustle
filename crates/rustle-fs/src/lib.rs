//! rustle-fs — the local-disk backend for rustle-core's `FileSystem` trait.

use std::fs::{DirEntry, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rustle_core::{Entry, FileSystem, FsError};

pub mod places;
mod settings_store;
pub mod thumbs;
pub use settings_store::{load_settings, save_settings, settings_path};

#[derive(Debug, Default, Clone, Copy)]
pub struct LocalFs;

impl FileSystem for LocalFs {
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError> {
        let read = std::fs::read_dir(dir).map_err(|e| map_err(e, dir))?;

        let mut entries = Vec::new();
        for item in read.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            // metadata() follows symlinks, so a link to a folder counts as a folder.
            let meta = std::fs::metadata(item.path()).ok();
            entries.push(Entry {
                hidden: is_hidden(&name, &item),
                is_dir: meta.as_ref().is_some_and(Metadata::is_dir),
                size: meta.as_ref().map_or(0, Metadata::len),
                modified: meta.as_ref().and_then(|m| m.modified().ok()),
                path: item.path(),
                name,
            });
        }
        Ok(entries)
    }

    fn home(&self) -> PathBuf {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
    }

    fn open(&self, path: &Path) -> Result<(), FsError> {
        // Detached so closing rustle doesn't take the opened app with it.
        open::that_detached(path).map_err(|e| map_err(e, path))
    }

    fn create_dir(&self, parent: &Path, name: &str) -> Result<PathBuf, FsError> {
        check_name(name)?;
        let path = parent.join(name);
        if path.exists() {
            return Err(FsError::AlreadyExists(path));
        }
        std::fs::create_dir(&path).map_err(|e| map_err(e, &path))?;
        Ok(path)
    }

    fn rename(&self, path: &Path, new_name: &str) -> Result<PathBuf, FsError> {
        check_name(new_name)?;
        let parent = path
            .parent()
            .ok_or_else(|| FsError::Other("can't rename the root folder".into()))?;
        let target = parent.join(new_name);

        if target.exists() {
            return Err(FsError::AlreadyExists(target));
        }

        std::fs::rename(path, &target).map_err(|e| map_err(e, path))?;
        Ok(target)
    }

    fn trash(&self, path: &Path) -> Result<(), FsError> {
        trash::delete(path).map_err(|e| FsError::Other(e.to_string()))
    }
}

/// How many items are directly inside `dir` (not counting deeper levels).
/// Used for the "Items" column. Hidden items count too, like `ls -A`.
pub fn count_items(dir: &Path) -> Result<u64, FsError> {
    let read = std::fs::read_dir(dir).map_err(|e| map_err(e, dir))?;
    Ok(read.count() as u64)
}

/// Dot-files are hidden everywhere; on Windows the "hidden" attribute counts too.
fn is_hidden(name: &str, item: &DirEntry) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        if let Ok(meta) = item.metadata() {
            return meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0;
        }
    }
    #[cfg(not(windows))]
    let _ = item;
    false
}

fn map_err(e: std::io::Error, path: &Path) -> FsError {
    match e.kind() {
        ErrorKind::NotFound => FsError::NotFound(path.to_path_buf()),
        ErrorKind::PermissionDenied => FsError::PermissionDenied(path.to_path_buf()),
        _ => FsError::Other(e.to_string()),
    }
}

fn check_name(name: &str) -> Result<(), FsError> {
    if name.is_empty() || name.contains('/') {
        return Err(FsError::Other(format!("invalid name: {name:?}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_items_counts_direct_children_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "x").unwrap();
        std::fs::write(dir.path().join(".hidden"), "x").unwrap();
        std::fs::create_dir_all(dir.path().join("sub/deeper")).unwrap();
        assert_eq!(count_items(dir.path()).unwrap(), 3); // a.txt, .hidden, sub
    }

    #[test]
    fn count_items_of_missing_dir_is_an_error() {
        assert!(count_items(Path::new("/definitely/not/here")).is_err());
    }

    #[test]
    fn list_reports_modified_time() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f"), "x").unwrap();
        let entries = LocalFs.list(dir.path()).unwrap();
        assert!(entries[0].modified.is_some());
    }

    #[test]
    fn create_dir_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        let made = fs.create_dir(dir.path(), "New Folder").unwrap();
        assert!(made.is_dir());

        let entries = fs.list(dir.path()).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "New Folder");
        assert!(entries[0].is_dir);

        assert!(matches!(
            fs.create_dir(dir.path(), "New Folder"),
            Err(FsError::AlreadyExists(_))
        ));

        assert!(fs.create_dir(dir.path(), "").is_err());
        assert!(fs.create_dir(dir.path(), "a/b").is_err());
    }
    #[test]
    fn rename_rejects_existing_and_slash() {
        let dir = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        std::fs::write(dir.path().join("a.txt"), "x").unwrap();
        std::fs::write(dir.path().join("b.txt"), "y").unwrap();

        // Normal rename works.
        let new = fs.rename(&dir.path().join("a.txt"), "c.txt").unwrap();
        assert_eq!(new, dir.path().join("c.txt"));
        assert!(!dir.path().join("a.txt").exists());

        // Renaming onto an existing name is refused, nothing is lost.
        assert!(matches!(
            fs.rename(&new, "b.txt"),
            Err(FsError::AlreadyExists(_))
        ));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("b.txt")).unwrap(),
            "y"
        );

        // Bad names.
        assert!(fs.rename(&new, "x/y").is_err());
        assert!(fs.rename(&new, "").is_err());
    }

    #[test]
    fn trash_missing_file_is_an_error_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        assert!(fs.trash(&dir.path().join("nope.txt")).is_err());
    }
}
