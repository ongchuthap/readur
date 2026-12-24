//! `readur-cli diagram`: who has to do with whom.

use anyhow::Result;
use clap::Subcommand;
use reqwest::Method;
use serde_json::{json, Value};

use super::Api;

/// IDs are those of records unless said otherwise.
#[derive(Subcommand)]
pub enum DiagramCommand {
    /// Who has to do with a record, the closest first
    Around {
        id: String,
        #[arg(long, default_value_t = 24)]
        limit: u32,
        /// Only family, work, other or papers; separated by commas
        #[arg(long)]
        types: Option<String>,
        /// Only what held in this year
        #[arg(long)]
        year: Option<i32>,
        /// Leave out what nobody confirmed
        #[arg(long)]
        confirmed: bool,
        /// Also those in just one paper with it
        #[arg(long)]
        once: bool,
        /// Show secret relations
        #[arg(long)]
        reveal: bool,
    },
    /// Who a document names and how they are linked, by document ID
    Document { document_id: String },
    /// A person's family in generations
    Family {
        id: String,
        #[arg(long, default_value_t = 2)]
        up: u32,
        #[arg(long, default_value_t = 2)]
        down: u32,
    },
    /// How two records are linked through others
    Connection {
        from: String,
        to: String,
        /// Look through what is left out: an ID, myself or everywhere; repeatable
        #[arg(long)]
        include: Vec<String>,
        /// Go by secret relations too
        #[arg(long)]
        reveal: bool,
    },
    /// What stands behind the link of two records
    Evidence {
        a: String,
        b: String,
        #[arg(long)]
        reveal: bool,
    },
    /// The archive in groups of those who have to do with each other
    Groups {
        /// The records of the group this one is in
        #[arg(long)]
        within: Option<String>,
    },
    /// The names in a document's text, by document ID
    Names { document_id: String },
    /// Where a record is named: comments, notes, documents
    Mentions { id: String },
    /// Say which record is your own; without an ID, show it
    Me {
        id: Option<String>,
        /// None is
        #[arg(long, conflicts_with = "id")]
        none: bool,
    },
    /// Leave a record out of every diagram
    Hide { id: String },
    /// Put it back
    Unhide { id: String },
    /// Whether names are read from documents, and how far it is
    Status,
    /// Read names from documents and link them
    On,
    /// Stop, and take away what was found and nobody confirmed
    Off,
}

impl Api {
    pub async fn diagram(&self, command: DiagramCommand) -> Result<Value> {
        let record = |id: &str, what: &str| format!("/api/parties/{id}/{what}");
        match command {
            DiagramCommand::Around {
                id,
                limit,
                types,
                year,
                confirmed,
                once,
                reveal,
            } => {
                let mut params = vec![
                    ("limit", limit.to_string()),
                    ("suggested", (!confirmed).to_string()),
                    ("once", once.to_string()),
                    ("reveal", reveal.to_string()),
                ];
                params.extend(types.map(|t| ("types", t)));
                params.extend(year.map(|y| ("at", y.to_string())));
                self.query(&record(&id, "around"), &params).await
            }
            DiagramCommand::Document { document_id } => {
                self.get(&format!("/api/parties/documents/{document_id}/around"))
                    .await
            }
            DiagramCommand::Family { id, up, down } => {
                let params = [("up", up.to_string()), ("down", down.to_string())];
                self.query(&record(&id, "family"), &params).await
            }
            DiagramCommand::Connection {
                from,
                to,
                include,
                reveal,
            } => {
                let params = [
                    ("from", from),
                    ("to", to),
                    ("include", include.join(",")),
                    ("reveal", reveal.to_string()),
                ];
                self.query("/api/parties/connection", &params).await
            }
            DiagramCommand::Evidence { a, b, reveal } => {
                let params = [("a", a), ("b", b), ("reveal", reveal.to_string())];
                self.query("/api/parties/evidence", &params).await
            }
            DiagramCommand::Groups { within } => {
                let params: Vec<_> = within.map(|id| ("within", id)).into_iter().collect();
                self.query("/api/parties/clusters", &params).await
            }
            DiagramCommand::Names { document_id } => {
                self.get(&format!("/api/parties/documents/{document_id}/names"))
                    .await
            }
            DiagramCommand::Mentions { id } => self.get(&record(&id, "mentions")).await,
            DiagramCommand::Me { id: None, none } if !none => self.get("/api/parties/self").await,
            DiagramCommand::Me { id, .. } => {
                self.put("/api/parties/self", json!({ "party_id": id }))
                    .await
            }
            DiagramCommand::Hide { id } => self.off_diagram(&id, true).await,
            DiagramCommand::Unhide { id } => self.off_diagram(&id, false).await,
            DiagramCommand::Status => self.get("/api/parties/linking").await,
            DiagramCommand::On => self.switch_linking(true).await,
            DiagramCommand::Off => self.switch_linking(false).await,
        }
    }

    async fn put(&self, path: &str, body: Value) -> Result<Value> {
        self.json(self.request(Method::PUT, path).json(&body)).await
    }

    async fn off_diagram(&self, id: &str, off: bool) -> Result<Value> {
        let path = format!("/api/parties/{id}/diagram");
        self.put(&path, json!({ "off_diagram": off })).await
    }

    async fn switch_linking(&self, enabled: bool) -> Result<Value> {
        self.put("/api/parties/linking", json!({ "enabled": enabled }))
            .await
    }
}
