//! Files in the upload directory that belong to no document.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use uuid::Uuid;

use super::Watch;

/// A younger file may belong to an upload that is still running.
const SETTLED: Duration = Duration::from_secs(24 * 60 * 60);
/// Folders of the upload directory that hold what belongs to documents. Others (`temp`,
/// `backups`, `map_tiles`) are not looked at.
const FOLDERS: [&str; 3] = ["documents", "thumbnails", "processed_images"];
/// More would be another application's folder rather than something left over.
const MOST: usize = 10_000;

/// The documents there are, in the library and in the trash, and the names of their files.
#[derive(Debug, Default)]
pub struct Owned {
    ids: HashSet<Uuid>,
    names: HashSet<String>,
    /// The names without the ending, which thumbnails are called after.
    stems: HashSet<String>,
}

impl Owned {
    pub fn new(ids: Vec<Uuid>, paths: Vec<String>) -> Self {
        let mut owned = Self {
            ids: ids.into_iter().collect(),
            ..Self::default()
        };
        for path in paths {
            let path = Path::new(&path);
            let part = |part: Option<&std::ffi::OsStr>| part.map(|p| p.to_string_lossy().into());
            owned.names.extend(part(path.file_name()));
            owned.stems.extend(part(path.file_stem()));
        }
        owned
    }

    fn has(&self, name: &str) -> bool {
        let id = name.get(..36).and_then(|id| Uuid::parse_str(id).ok());
        let pictured = name.strip_suffix("_thumb.jpg");
        id.is_some_and(|id| self.ids.contains(&id))
            || self.names.contains(name)
            || pictured.is_some_and(|stem| self.stems.contains(stem))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOver {
    /// Below the upload directory.
    pub path: String,
    pub size: u64,
}

fn is_settled(metadata: &std::fs::Metadata) -> bool {
    let age = metadata.modified().map(|at| at.elapsed());
    // A time in the future or none at all tells nothing: leave the file alone.
    matches!(age, Ok(Ok(age)) if age > SETTLED)
}

/// Looks through the upload directory without following symbolic links. Runs for a while: call it
/// where blocking is allowed.
pub fn find(root: &Path, owned: &Owned, watch: &Watch) -> Result<Vec<LeftOver>> {
    let mut found = Vec::new();
    // Before there were folders, files lay in the upload directory itself, called after an ID.
    for (path, metadata) in entries(root)? {
        let name = file_name(&path);
        let called_after_id = name.get(..36).is_some_and(|id| Uuid::parse_str(id).is_ok());
        if metadata.is_file() && called_after_id {
            note(&mut found, root, &path, &metadata, owned);
        }
    }
    let mut folders: Vec<PathBuf> = FOLDERS.iter().map(|folder| root.join(folder)).collect();
    while let Some(folder) = folders.pop() {
        let is_folder = std::fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir());
        if !is_folder {
            continue;
        }
        for (path, metadata) in entries(&folder)? {
            if metadata.is_dir() {
                folders.push(path);
            } else if metadata.is_file() {
                note(&mut found, root, &path, &metadata, owned);
            }
        }
        watch.go_on()?;
        std::thread::sleep(Duration::from_millis(1));
    }
    found.truncate(MOST);
    Ok(found)
}

fn entries(folder: &Path) -> Result<Vec<(PathBuf, std::fs::Metadata)>> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        // With documents in a bucket there may be no upload directory.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(e).with_context(|| format!("cannot look into {}", folder.display()))
        }
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry?.path();
        // A file can go while its folder is read.
        if let Ok(metadata) = std::fs::symlink_metadata(&path) {
            found.push((path, metadata));
        }
    }
    Ok(found)
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn note(
    found: &mut Vec<LeftOver>,
    root: &Path,
    path: &Path,
    metadata: &std::fs::Metadata,
    owned: &Owned,
) {
    let name = file_name(path);
    if name.starts_with('.') || owned.has(&name) || !is_settled(metadata) {
        return;
    }
    // A name that is not text could not be named again to delete the file.
    if let Some(path) = path.strip_prefix(root).ok().and_then(Path::to_str) {
        found.push(LeftOver {
            path: path.to_string(),
            size: metadata.len(),
        });
    }
}

/// Deletes a file that was found left over, if it still is.
pub fn remove(root: &Path, path: &str, owned: &Owned) -> Result<()> {
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        bail!("{path} is not a path below the upload directory");
    }
    let file = root.join(relative);
    let folder = file.parent().context("no folder")?.canonicalize();
    let folder = match folder {
        Ok(folder) => folder,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if !folder.starts_with(root.canonicalize()?) {
        bail!("{path} leads out of the upload directory");
    }
    let metadata = match std::fs::symlink_metadata(&file) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if !metadata.is_file() || !is_settled(&metadata) || owned.has(&file_name(&file)) {
        bail!("{path} is not left over any more");
    }
    std::fs::remove_file(&file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    fn write(root: &Path, path: &str, days_old: u64) {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let written = std::fs::File::create(&file).unwrap();
        let age = Duration::from_secs(days_old * 24 * 60 * 60 + 60);
        written.set_modified(SystemTime::now() - age).unwrap();
    }

    #[test]
    fn finds_only_old_files_without_a_document() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (live, gone) = (Uuid::new_v4(), Uuid::new_v4());
        let owned = Owned::new(vec![live], vec!["./uploads/legacy-name.pdf".into()]);
        let kept = [
            format!("documents/{live}.pdf"),
            format!("thumbnails/{live}_photo_large.jpg"),
            format!("processed_images/{live}_processed_17.png"),
            "documents/legacy-name.pdf".into(),
            "thumbnails/legacy-name_thumb.jpg".into(),
            "documents/.writing-abc".into(),
            format!("temp/{gone}.pdf"),
            "map_tiles/1/2/3.png".into(),
            "notes.txt".into(),
        ];
        let left = [
            format!("documents/2024/{gone}.pdf"),
            format!("thumbnails/{gone}_page.jpg"),
            format!("{gone}.pdf"),
        ];
        for path in kept.iter().chain(&left) {
            write(root, path, 1);
        }
        let new = format!("documents/{}.pdf", Uuid::new_v4());
        write(root, &new, 0);

        let mut found: Vec<String> = find(root, &owned, &Watch::default())
            .unwrap()
            .into_iter()
            .map(|file| file.path)
            .collect();
        found.sort();
        let mut expected = left.to_vec();
        expected.sort();
        assert_eq!(found, expected);

        for path in &left {
            remove(root, path, &owned).unwrap();
            remove(root, path, &owned).expect("already gone is as good");
        }
        assert!(remove(root, &kept[0], &owned).is_err());
        assert!(remove(root, &new, &owned).is_err());
        assert!(root.join(&kept[0]).exists() && root.join(&new).exists());
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_a_symbolic_link() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "precious.pdf", 5);
        let root = dir.path();
        write(root, "documents/a.txt", 5);
        std::os::unix::fs::symlink(outside.path(), root.join("documents/link")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("precious.pdf"),
            root.join("documents/file"),
        )
        .unwrap();
        let owned = Owned::default();
        let found = find(root, &owned, &Watch::default()).unwrap();
        assert_eq!(found.len(), 1);
        for path in [
            "documents/link/precious.pdf",
            "documents/file",
            "../x",
            "/etc/hostname",
        ] {
            assert!(remove(root, path, &owned).is_err(), "{path}");
        }
        assert!(outside.path().join("precious.pdf").exists());
    }
}
