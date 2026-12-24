//! `readur-cli trash`: deleted documents, which can be restored for a while.

use anyhow::Result;
use clap::Subcommand;
use serde_json::{json, Value};

use super::Api;

#[derive(Subcommand)]
pub enum TrashCommand {
    /// Deleted documents, last deleted first
    List {
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
        /// Everyone's trash; admins only
        #[arg(long)]
        all_users: bool,
    },
    /// Bring documents back as they were
    Restore {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Delete documents in the trash for good
    Purge {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Delete everything in the trash for good
    Empty {
        /// Everyone's trash; admins only
        #[arg(long)]
        all_users: bool,
    },
}

impl Api {
    pub async fn trash(&self, command: TrashCommand) -> Result<Value> {
        const PATH: &str = "/api/trash";
        match command {
            TrashCommand::List {
                limit,
                offset,
                all_users,
            } => {
                let uri = format!("{PATH}?limit={limit}&offset={offset}&all_users={all_users}");
                self.get(&uri).await
            }
            TrashCommand::Restore { ids } => {
                self.post(&format!("{PATH}/restore"), json!({ "ids": ids }))
                    .await
            }
            TrashCommand::Purge { ids } => {
                self.post(&format!("{PATH}/purge"), json!({ "ids": ids }))
                    .await
            }
            TrashCommand::Empty { all_users } => {
                self.delete(&format!("{PATH}?all_users={all_users}")).await
            }
        }
    }
}
