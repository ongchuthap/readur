//! `readur-cli party`.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use reqwest::Method;
use serde_json::{json, Map, Value};

use super::{key_value, or_null, page_query, Api};

/// IDs are those of records unless said otherwise.
#[derive(Subcommand)]
pub enum PartyCommand {
    /// Find by part of a name, or a whole phone number, email, ID or tax code
    List {
        #[arg(default_value = "")]
        query: String,
        /// person or organization
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Everything known about one
    Show {
        id: String,
        /// Show secret values in full
        #[arg(long)]
        reveal: bool,
    },
    /// Documents that concern one
    Documents {
        id: String,
    },
    /// Every field that can be recorded, with its key
    Fields,
    /// Services an account can be with, by part of a name, with their keys
    Services {
        #[arg(default_value = "")]
        query: String,
    },
    /// Which service and account a link, payment code or line is; nothing is stored
    Recognise {
        text: String,
    },
    Create {
        /// person or organization
        kind: String,
        name: String,
        /// A fact as field=value, e.g. phone=0912345678; repeatable
        #[arg(long = "fact", value_parser = key_value)]
        facts: Vec<(String, String)>,
    },
    /// Rename; the old name is kept as another name
    Rename {
        id: String,
        name: String,
    },
    /// Delete a record with its facts; documents are kept
    Delete {
        id: String,
    },
    #[command(flatten)]
    Fact(FactCommand),
    /// Who a document concerns, by document ID
    Of {
        document_id: String,
    },
    /// Link a document to a record
    Link {
        document_id: String,
        id: String,
        /// issuer, signer, party_a...; repeatable
        #[arg(long = "role")]
        roles: Vec<String>,
    },
    Unlink {
        document_id: String,
        id: String,
    },
    /// Names without a record, proposed facts and look-alikes
    Review {
        #[arg(long)]
        reveal: bool,
    },
    /// Decide what a name found in documents stands for
    Settle {
        /// person or organization
        kind: String,
        name: String,
        /// It is this record; without it, a record is made
        #[arg(long)]
        party: Option<String>,
        /// Never ask about the name again
        #[arg(long, conflicts_with = "party")]
        ignore: bool,
    },
    /// Make OTHER part of ID; "separate OTHER" undoes it
    Merge {
        id: String,
        other: String,
    },
    Separate {
        id: String,
    },
    /// Remember that two look-alikes are different
    Distinct {
        id: String,
        other: String,
    },
    /// Birthdays, death anniversaries and expiring papers
    Dates {
        #[arg(long, default_value_t = 60)]
        days: u32,
    },
    /// Read an address book: vCard, CSV, or the contacts of a Telegram export
    Import {
        file: PathBuf,
    },
    /// Write the records as an address book to stdout
    Export {
        /// vcard or csv
        #[arg(long, default_value = "vcard")]
        format: String,
        /// Include secret fields
        #[arg(long)]
        reveal: bool,
    },
}

#[derive(Subcommand)]
pub enum FactCommand {
    /// Record a fact
    AddFact {
        id: String,
        /// Field key, e.g. birth.date
        field: String,
        #[command(flatten)]
        fact: FactArgs,
    },
    /// Change a fact, by fact ID; an empty value clears a member
    SetFact {
        fact_id: String,
        #[command(flatten)]
        fact: FactArgs,
    },
    /// Delete a fact, by fact ID
    RemoveFact { fact_id: String },
    /// The accounts that are opened with a phone number or email, by its fact ID
    Accounts {
        fact_id: String,
        /// Show hidden accounts too
        #[arg(long)]
        reveal: bool,
    },
    /// Record proposed facts, by fact ID
    Accept {
        #[arg(required = true)]
        fact_ids: Vec<String>,
    },
    /// Reject proposed facts for good, by fact ID
    Reject {
        #[arg(required = true)]
        fact_ids: Vec<String>,
    },
}

#[derive(Args)]
pub struct FactArgs {
    /// For an account: its number or user name, a link to it, or the text of a payment code
    #[arg(long)]
    value: Option<String>,
    /// ID of the other record of a relation, or of who looks after an account
    #[arg(long)]
    related: Option<String>,
    /// As precisely as known, day first: 12/3/1948, 3/1948, "29/1/2021 âm lịch"
    #[arg(long)]
    start: Option<String>,
    /// When it ended or expires
    #[arg(long)]
    end: Option<String>,
    #[arg(long)]
    place: Option<String>,
    #[arg(long)]
    number: Option<String>,
    #[arg(long)]
    issuer: Option<String>,
    #[arg(long)]
    note: Option<String>,
    /// ID of the document that says so
    #[arg(long)]
    document: Option<String>,
    /// Name of a custom field (record.custom)
    #[arg(long)]
    label: Option<String>,
    /// Service of an account, by its key or name
    #[arg(long)]
    service: Option<String>,
    /// More about an account as name=value, e.g. holder="NGUYEN VAN AN" or state=closed; repeatable
    #[arg(long = "detail", value_parser = key_value)]
    details: Vec<(String, String)>,
    /// What an account is opened with, as the fact ID of a phone or email=login, recovery or
    /// second_factor; repeatable. Replaces those it had
    #[arg(long = "login", value_parser = key_value)]
    logins: Vec<(String, String)>,
}

impl FactArgs {
    /// The members that were given.
    fn body(self) -> Map<String, Value> {
        let members = [
            ("value", self.value),
            ("related_party_id", self.related),
            ("start", self.start),
            ("end", self.end),
            ("place", self.place),
            ("number", self.number),
            ("issuer", self.issuer),
            ("note", self.note),
            ("document_id", self.document),
            ("label", self.label),
            ("service", self.service),
        ];
        let mut body: Map<String, Value> = members
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_string(), or_null(value?))))
            .collect();
        if !self.details.is_empty() {
            let details = self.details.into_iter();
            let details: Map<_, _> = details.map(|(key, value)| (key, or_null(value))).collect();
            body.insert("details".into(), details.into());
        }
        if !self.logins.is_empty() {
            let logins = self.logins.iter();
            let logins = logins.map(|(id, role)| json!({ "fact_id": id, "role": role }));
            body.insert("logins".into(), logins.collect());
        }
        body
    }
}

