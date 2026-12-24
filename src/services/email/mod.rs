//! Mailboxes as a source of documents: reading a mail server over IMAP and taking the
//! attachments out of its messages.

pub mod connection;
pub mod error;
pub mod filter;
mod folders;
pub mod mailbox;
pub mod message;
mod mime;
pub mod names;

use std::time::Duration;

use tracing::warn;

use crate::models::{EmailAfterImport, EmailConnectionTest, EmailSourceConfig};

pub use connection::TimeLimits;
pub use error::EmailError;
pub use mailbox::Mailbox;

/// Longest a connection test may take in all.
const TEST_LIMIT: Duration = Duration::from_secs(60);

/// Signs in, lists the folders and checks that those the source uses exist.
pub async fn test_connection(config: &EmailSourceConfig) -> EmailConnectionTest {
    let testing = tokio::time::timeout(TEST_LIMIT, folders_of(config));
    let folders = match testing.await.unwrap_or(Err(EmailError::Timeout)) {
        Ok(folders) => folders,
        Err(error) => {
            warn!("E-mail connection test failed: {error}");
            return EmailConnectionTest::failed(&error, Vec::new());
        }
    };
    match missing_folder(config, &folders) {
        Some(missing) => {
            EmailConnectionTest::failed(&EmailError::FolderMissing(missing.to_string()), folders)
        }
        None => EmailConnectionTest {
            success: true,
            message: format!("Connected. Folders in the mailbox: {}", folders.len()),
            code: None,
            folders,
        },
    }
}

async fn folders_of(config: &EmailSourceConfig) -> Result<Vec<String>, EmailError> {
    let mut mailbox = Mailbox::open(config, &config.password, TimeLimits::IMPATIENT).await?;
    let folders = mailbox.folders().await;
    mailbox.close().await;
    folders
}

fn missing_folder<'a>(config: &'a EmailSourceConfig, folders: &[String]) -> Option<&'a str> {
    let target = config
        .move_to_folder
        .as_ref()
        .filter(|_| config.after_import == EmailAfterImport::Move);
    let mut used = config.watch_folders.iter().chain(target);
    used.find(|folder| {
        // The name INBOX is the only one whose case does not matter.
        !folders.contains(folder)
            && !(folder.eq_ignore_ascii_case("INBOX")
                && folders.iter().any(|f| f.eq_ignore_ascii_case("INBOX")))
    })
    .map(String::as_str)
}

impl EmailConnectionTest {
    fn failed(error: &EmailError, folders: Vec<String>) -> Self {
        Self {
            success: false,
            message: error.to_string(),
            code: Some(error.code().to_string()),
            folders,
        }
    }
}
