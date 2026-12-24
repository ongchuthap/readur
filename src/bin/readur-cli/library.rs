//! `readur-cli check`: whether every stored file is there and undamaged.

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde_json::{json, Value};

use super::Api;

#[derive(Clone, Copy, ValueEnum)]
pub enum Kind {
    Missing,
    Damaged,
    LeftOver,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Missing => "missing",
            Kind::Damaged => "damaged",
            Kind::LeftOver => "left_over",
        }
    }
}

#[derive(Subcommand)]
pub enum CheckCommand {
    /// Check every stored file, in the background; admins only
    Start {
        /// Also read files kept in a bucket instead of only looking them up
        #[arg(long)]
        read_everything: bool,
    },
    /// The check that is running or the last one, and how much is wrong
    Status,
    /// Stop the check that is running; admins only
    Stop,
    /// What is wrong: missing and damaged files with their documents, and files left over
    Findings {
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Put a missing or damaged file back: the same file again
    Replace {
        /// ID of the finding
        id: String,
        file: std::path::PathBuf,
    },
    /// Take a file that was found damaged as it is
    Accept {
        /// ID of the finding
        id: String,
    },
    /// Delete files left over, by the IDs of their findings; admins only
    RemoveLeftOver {
        #[arg(required = true)]
        ids: Vec<String>,
    },
}

impl Api {
    pub async fn check(&self, command: CheckCommand) -> Result<Value> {
        const CHECK: &str = "/api/library/check";
        const FINDINGS: &str = "/api/library/findings";
        match command {
            CheckCommand::Start { read_everything } => {
                self.post(CHECK, json!({ "read_everything": read_everything }))
                    .await
            }
            CheckCommand::Status => self.get(CHECK).await,
            CheckCommand::Stop => self.delete(CHECK).await,
            CheckCommand::Findings {
                kind,
                limit,
                offset,
            } => {
                let kind = kind.map_or(String::new(), |kind| format!("&kind={}", kind.name()));
                self.get(&format!("{FINDINGS}?limit={limit}&offset={offset}{kind}"))
                    .await
            }
            CheckCommand::Replace { id, file } => {
                let data = tokio::fs::read(&file).await?;
                let part = reqwest::multipart::Part::bytes(data).file_name("file");
                let form = reqwest::multipart::Form::new().part("file", part);
                let path = format!("{FINDINGS}/{id}/file");
                self.json(self.request(reqwest::Method::POST, &path).multipart(form))
                    .await
            }
            CheckCommand::Accept { id } => {
                self.post(&format!("{FINDINGS}/{id}/accept"), json!({}))
                    .await
            }
            CheckCommand::RemoveLeftOver { ids } => {
                self.post("/api/library/left-over/remove", json!({ "ids": ids }))
                    .await
            }
        }
    }
}
