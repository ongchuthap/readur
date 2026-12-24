//! `readur-cli rule`: what is done by itself to documents that match.

use anyhow::Result;
use clap::Subcommand;
use reqwest::Method;
use serde_json::{json, Value};

use super::search::Condition;
use super::Api;

#[derive(Subcommand)]
pub enum RuleCommand {
    /// Rules, each with how many documents it was applied to
    List,
    /// Do something to each document that matches, once
    Add {
        /// What to call it
        #[arg(value_name = "NAME")]
        title: String,
        #[command(flatten)]
        condition: Box<Condition>,
        /// Add this label, by ID; repeat for several
        #[arg(long)]
        add_label: Vec<String>,
        /// File in this group, by ID; repeat for several
        #[arg(long)]
        add_group: Vec<String>,
        /// Name the document, e.g. "{date} {type} {number} - {subject}"
        #[arg(long)]
        rename: Option<String>,
        /// Send a notification
        #[arg(long)]
        notify: bool,
        /// Also for documents added before
        #[arg(long)]
        existing: bool,
    },
    /// Switch a rule on
    On { id: String },
    /// Switch a rule off
    Off { id: String },
    /// Go through every document that matches now
    Run { id: String },
    /// Forget a rule; what it did stays
    Delete { id: String },
}

impl Api {
    pub async fn rule(&self, command: RuleCommand) -> Result<Value> {
        const PATH: &str = "/api/rules";
        let switch = |id: String, enabled: bool| async move {
            let request = self.request(Method::PUT, &format!("{PATH}/{id}"));
            self.json(request.json(&json!({ "enabled": enabled })))
                .await
        };
        match command {
            RuleCommand::List => self.get(PATH).await,
            RuleCommand::Add {
                title,
                condition,
                add_label,
                add_group,
                rename,
                notify,
                existing,
            } => {
                let rule = json!({
                    "name": title,
                    "query": condition.json(),
                    "actions": {
                        "label_ids": add_label,
                        "group_ids": add_group,
                        "rename": rename,
                        "notify": notify,
                    },
                    "existing": existing,
                });
                self.post(PATH, rule).await
            }
            RuleCommand::On { id } => switch(id, true).await,
            RuleCommand::Off { id } => switch(id, false).await,
            RuleCommand::Run { id } => self.post(&format!("{PATH}/{id}/run"), json!({})).await,
            RuleCommand::Delete { id } => self.delete(&format!("{PATH}/{id}")).await,
        }
    }
}