impl Api {
    pub async fn party(&self, command: PartyCommand) -> Result<Value> {
        let record = |id: &str| format!("/api/parties/{id}");
        match command {
            PartyCommand::List {
                query,
                kind,
                limit,
                offset,
            } => {
                let mut params = page_query(limit, offset, None);
                params.push(("query", query));
                params.extend(kind.map(|k| ("kind", k)));
                let request = self.request(Method::GET, "/api/parties").query(&params);
                self.json(request).await
            }
            PartyCommand::Show { id, reveal } => {
                self.get(&format!("{}?reveal={reveal}", record(&id))).await
            }
            PartyCommand::Documents { id } => {
                self.get(&format!("{}/documents?limit=200", record(&id)))
                    .await
            }
            PartyCommand::Fields => self.get("/api/parties/catalogue").await,
            PartyCommand::Services { query } => {
                let request = self.request(Method::GET, "/api/parties/services");
                self.json(request.query(&[("query", query)])).await
            }
            PartyCommand::Recognise { text } => {
                let body = json!({ "text": text });
                self.post("/api/parties/recognise", body).await
            }
            PartyCommand::Create { kind, name, facts } => {
                let facts: Vec<Value> = facts
                    .into_iter()
                    .map(|(field, value)| json!({ "field": field, "value": value }))
                    .collect();
                let body = json!({ "kind": kind, "name": name, "facts": facts });
                self.post("/api/parties", body).await
            }
            PartyCommand::Rename { id, name } => {
                self.patch(&record(&id), json!({ "name": name })).await
            }
            PartyCommand::Delete { id } => self.delete(&record(&id)).await,
            PartyCommand::Fact(command) => self.fact(command).await,
            PartyCommand::Of { document_id } => {
                self.get(&format!("/api/parties/documents/{document_id}"))
                    .await
            }
            PartyCommand::Link {
                document_id,
                id,
                roles,
            } => {
                let path = format!("/api/parties/documents/{document_id}/{id}");
                let roles = Some(roles).filter(|r| !r.is_empty());
                let request = self.request(Method::PUT, &path);
                self.json(request.json(&json!({ "roles": roles }))).await
            }
            PartyCommand::Unlink { document_id, id } => {
                self.delete(&format!("/api/parties/documents/{document_id}/{id}"))
                    .await
            }
            PartyCommand::Review { reveal } => {
                self.get(&format!("/api/parties/review?reveal={reveal}"))
                    .await
            }
            PartyCommand::Settle {
                kind,
                name,
                party,
                ignore,
            } => self.settle_name(kind, name, party, ignore).await,
            PartyCommand::Merge { id, other } => {
                let path = format!("{}/merge", record(&id));
                self.post(&path, json!({ "party_id": other })).await
            }
            PartyCommand::Separate { id } => {
                self.post(&format!("{}/separate", record(&id)), json!({}))
                    .await
            }
            PartyCommand::Distinct { id, other } => {
                let path = format!("{}/distinct", record(&id));
                self.post(&path, json!({ "party_id": other })).await
            }
            PartyCommand::Dates { days } => {
                self.get(&format!("/api/parties/dates?days={days}")).await
            }
            PartyCommand::Import { file } => self.import_parties(&file).await,
            PartyCommand::Export { format, reveal } => self.export_parties(format, reveal).await,
        }
    }

