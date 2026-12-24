//! `readur-cli search`, `list` and `filter`: finding documents by their words and by what they
//! are, now or again and again.

use anyhow::Result;
use clap::{Args, Subcommand};
use reqwest::Method;
use serde_json::{json, Value};

use super::Api;

type Params = Vec<(&'static str, String)>;

#[derive(Args)]
pub struct Page {
    /// Only documents in this group
    #[arg(long)]
    group: Option<String>,
    #[arg(long, default_value_t = 25)]
    limit: u32,
    #[arg(long, default_value_t = 0)]
    offset: u32,
}

/// What a paper says of itself.
#[derive(Args)]
pub struct Paper {
    /// Only this kind of paper, e.g. "Quyết định"; repeat for several
    #[arg(long = "type")]
    types: Vec<String>,
    /// Only documents issued by this person or organisation; repeat for several
    #[arg(long = "from")]
    issuers: Vec<String>,
    /// Only documents signed by this person; repeat for several
    #[arg(long = "signer")]
    signers: Vec<String>,
    /// Only documents whose number contains this, e.g. 1953/QĐ-TTg
    #[arg(long)]
    number: Option<String>,
    /// Only documents whose file name contains every one of these words
    #[arg(long)]
    name: Option<String>,
    /// Only documents that carry this date (YYYY-MM-DD) or a later one
    #[arg(long)]
    since: Option<String>,
    /// Only documents that carry this date (YYYY-MM-DD) or an earlier one
    #[arg(long)]
    until: Option<String>,
    /// Only documents with a deadline in the next this many days
    #[arg(long)]
    due_within: Option<u32>,
}

#[derive(Args)]
pub struct SearchArgs {
    /// Words to look for; may be left out when an option narrows the search
    #[arg(default_value = "")]
    query: String,
    /// simple, phrase, fuzzy or boolean
    #[arg(long, default_value = "simple")]
    mode: String,
    #[command(flatten)]
    paper: Paper,
    #[command(flatten)]
    page: Page,
}

/// Which documents a saved filter or a rule is about.
#[derive(Args)]
pub struct Condition {
    /// Words to look for
    #[arg(long, default_value = "")]
    text: String,
    #[command(flatten)]
    paper: Paper,
    /// Only documents in this group
    #[arg(long)]
    group: Option<String>,
    /// Only documents with this label, by ID; repeat for several
    #[arg(long = "label")]
    labels: Vec<String>,
    /// Only documents dated in the last this many days
    #[arg(long)]
    dated_within: Option<u32>,
    /// Only documents added in the last this many days
    #[arg(long)]
    added_within: Option<u32>,
}

impl Condition {
    pub fn json(self) -> Value {
        let mut filters = self.paper.json();
        filters["group_ids"] = json!(self.group.map(|g| [g]));
        filters["label_ids"] = json!((!self.labels.is_empty()).then_some(self.labels));
        filters["dated_within_days"] = json!(self.dated_within);
        filters["added_within_days"] = json!(self.added_within);
        json!({ "text": self.text, "filters": filters })
    }
}

#[derive(Subcommand)]
pub enum FilterCommand {
    /// Saved filters, each with how many documents match now
    List,
    /// The documents a saved filter finds now
    Open {
        id: String,
        #[arg(long, default_value_t = 25)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Keep a filter under a name
    Save {
        /// What to call it
        #[arg(value_name = "NAME")]
        title: String,
        #[command(flatten)]
        condition: Box<Condition>,
    },
    Rename {
        id: String,
        name: String,
    },
    /// Forget a saved filter; its documents are kept
    Delete {
        id: String,
    },
}

impl Api {
    pub async fn filter(&self, command: FilterCommand) -> Result<Value> {
        const PATH: &str = "/api/saved-filters";
        match command {
            FilterCommand::List => self.get(PATH).await,
            FilterCommand::Open { id, limit, offset } => {
                let uri = format!("{PATH}/{id}/documents?limit={limit}&offset={offset}");
                self.get(&uri).await
            }
            FilterCommand::Save { title, condition } => {
                let filter = json!({ "name": title, "query": condition.json() });
                self.post(PATH, filter).await
            }
            FilterCommand::Rename { id, name } => {
                let path = format!("{PATH}/{id}");
                self.json(
                    self.request(Method::PUT, &path)
                        .json(&json!({ "name": name })),
                )
                .await
            }
            FilterCommand::Delete { id } => self.delete(&format!("{PATH}/{id}")).await,
        }
    }
}

#[derive(Args)]
pub struct ListArgs {
    #[command(flatten)]
    paper: Paper,
    #[command(flatten)]
    page: Page,
}

impl Page {
    fn params(self) -> Params {
        super::page_query(self.limit, self.offset, self.group)
    }
}

impl Paper {
    /// As a saved filter holds it.
    fn json(self) -> Value {
        let list = |values: Vec<String>| (!values.is_empty()).then_some(values);
        json!({
            "document_types": list(self.types),
            "correspondents": list(self.issuers),
            "signers": list(self.signers),
            "document_number": self.number,
            "name": self.name,
            "dated_from": self.since,
            "dated_to": self.until,
            "due_within_days": self.due_within,
        })
    }

    fn params(self) -> Params {
        // Names contain commas, so the server splits these lists at bars.
        let list = |values: Vec<String>| (!values.is_empty()).then(|| values.join("|"));
        [
            ("document_types", list(self.types)),
            ("correspondents", list(self.issuers)),
            ("signers", list(self.signers)),
            ("document_number", self.number),
            ("name", self.name),
            ("dated_from", self.since),
            ("dated_to", self.until),
            ("due_within_days", self.due_within.map(|d| d.to_string())),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect()
    }
}

impl SearchArgs {
    pub fn params(self) -> Params {
        let mut params = self.page.params();
        params.extend(self.paper.params());
        params.extend([("query", self.query), ("search_mode", self.mode)]);
        params
    }
}

impl ListArgs {
    pub fn params(self) -> Params {
        let mut params = self.page.params();
        params.extend(self.paper.params());
        params
    }
}
