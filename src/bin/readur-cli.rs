//! `readur-cli`: Readur from a shell or a script, over the REST API.
//!
//! It is a plain HTTP client with an API key, so it can do what the key's owner can do and
//! nothing more. Answers are JSON on stdout; failures go to stderr with exit code 1.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use reqwest::{multipart, Client, Method, RequestBuilder};
use serde_json::{json, Map, Value};

#[path = "readur-cli/photos.rs"]
mod photos;

#[derive(Parser)]
#[command(
    name = "readur-cli",
    version,
    about = "Work with a Readur server from the command line"
)]
struct Cli {
    /// Address of the server
    #[arg(
        long,
        env = "READUR_URL",
        default_value = "http://localhost:8000",
        global = true
    )]
    url: String,
    /// API key (Settings > API keys). Prefer the variable: arguments show up in process lists
    #[arg(long, env = "READUR_API_KEY", hide_env_values = true, global = true)]
    api_key: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Upload files; one that is already stored is recognised and not stored twice
    Upload {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// ID of a group to file them in
        #[arg(long)]
        group: Option<String>,
        /// OCR language, e.g. vie or eng; repeat for several
        #[arg(long = "language")]
        languages: Vec<String>,
    },
    /// Search names and contents; accents are optional ("hoa don" finds "hóa đơn")
    Search {
        #[arg(default_value = "")]
        query: String,
        /// simple, phrase, fuzzy or boolean
        #[arg(long, default_value = "simple")]
        mode: String,
        /// Only documents in this group
        #[arg(long)]
        group: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// List documents, newest first
    List {
        #[arg(long)]
        group: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Show a document's name, metadata, links and groups
    Show { id: String },
    /// Print a document's extracted text
    Text { id: String },
    /// Save the original file
    Download {
        id: String,
        /// Where to save it; "-" is stdout
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Rename a document or change its metadata
    Set(SetArgs),
    /// Delete a document for good, with all its shortcuts
    Delete { id: String },
    /// Analyse a document again, or every document never analysed
    Analyze {
        #[arg(required_unless_present = "all")]
        id: Option<String>,
        #[arg(long, conflicts_with = "id")]
        all: bool,
    },
    /// Link two documents
    Link {
        id: String,
        target: String,
        #[arg(long)]
        reason: Option<String>,
    },
    /// Remove a link, by link ID
    Unlink { link_id: String },
    /// Groups of shortcuts to documents
    #[command(subcommand)]
    Group(GroupCommand),
    /// People and organisations
    #[command(subcommand)]
    Party(PartyCommand),
    /// Photos and the people in them
    #[command(subcommand)]
    Photo(photos::PhotoCommand),
    /// Where photos were taken, and the addresses of people and organisations are
    #[command(subcommand)]
    Map(photos::MapCommand),
    /// List labels
    Labels,
    /// Export analysed documents with their corrections as JSON lines, for fine-tuning a model
    TrainingData,
    /// Call any endpoint: readur-cli api GET /api/settings
    Api {
        method: Method,
        path: String,
        /// JSON body
        #[arg(long)]
        data: Option<String>,
    },
}

#[derive(Args)]
struct SetArgs {
    id: String,
    /// New file name; the extension is kept
    #[arg(long)]
    name: Option<String>,
    /// An empty value clears this and the fields below
    #[arg(long)]
    summary: Option<String>,
    #[arg(long = "type")]
    document_type: Option<String>,
    #[arg(long)]
    correspondent: Option<String>,
    /// YYYY-MM-DD
    #[arg(long)]
    date: Option<String>,
    #[arg(long)]
    language: Option<String>,
    /// Custom metadata as key=value; an empty value removes the key; repeatable
    #[arg(long = "meta", value_parser = key_value)]
    meta: Vec<(String, String)>,
}

#[derive(Subcommand)]
enum GroupCommand {
    List,
    Create {
        name: String,
        /// ID of the parent group
        #[arg(long)]
        parent: Option<String>,
    },
    /// Rename or move a group
    Update {
        id: String,
        #[arg(long)]
        name: Option<String>,
        /// ID of the new parent group
        #[arg(long)]
        parent: Option<String>,
        /// Move to the top level
        #[arg(long, conflicts_with = "parent")]
        top_level: bool,
    },
    /// Delete a group; its documents are kept
    Delete {
        id: String,
    },
    /// Add shortcuts to documents
    Add {
        id: String,
        #[arg(required = true)]
        documents: Vec<String>,
    },
    /// Remove a shortcut; the document is kept
    Remove {
        id: String,
        document: String,
    },
}

/// IDs are those of records unless said otherwise.
#[derive(Subcommand)]
enum PartyCommand {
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
    RemoveFact {
        fact_id: String,
    },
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
    /// Read a vCard or CSV address book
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

#[derive(Args)]
struct FactArgs {
    #[arg(long)]
    value: Option<String>,
    /// ID of the other record of a relation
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
        ];
        members
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_string(), or_null(value?))))
            .collect()
    }
}