    async fn fact(&self, command: FactCommand) -> Result<Value> {
        match command {
            FactCommand::AddFact { id, field, fact } => {
                let mut body = fact.body();
                body.insert("field".into(), field.into());
                self.post(&format!("/api/parties/{id}/facts"), Value::Object(body))
                    .await
            }
            FactCommand::SetFact { fact_id, fact } => {
                let path = format!("/api/parties/facts/{fact_id}");
                self.patch(&path, Value::Object(fact.body())).await
            }
            FactCommand::RemoveFact { fact_id } => {
                self.delete(&format!("/api/parties/facts/{fact_id}")).await
            }
            FactCommand::Accounts { fact_id, reveal } => {
                let path = format!("/api/parties/facts/{fact_id}/accounts?reveal={reveal}");
                self.get(&path).await
            }
            FactCommand::Accept { fact_ids } => self.decide(fact_ids, true).await,
            FactCommand::Reject { fact_ids } => self.decide(fact_ids, false).await,
        }
    }

    async fn settle_name(
        &self,
        kind: String,
        name: String,
        party: Option<String>,
        ignore: bool,
    ) -> Result<Value> {
        let action = match (&party, ignore) {
            (Some(_), _) => "link",
            (None, true) => "ignore",
            (None, false) => "create",
        };
        let body = json!({ "kind": kind, "name": name, "action": action, "party_id": party });
        self.post("/api/parties/mentions", body).await
    }

    async fn import_parties(&self, file: &Path) -> Result<Value> {
        let text = tokio::fs::read_to_string(file)
            .await
            .context("the file cannot be read as UTF-8 text")?;
        let request = self.request(Method::POST, "/api/parties/import");
        self.json(request.body(text)).await
    }

    /// Writes the address book itself to standard output, not JSON.
    async fn export_parties(&self, format: String, reveal: bool) -> Result<Value> {
        let request = self.request(Method::GET, "/api/parties/export");
        let query = [("format", format), ("reveal", reveal.to_string())];
        let text = self.send(request.query(&query)).await?.text().await?;
        std::io::stdout().write_all(text.as_bytes())?;
        Ok(Value::Null)
    }

    async fn decide(&self, fact_ids: Vec<String>, accept: bool) -> Result<Value> {
        let body = json!({ "fact_ids": fact_ids, "accept": accept });
        self.post("/api/parties/facts/decide", body).await
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::super::{Cli, Command};
    use super::*;

    fn set_fact(arguments: &[&str]) -> Value {
        let start = ["readur-cli", "party", "set-fact", "1"];
        let cli = Cli::parse_from(start.iter().chain(arguments));
        let Command::Party(PartyCommand::Fact(FactCommand::SetFact { fact, .. })) = cli.command
        else {
            panic!("not set-fact")
        };
        Value::Object(fact.body())
    }

    #[test]
    fn a_fact_sends_only_what_was_given() {
        assert_eq!(
            set_fact(&["--end", "1/2/2027", "--note", ""]),
            json!({ "end": "1/2/2027", "note": null })
        );
    }

    #[test]
    fn an_account_has_details_and_logins() {
        assert_eq!(
            set_fact(&[
                "--service",
                "zalo",
                "--detail",
                "state=closed",
                "--detail",
                "holder=",
                "--login",
                "7=recovery",
            ]),
            json!({
                "service": "zalo",
                "details": { "state": "closed", "holder": null },
                "logins": [{ "fact_id": "7", "role": "recovery" }],
            })
        );
    }
}
