//! Whether one stored file is what was received.

use anyhow::Result;
use sha2::{Digest, Sha256};

use super::{Stopped, Watch};
use crate::services::file_service::FileService;
use crate::utils::hash::to_hex;

/// How much of a file is in memory at a time.
const PART: u64 = 4 * 1024 * 1024;

/// What is known of a file from when it was received.
#[derive(Debug, Clone, Default)]
pub struct Expected {
    pub size: i64,
    /// Documents of early versions have none; then only the size tells.
    pub sha256: Option<String>,
    /// Another content that someone said is fine.
    pub accepted: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileState {
    Good,
    Missing,
    Damaged {
        /// `None` when the file cannot be read.
        size: Option<u64>,
    },
}

/// Compares a stored file with what was received. `read` off compares only the size. An error
/// means that the storage gave no answer, which says nothing about the file.
pub async fn inspect(
    files: &FileService,
    file_path: &str,
    expected: &Expected,
    read: bool,
    watch: &Watch,
) -> Result<FileState> {
    let Some(size) = files.stored_size(file_path).await? else {
        return Ok(FileState::Missing);
    };
    let same_size = i64::try_from(size) == Ok(expected.size);
    let by_size = if same_size {
        FileState::Good
    } else {
        FileState::Damaged { size: Some(size) }
    };
    let (known, accepted) = (expected.sha256.is_some(), expected.accepted.is_some());
    if !accepted && !(known && same_size) {
        return Ok(by_size);
    }
    if !read {
        // An accepted file differs from what was received, so its size says nothing.
        return Ok(if accepted { FileState::Good } else { by_size });
    }
    let found = match sha256(files, file_path, size, watch).await {
        Ok(found) => found,
        Err(e) if files.is_remote(file_path) || e.is::<Stopped>() => return Err(e),
        Err(e) => {
            tracing::warn!("Cannot read {file_path}: {e:#}");
            return Ok(FileState::Damaged { size: None });
        }
    };
    let good = [&expected.sha256, &expected.accepted]
        .into_iter()
        .flatten()
        .any(|hash| *hash == found);
    Ok(if good {
        FileState::Good
    } else {
        FileState::Damaged { size: Some(size) }
    })
}

/// The SHA-256 of a stored file, read in parts.
pub async fn sha256(
    files: &FileService,
    file_path: &str,
    size: u64,
    watch: &Watch,
) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut offset = 0;
    while offset < size {
        let part = files.read_stored_range(file_path, offset, PART).await?;
        if part.is_empty() {
            break;
        }
        offset += part.len() as u64;
        watch.read(part.len() as u64);
        hasher = tokio::task::spawn_blocking(move || {
            hasher.update(&part);
            hasher
        })
        .await?;
        watch.go_on()?;
    }
    Ok(to_hex(&hasher.finalize()))
}