fn key_value(raw: &str) -> Result<(String, String), String> {
    match raw.split_once('=') {
        Some((key, value)) if !key.trim().is_empty() => Ok((key.trim().into(), value.into())),
        _ => Err("expected key=value".into()),
    }
}

/// `value`, or null when it is empty: how the API spells "clear this field".
fn or_null(value: String) -> Value {
    if value.is_empty() {
        Value::Null
    } else {
        Value::String(value)
    }
}

impl SetArgs {
    fn body(self) -> Value {
        let mut body = Map::new();
        if let Some(name) = self.name {
            body.insert("name".into(), name.into());
        }
        let fields = [
            ("summary", self.summary),
            ("document_type", self.document_type),
            ("correspondent", self.correspondent),
            ("document_date", self.date),
            ("language", self.language),
        ];
        for (field, value) in fields {
            if let Some(value) = value {
                body.insert(field.into(), or_null(value));
            }
        }
        if !self.meta.is_empty() {
            let meta = self
                .meta
                .into_iter()
                .map(|(k, v)| (k, or_null(v)))
                .collect();
            body.insert("custom_metadata".into(), Value::Object(meta));
        }
        Value::Object(body)
    }
}

struct Api {
    http: Client,
    url: String,
    key: String,
}

impl Api {
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}/{}", self.url, path.trim_start_matches('/'));
        self.http.request(method, url).bearer_auth(&self.key)
    }

    /// Sends the request; an error status becomes an error carrying the server's message.
    async fn send(&self, request: RequestBuilder) -> Result<reqwest::Response> {
        let response = request.send().await.context("cannot reach the server")?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let body = response.text().await.unwrap_or_default();
        let parsed: Option<Value> = serde_json::from_str(&body).ok();
        let message = parsed
            .as_ref()
            .and_then(|v| v.get("error").or(v.get("message")))
            .and_then(Value::as_str);
        bail!("{status}: {}", message.unwrap_or(body.trim()));
    }

    /// The JSON answer; null when the server had nothing to say.
    async fn json(&self, request: RequestBuilder) -> Result<Value> {
        let body = self.send(request).await?.text().await?;
        if body.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&body).or(Ok(Value::String(body)))
    }

    async fn get(&self, path: &str) -> Result<Value> {
        self.json(self.request(Method::GET, path)).await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        self.json(self.request(Method::POST, path).json(&body))
            .await
    }

    async fn delete(&self, path: &str) -> Result<Value> {
        self.json(self.request(Method::DELETE, path)).await
    }

    async fn upload(
        &self,
        file: &Path,
        group: Option<&str>,
        languages: &[String],
    ) -> Result<Value> {
        let data = tokio::fs::read(file).await?;
        let name = file
            .file_name()
            .context("not a file")?
            .to_string_lossy()
            .to_string();
        let mime = mime_guess::from_path(file).first_or_octet_stream();
        let part = multipart::Part::bytes(data)
            .file_name(name)
            .mime_str(mime.as_ref())?;
        let mut form = multipart::Form::new().part("file", part);
        for language in languages {
            form = form.text("ocr_languages", language.clone());
        }
        let uploaded = self
            .json(self.request(Method::POST, "/api/documents").multipart(form))
            .await?;
        if let Some(group) = group {
            let id = uploaded["id"]
                .as_str()
                .context("the server returned no document ID")?;
            self.post(
                &format!("/api/groups/{group}/documents"),
                json!({ "document_ids": [id] }),
            )
            .await
            .context("uploaded, but not filed in the group")?;
        }
        Ok(uploaded)
    }

    async fn group(&self, command: GroupCommand) -> Result<Value> {
        match command {
            GroupCommand::List => self.get("/api/groups").await,
            GroupCommand::Create { name, parent } => {
                self.post("/api/groups", json!({ "name": name, "parent_id": parent }))
                    .await
            }
            GroupCommand::Update {
                id,
                name,
                parent,
                top_level,
            } => {
                let mut body = Map::new();
                if let Some(name) = name {
                    body.insert("name".into(), name.into());
                }
                if parent.is_some() || top_level {
                    body.insert("parent_id".into(), json!(parent));
                }
                let path = format!("/api/groups/{id}");
                self.json(self.request(Method::PUT, &path).json(&body))
                    .await
            }
            GroupCommand::Delete { id } => self.delete(&format!("/api/groups/{id}")).await,
            GroupCommand::Add { id, documents } => {
                let body = json!({ "document_ids": documents });
                self.post(&format!("/api/groups/{id}/documents"), body)
                    .await
            }
            GroupCommand::Remove { id, document } => {
                self.delete(&format!("/api/groups/{id}/documents/{document}"))
                    .await
            }
        }
    }
}

