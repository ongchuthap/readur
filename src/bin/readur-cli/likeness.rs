//! `readur-cli duplicate`: papers that are, or may be, stored twice.

use anyhow::Result;
use clap::{Args, Subcommand};
use reqwest::Method;
use serde_json::{json, Value};

use super::Api;

#[derive(Args)]
pub struct Page {
    #[arg(long, default_value_t = 25)]
    limit: u32,
    #[arg(long, default_value_t = 0)]
    offset: u32,
}

#[derive(Subcommand)]
pub enum DuplicateCommand {
    /// Files with the same content
    List(Page),
    /// Pairs that may be one paper, such as a scan and the file it came from
    Near(Page),
    /// Say that two documents are one paper; both are kept
    Same { id: String, other: String },
    /// Say that two documents are two papers; they are not listed again
    Different { id: String, other: String },
}

impl Api {
    pub async fn duplicate(&self, command: DuplicateCommand) -> Result<Value> {
        const PATH: &str = "/api/documents/duplicates";
        let page = |path: &str, p: Page| format!("{path}?limit={}&offset={}", p.limit, p.offset);
        let near = format!("{PATH}/near");
        let (id, other, decision) = match command {
            DuplicateCommand::List(p) => return self.get(&page(PATH, p)).await,
            DuplicateCommand::Near(p) => return self.get(&page(&near, p)).await,
            DuplicateCommand::Same { id, other } => (id, other, "same"),
            DuplicateCommand::Different { id, other } => (id, other, "different"),
        };
        let body = json!({ "first_id": id, "second_id": other, "decision": decision });
        self.json(self.request(Method::PUT, &near).json(&body))
            .await
    }
}
