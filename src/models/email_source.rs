//! The configuration of a source that reads a mailbox.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

/// How the connection to the mail server is protected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum EmailEncryption {
    /// Encrypted from the first byte, usually on port 993.
    #[default]
    Tls,
    /// Starts in the clear on port 143 and is encrypted before the password is sent.
    StartTls,
    /// Not encrypted: everybody on the way can read the password.
    None,
}

/// What happens in the mailbox to a message whose attachments were taken. No message is ever
/// deleted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum EmailAfterImport {
    #[default]
    Nothing,
    MarkRead,
    /// Moves it to `move_to_folder`.
    Move,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct EmailSourceConfig {
    /// The IMAP server, for example `imap.example.com`.
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub encryption: EmailEncryption,
    pub username: String,
    /// Kept encrypted, and never returned.
    pub password: String,
    /// The folders of the mailbox to read. Folders inside them are not read.
    #[serde(default = "default_folders")]
    pub watch_folders: Vec<String>,
    /// Only messages whose sender (name or address) contains one of these; empty for all.
    #[serde(default)]
    pub from_contains: Vec<String>,
    /// Only messages whose subject contains one of these; empty for all.
    #[serde(default)]
    pub subject_contains: Vec<String>,
    /// Names of files to take, such as `*.pdf`; empty for every type the library takes.
    #[serde(default)]
    pub file_patterns: Vec<String>,
    /// Names of files to leave out, even when `file_patterns` takes them.
    #[serde(default)]
    pub exclude_patterns: Vec<String>,
    /// How many days the first sync looks back; later syncs go on from there. 0 for the whole
    /// mailbox.
    #[serde(default = "default_max_age_days")]
    pub max_age_days: i32,
    /// Pictures smaller than this are left out.
    #[serde(default = "default_min_image_kb")]
    pub min_image_kb: i32,
    /// Also take the pictures shown inside the text of a message, such as logos.
    #[serde(default)]
    pub inline_images: bool,
    #[serde(default)]
    pub after_import: EmailAfterImport,
    /// The folder `after_import: "move"` moves messages to.
    #[serde(default)]
    pub move_to_folder: Option<String>,
    #[serde(default)]
    pub auto_sync: bool,
    #[serde(default = "default_sync_interval")]
    pub sync_interval_minutes: i32,
}

fn default_port() -> u16 {
    993
}

fn default_folders() -> Vec<String> {
    vec!["INBOX".to_string()]
}

fn default_max_age_days() -> i32 {
    30
}

fn default_min_image_kb() -> i32 {
    20
}

fn default_sync_interval() -> i32 {
    60
}

impl Default for EmailSourceConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: default_port(),
            encryption: EmailEncryption::default(),
            username: String::new(),
            password: String::new(),
            watch_folders: default_folders(),
            from_contains: Vec::new(),
            subject_contains: Vec::new(),
            file_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            max_age_days: default_max_age_days(),
            min_image_kb: default_min_image_kb(),
            inline_images: false,
            after_import: EmailAfterImport::default(),
            move_to_folder: None,
            auto_sync: false,
            sync_interval_minutes: default_sync_interval(),
        }
    }
}

impl std::fmt::Debug for EmailSourceConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmailSourceConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("encryption", &self.encryption)
            .field("username", &self.username)
            .field("password", &"***")
            .field("watch_folders", &self.watch_folders)
            .field("after_import", &self.after_import)
            .field("auto_sync", &self.auto_sync)
            .field("sync_interval_minutes", &self.sync_interval_minutes)
            .finish_non_exhaustive()
    }
}

/// The answer to a connection test of a mailbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct EmailConnectionTest {
    pub success: bool,
    pub message: String,
    /// Names the reason of a failure: `unreachable`, `address_not_allowed`, `timeout`,
    /// `certificate`, `tls`, `no_starttls`, `wrong_password`, `app_password`, `passwords_off`,
    /// `needs_encryption`, `folder_missing`, `dropped`, `unreadable` or `refused`.
    pub code: Option<String>,
    /// The folders of the mailbox, as far as the test got to them.
    pub folders: Vec<String>,
}