impl Api {
    async fn party(&self, command: PartyCommand) -> Result<Value> {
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
            PartyCommand::AddFact { id, field, fact } => {
                let mut body = fact.body();
                body.insert("field".into(), field.into());
                self.post(&format!("{}/facts", record(&id)), Value::Object(body))
                    .await
            }
            PartyCommand::SetFact { fact_id, fact } => {
                let path = format!("/api/parties/facts/{fact_id}");
                self.patch(&path, Value::Object(fact.body())).await
            }
            PartyCommand::RemoveFact { fact_id } => {
                self.delete(&format!("/api/parties/facts/{fact_id}")).await
            }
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
            PartyCommand::Accept { fact_ids } => self.decide(fact_ids, true).await,
            PartyCommand::Reject { fact_ids } => self.decide(fact_ids, false).await,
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

    /// Writes what is at `path` to a file, or to standard output for "-".
    async fn save(&self, path: &str, output: &Path) -> Result<Value> {
        let answer = self.send(self.request(Method::GET, path)).await?;
        let data = answer.bytes().await?;
        if output == Path::new("-") {
            std::io::stdout().write_all(&data)?;
        } else {
            tokio::fs::write(output, &data).await?;
        }
        Ok(Value::Null)
    }

    async fn patch(&self, path: &str, body: Value) -> Result<Value> {
        self.json(self.request(Method::PATCH, path).json(&body))
            .await
    }
}

/// Uploads every file, going on past failures; fails at the end if any did.
async fn upload_all(
    api: &Api,
    files: &[PathBuf],
    group: Option<&str>,
    languages: &[String],
) -> Result<Value> {
    let mut uploaded = Vec::new();
    let mut failed = 0;
    for file in files {
        match api.upload(file, group, languages).await {
            Ok(answer) => uploaded.push(answer),
            Err(e) => {
                failed += 1;
                eprintln!("{}: {e:#}", file.display());
            }
        }
    }
    if failed > 0 {
        print_json(&Value::Array(uploaded))?;
        bail!("{failed} of {} files failed", files.len());
    }
    Ok(Value::Array(uploaded))
}

async fn training_data(api: &Api) -> Result<()> {
    const PAGE: usize = 100;
    let mut out = std::io::stdout().lock();
    for offset in (0..).step_by(PAGE) {
        let page = api
            .get(&format!(
                "/api/knowledge/training-data?limit={PAGE}&offset={offset}"
            ))
            .await?;
        let examples = page.as_array().context("unexpected answer")?;
        for example in examples {
            writeln!(out, "{example}")?;
        }
        if examples.len() < PAGE {
            break;
        }
    }
    Ok(())
}

fn page_query(limit: u32, offset: u32, group: Option<String>) -> Vec<(&'static str, String)> {
    let mut query = vec![("limit", limit.to_string()), ("offset", offset.to_string())];
    query.extend(group.map(|g| ("group_ids", g)));
    query
}

async fn run(api: &Api, command: Command) -> Result<Value> {
    let document = |id: &str| format!("/api/knowledge/documents/{id}");
    match command {
        Command::Upload {
            files,
            group,
            languages,
        } => upload_all(api, &files, group.as_deref(), &languages).await,
        Command::Search {
            query,
            mode,
            group,
            limit,
            offset,
        } => {
            let mut params = page_query(limit, offset, group);
            params.extend([("query", query), ("search_mode", mode)]);
            api.json(
                api.request(Method::GET, "/api/search/enhanced")
                    .query(&params),
            )
            .await
        }
        Command::List {
            group,
            limit,
            offset,
        } => {
            let params = page_query(limit, offset, group);
            api.json(api.request(Method::GET, "/api/documents").query(&params))
                .await
        }
        Command::Show { id } => api.get(&document(&id)).await,
        Command::Text { id } => {
            let ocr = api.get(&format!("/api/documents/{id}/ocr")).await?;
            println!("{}", ocr["ocr_text"].as_str().unwrap_or_default());
            Ok(Value::Null)
        }
        Command::Download { id, output } => {
            let path = format!("/api/documents/{id}/download");
            api.save(&path, &output).await
        }
        Command::Set(args) => {
            let path = document(&args.id);
            api.json(api.request(Method::PATCH, &path).json(&args.body()))
                .await
        }
        Command::Delete { id } => api.delete(&format!("/api/documents/{id}")).await,
        Command::Analyze { id: Some(id), .. } => {
            api.post(&format!("{}/analyze", document(&id)), json!({}))
                .await
        }
        Command::Analyze { id: None, .. } => api.post("/api/knowledge/analyze", json!({})).await,
        Command::Link { id, target, reason } => {
            let body = json!({ "target_id": target, "reason": reason });
            api.post(&format!("{}/links", document(&id)), body).await
        }
        Command::Unlink { link_id } => api.delete(&format!("/api/knowledge/links/{link_id}")).await,
        Command::Group(command) => api.group(command).await,
        Command::Party(command) => api.party(command).await,
        Command::Photo(command) => api.photo(command).await,
        Command::Map(command) => api.map(command).await,
        Command::Labels => api.get("/api/labels?include_counts=true").await,
        Command::TrainingData => training_data(api).await.map(|()| Value::Null),
        Command::Api { method, path, data } => {
            let mut request = api.request(method, &path);
            if let Some(data) = data {
                let body: Value = serde_json::from_str(&data).context("--data is not JSON")?;
                request = request.json(&body);
            }
            api.json(request).await
        }
    }
}

fn print_json(value: &Value) -> Result<()> {
    if !value.is_null() {
        writeln!(
            std::io::stdout(),
            "{}",
            serde_json::to_string_pretty(value)?
        )?;
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let Some(key) = cli.api_key.filter(|k| !k.is_empty()) else {
        bail!("set READUR_API_KEY to an API key from Settings > API keys");
    };
    let api = Api {
        http: Client::new(),
        url: cli.url.trim_end_matches('/').to_string(),
        key,
    };
    let answer = run(&api, cli.command).await?;
    print_json(&answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn set_sends_only_what_was_given_and_clears_empty_values() {
        let cli = Cli::parse_from([
            "readur-cli",
            "set",
            "1",
            "--name",
            "Hóa đơn",
            "--summary",
            "",
            "--meta",
            "project=nhà mới",
            "--meta",
            "old=",
        ]);
        let Command::Set(args) = cli.command else {
            panic!("not set")
        };
        assert_eq!(
            args.body(),
            json!({ "name": "Hóa đơn", "summary": null,
                    "custom_metadata": { "project": "nhà mới", "old": null } })
        );
    }

    #[test]
    fn a_fact_sends_only_what_was_given() {
        let cli = Cli::parse_from([
            "readur-cli",
            "party",
            "set-fact",
            "1",
            "--end",
            "1/2/2027",
            "--note",
            "",
        ]);
        let Command::Party(PartyCommand::SetFact { fact, .. }) = cli.command else {
            panic!("not set-fact")
        };
        assert_eq!(
            Value::Object(fact.body()),
            json!({ "end": "1/2/2027", "note": null })
        );
    }

    #[test]
    fn metadata_needs_a_key() {
        assert!(key_value("=x").is_err());
        assert!(key_value("novalue").is_err());
        assert_eq!(key_value("a=b=c").unwrap(), ("a".into(), "b=c".into()));
    }
}
