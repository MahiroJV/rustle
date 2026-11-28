use std::path::{Path, PathBuf};

pub fn unique_name(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }

    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };

    for n in 2.. {
        let candidate = dir.join(format!("{} ({}){}", stem, n, ext));
        if !exists(&candidate) {
            return candidate;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_names() {
        let taken = |p: &Path| {
            [
                "/d/report.txt",
                "/d/report (2).txt",
                "/d/.bashrc",
                "/d/a.tar.gz",
            ]
            .iter()
            .any(|t| Path::new(t) == p)
        };
        assert_eq!(
            unique_name(Path::new("/d"), "report.txt", taken),
            PathBuf::from("/d/report (3).txt")
        );
        assert_eq!(
            unique_name(Path::new("/d"), ".bashrc", taken),
            PathBuf::from("/d/.bashrc (2)")
        );
        assert_eq!(
            unique_name(Path::new("/d"), "a.tar.gz", taken),
            PathBuf::from("/d/a.tar (2).gz")
        );
        assert_eq!(
            unique_name(Path::new("/d"), "new.txt", taken),
            PathBuf::from("/d/new.txt")
        );
    }
}
