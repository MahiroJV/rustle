//! rustle-fs — the local-disk backend for rustle-core's `FileSystem` trait.

use std::fs::{DirEntry, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rustle_core::{Entry, FileSystem, FsError, unique_name};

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

    fn copy(&self, src: &Path, dest_dir: &Path) -> Result<PathBuf, FsError> {
        if dest_dir.starts_with(src) {
            return Err(FsError::Other("can't copy a folder into itself".into()));
        }
        let name = src
            .file_name()
            .ok_or_else(|| FsError::Other("can't copy the root folder".into()))?;
        let target = unique_name(dest_dir, &name.to_string_lossy(), |p| p.exists());
        copy_recursive(src, &target).map_err(|e| map_err(e, src))?;
        Ok(target)
    }

    fn move_to(&self, src: &Path, dest_dir: &Path) -> Result<PathBuf, FsError> {
        if dest_dir.starts_with(src) {
            return Err(FsError::Other("can't move a folder into itself".into()));
        }

        if src.parent() == Some(dest_dir) {
            return Ok(src.to_path_buf());
        }

        let name = src
            .file_name()
            .ok_or_else(|| FsError::Other("can't move to root folder".into()))?;

        let target = unique_name(dest_dir, &name.to_string_lossy(), |p| p.exists());

        match std::fs::rename(src, &target) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::CrossesDevices => {
                copy_recursive(src, &target).map_err(|e| map_err(e, src))?;
                let is_dir = std::fs::symlink_metadata(src)
                    .map_err(|e| map_err(e, src))?
                    .is_dir();
                if is_dir {
                    std::fs::remove_dir_all(src).map_err(|e| map_err(e, src))?;
                } else {
                    std::fs::remove_file(src).map_err(|e| map_err(e, src))?;
                }
            }
            Err(e) => return Err(map_err(e, src)),
        }
        Ok(target)
    }
}

fn copy_recursive(src: &Path, dest: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(src)?.is_dir() {
        std::fs::create_dir(dest)?;
        for item in std::fs::read_dir(src)? {
            let item = item?;
            copy_recursive(&item.path(), &dest.join(item.file_name()))?;
        }
    } else {
        std::fs::copy(src, dest)?;
    }
    Ok(())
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

    #[test]
    fn paste_into_same_dir_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        let f = dir.path().join("f.txt");
        std::fs::write(&f, "hello").unwrap();

        let copy = fs.copy(&f, dir.path()).unwrap();
        assert_eq!(copy, dir.path().join("f (2).txt"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "hello");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "hello");
    }

    #[test]
    fn copy_folder_is_recursive() {
        let d = tempfile::tempdir().unwrap();
        let e = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        std::fs::create_dir_all(d.path().join("x/y")).unwrap();
        std::fs::write(d.path().join("x/y/z.txt"), "deep").unwrap();

        fs.copy(&d.path().join("x"), e.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(e.path().join("x/y/z.txt")).unwrap(),
            "deep"
        );
    }

    #[test]
    fn copy_into_itself_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        let x = d.path().join("x");
        std::fs::create_dir_all(x.join("sub")).unwrap();
        assert!(fs.copy(&x, &x.join("sub")).is_err());
    }

    #[test]
    fn move_into_own_child_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        let x = d.path().join("x");
        std::fs::create_dir_all(x.join("sub")).unwrap();
        assert!(fs.move_to(&x, &x.join("sub")).is_err());
        assert!(x.exists());
    }

    #[test]
    fn move_file_to_other_folder() {
        let d = tempfile::tempdir().unwrap();
        let fs = LocalFs;
        std::fs::write(d.path().join("a.txt"), "hi").unwrap();
        std::fs::create_dir(d.path().join("box")).unwrap();

        let new = fs
            .move_to(&d.path().join("a.txt"), &d.path().join("box"))
            .unwrap();
        assert_eq!(new, d.path().join("box/a.txt"));
        assert!(!d.path().join("a.txt").exists());
        assert_eq!(std::fs::read_to_string(new).unwrap(), "hi");
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_is_listed_as_file() {
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/no/such/file", d.path().join("broken")).unwrap();

        let entries = LocalFs.list(d.path()).unwrap();
        assert_eq!(entries.len(), 1);
        // ✍️ your line: check that entries[0] is NOT a folder
        assert!(!entries[0].is_dir);
    }

    #[cfg(unix)]
    #[test]
    fn list_unreadable_dir_is_permission_denied() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let locked = d.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

        let result = LocalFs.list(&locked);
        // ✍️ your line: check that result is Err(FsError::PermissionDenied(_))
        assert!(matches!(result, Err(FsError::PermissionDenied(_))));
    }
}
