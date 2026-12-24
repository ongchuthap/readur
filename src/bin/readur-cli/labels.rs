//! `readur-cli label`: labels suggested from those the user gave.

use anyhow::Result;
use clap::Subcommand;
use reqwest::Method;
use serde_json::{json, Value};

use super::Api;

#[derive(Subcommand)]
pub enum LabelCommand {
    /// Labels you would probably give a document, and why
    Suggest { id: String },
    /// Give a document a label, by label ID
    Accept { id: String, label: String },
    /// Say that a label does not belong on a document; it is never suggested for it again
    Refuse { id: String, label: String },
    /// What was learned from your labels, and how sure it is of each
    Status,
    /// Learn again now, in the background
    Learn,
    /// off, suggest, or apply to have new documents labelled when it is sure
    Mode {
        #[arg(value_parser = ["off", "suggest", "apply"])]
        mode: String,
    },
}

impl Api {
    pub async fn label(&self, command: LabelCommand) -> Result<Value> {
        const LEARNING: &str = "/api/labels/learning";
        const DOCUMENTS: &str = "/api/labels/documents";
        match command {
            LabelCommand::Suggest { id } => {
                self.get(&format!("{DOCUMENTS}/{id}/suggestions")).await
            }
            LabelCommand::Accept { id, label } => {
                self.post(&format!("{DOCUMENTS}/{id}/labels/{label}"), json!({}))
                    .await
            }
            LabelCommand::Refuse { id, label } => {
                self.delete(&format!("{DOCUMENTS}/{id}/suggestions/{label}"))
                    .await
            }
            LabelCommand::Status => self.get(LEARNING).await,
            LabelCommand::Learn => self.post(&format!("{LEARNING}/train"), json!({})).await,
            LabelCommand::Mode { mode } => {
                let request = self.request(Method::PUT, LEARNING);
                self.json(request.json(&json!({ "mode": mode }))).await
            }
        }
    }
}
