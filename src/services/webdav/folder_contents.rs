//! Finding what changed on servers where a folder's ETag says nothing about
//! what lies deeper.
//!
//! Nextcloud and ownCloud change the ETag of every folder above a changed
//! file, so one request tells whether anything happened. Other servers (Apache,
//! nginx, most NAS systems) give a folder the modification time of its own
//! entry: it stays the same when a file in a nested folder is added, and even
//! when a file directly in it is overwritten. There the whole tree is listed at
//! every sync, and each folder gets a fingerprint of the files in it in place
//! of the server's ETag. The fingerprint is stored like an ETag, so files are
//! only looked at where a folder's contents differ from last time.

use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};

use super::{directory_commit::parent_dir, service::WebDAVScanResult};
use crate::{
    models::{source::CreateWebDAVDirectory, FileIngestionInfo},
    utils::hash::to_hex,
};

/// Replaces the ETag of every folder in a complete listing by the fingerprint
/// of the files directly in it.
pub(super) fn fingerprint_folders(scan: &mut WebDAVScanResult) {
    let mut contents: HashMap<&str, Vec<String>> = HashMap::new();
    for file in &scan.files {
        let state = format!("{}\n{}\n{}", file.relative_path, file.etag, file.size);
        let folder = contents.entry(parent_dir(&file.relative_path)).or_default();
        folder.push(state);
    }
    let fingerprint = |folder: &FileIngestionInfo| {
        let path = folder.relative_path.trim_end_matches('/');
        let mut files = contents.get(path).cloned().unwrap_or_default();
        files.sort_unstable();
        to_hex(&Sha256::digest(files.join("\n")))
    };
    for folder in scan.directories.iter_mut().chain(&mut scan.root) {
        folder.etag = fingerprint(folder);
    }
}

/// Drops the files of folders whose row is stored already. Returns whether
/// there is nothing left to do: no folder is new, changed or gone.
/// `known` holds the stored ETags by path without trailing slash.
pub(super) fn keep_changed(
    files: &mut Vec<FileIngestionInfo>,
    rows: &[CreateWebDAVDirectory],
    known: &HashMap<String, String>,
) -> bool {
    let unchanged: HashSet<&str> = rows
        .iter()
        .map(|row| (row.directory_path.trim_end_matches('/'), row))
        .filter(|(path, row)| known.get(*path) == Some(&row.directory_etag))
        .map(|(path, _)| path)
        .collect();
    files.retain(|file| !unchanged.contains(parent_dir(&file.relative_path)));
    unchanged.len() == rows.len() && unchanged.len() == known.len()
}
