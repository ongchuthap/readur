//! Tools for people and organisations. They run the checks of `services/parties.rs`, as
//! `/api/parties` does.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use super::{accounts::account_parts, knowledge::failure};
use crate::{
    mcp::{format, ReadurMcp},
    models::{
        parties::{
            DocumentParties, FactInput, MentionAction, PartyFact, PartyListQuery, PartyRecord,
            PartyRef, PartyReview, SettleMention,
        },
        party_accounts::{AccountDetails, Login},
    },
    parties::catalogue::{self, PartyKind},
    services::parties as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FindPartiesParams {
    /// Any part of a name, or a whole phone number, email, ID or tax code. Accents do not matter.
    pub query: Option<String>,
    /// Only people, or only organisations.
    pub kind: Option<PartyKind>,
    /// Default 50, at most 200.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetPartyParams {
    /// ID of the person or organisation.
    pub id: Uuid,
    /// Show secret values (ID numbers, health, religion...) in full. Only when the task needs them.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartyFieldsParams {
    pub kind: PartyKind,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatePartyParams {
    pub kind: PartyKind,
    /// Full name, as papers print it, without titles.
    pub name: String,
    /// What is known already. get_party_fields lists the fields.
    #[serde(default)]
    pub facts: Vec<FactInput>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenamePartyParams {
    pub id: Uuid,
    pub name: String,
}

/// [`FactInput`] with the record it is about, spelled out because a flattened struct cannot
/// refuse unknown members.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddFactParams {
    /// ID of the person or organisation.
    pub party_id: Uuid,
    /// A field from get_party_fields, e.g. "birth.date", "phone", "rel.father", "id.tax".
    pub field: String,
    /// Name of a custom field ("record.custom" only).
    pub label: Option<String>,
    /// The value: text, number or address. For a relation, the position or capacity. For an
    /// account, its number or user name, a link to it, or the text of a payment code. Leave out for
    /// a date field and use start.
    pub value: Option<String>,
    /// ID of the other person or organisation of a relation, or of who looks after an account.
    pub related_party_id: Option<Uuid>,
    /// When it began, happened or was issued, as precisely as known, day first: "12/3/1948",
    /// "3/1948", "khoảng 1948", "29/1/2021 âm lịch".
    pub start: Option<String>,
    /// When it ended or expires.
    pub end: Option<String>,
    pub place: Option<String>,
    /// Number of the decision, certificate or policy.
    pub number: Option<String>,
    /// Who issued it.
    pub issuer: Option<String>,
    pub note: Option<String>,
    /// ID of the document that says so. Give it whenever there is one.
    pub document_id: Option<Uuid>,
    /// Accounts only: the service, by a key from find_account_services or a name. Read from the
    /// value when left out.
    pub service: Option<String>,
    /// Accounts only: more about it. Never a password, PIN, code or key.
    pub details: Option<AccountDetails>,
    /// Accounts only: the phone and email facts it is opened with.
    pub logins: Option<Vec<Login>>,
}

impl From<AddFactParams> for FactInput {
    fn from(f: AddFactParams) -> Self {
        Self {
            field: f.field,
            label: f.label,
            value: f.value,
            related_party_id: f.related_party_id,
            start: f.start,
            end: f.end,
            place: f.place,
            number: f.number,
            issuer: f.issuer,
            note: f.note,
            document_id: f.document_id,
            service: f.service,
            details: f.details,
            logins: f.logins,
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateFactParams {
    pub fact_id: Uuid,
    /// The members of the fact to change, e.g. {"end": "1/2/2027"}; null clears one.
    pub changes: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactIdParams {
    pub fact_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartyIdParams {
    pub id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartyDocumentsParams {
    /// ID of the person or organisation.
    pub id: Uuid,
    /// Default 50, at most 200.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentIdParams {
    pub document_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkPartyParams {
    pub document_id: Uuid,
    pub party_id: Uuid,
    /// What the party is to the document: issuer, signer, recipient, subject, party_a, party_b,
    /// buyer, seller, beneficiary, representative, witness, notary or mentioned.
    pub roles: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnlinkPartyParams {
    pub document_id: Uuid,
    pub party_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettleNameParams {
    pub kind: PartyKind,
    /// The name as review_parties gave it.
    pub name: String,
    /// link: it is the record party_id; create: make a record; ignore: never ask again.
    pub action: MentionAction,
    pub party_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecideFactsParams {
    pub fact_ids: Vec<Uuid>,
    /// true records them; false rejects them for good.
    pub accept: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PairParams {
    /// The record that stays.
    pub id: Uuid,
    /// The record that becomes part of it.
    pub other_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpcomingParams {
    /// person or organization; both by default.
    pub kind: Option<PartyKind>,
    /// How many days ahead to look; default 60, at most 400.
    pub days: Option<u32>,
}

fn named(p: &PartyRef) -> String {
    format!("{} (ID: {})", p.name, p.id)
}

pub(super) fn describe_fact(f: &PartyFact) -> String {
    let field =
        catalogue::field(f.party.kind, &f.field).map_or(f.field.as_str(), |x| x.en.as_str());
    let mut out = f.label.clone().unwrap_or_else(|| field.to_string());
    let mut parts = Vec::new();
    parts.extend(f.related.as_ref().map(named));
    parts.extend(Some(f.value.clone()).filter(|v| !v.is_empty()));
    parts.extend(account_parts(f));
    let span = [("", &f.start), ("until ", &f.end)];
    parts.extend(
        span.iter()
            .filter_map(|(at, v)| Some(format!("{at}{}", v.as_ref()?))),
    );
    let more = [
        ("at ", &f.place),
        ("no. ", &f.number),
        ("by ", &f.issuer),
        ("note: ", &f.note),
    ];
    parts.extend(
        more.iter()
            .filter_map(|(at, v)| Some(format!("{at}{}", v.as_ref()?))),
    );
    out.push_str(&format!(": {}", parts.join("; ")));
    if let Some(d) = &f.document {
        out.push_str(&format!(" [from {}, document {}]", d.name, d.id));
    }
    if let Some(warning) = &f.warning {
        out.push_str(&format!(" [check: {warning}]"));
    }
    out.push_str(&format!(" (field {}, fact ID: {})", f.field, f.id));
    out
}

fn describe(r: &PartyRecord) -> String {
    let mut out = format!("{} – {} (ID: {})", r.name, r.kind.as_str(), r.id);
    let life = &r.life;
    if let Some(age) = life.age {
        let when = if life.deceased { "died aged" } else { "age" };
        out.push_str(&format!("\n{when} {age}"));
    }
    if let (Some(lunar), Some(next)) = (&life.memorial_lunar, life.next_memorial) {
        out.push_str(&format!(
            "\nDeath anniversary: {lunar} of the lunar calendar, next on {next}"
        ));
    }
    out.push_str(&format!("\nIn {} documents", r.document_count));
    for (heading, status) in [("Known", "accepted"), ("Proposed, unchecked", "proposed")] {
        let facts: Vec<_> = r.facts.iter().filter(|f| f.status == status).collect();
        if !facts.is_empty() {
            out.push_str(&format!("\n\n{heading}:"));
        }
        for f in facts {
            out.push_str(&format!("\n- {}", describe_fact(f)));
        }
    }
    if !r.incoming.is_empty() || r.hidden_incoming > 0 {
        out.push_str("\n\nRecorded on others:");
    }
    for i in &r.incoming {
        out.push_str(&format!("\n- {}: {}", i.label.en, named(&i.party)));
    }
    if r.hidden_incoming > 0 {
        out.push_str(&format!("\n- {} more are hidden", r.hidden_incoming));
    }
    for m in &r.merged {
        out.push_str(&format!("\nIncludes the merged record {}", named(m)));
    }
    out
}

fn describe_document(d: &DocumentParties) -> String {
    let mut out = format!("{} people and organisations", d.parties.len());
    for p in &d.parties {
        let roles = if p.roles.is_empty() {
            "mentioned".to_string()
        } else {
            p.roles.join(", ")
        };
        out.push_str(&format!(
            "\n- {}, {}: {roles}",
            named(&p.party),
            p.party.kind.as_str()
        ));
    }
    for p in &d.suggested {
        let reason = p.reason.as_deref().unwrap_or_default();
        out.push_str(&format!(
            "\nPerhaps {}: it mentions {reason}",
            named(&p.party)
        ));
    }
    if !d.unsettled.is_empty() {
        let names: Vec<_> = d.unsettled.iter().map(|m| m.name.as_str()).collect();
        out.push_str(&format!("\nNames without a record: {}", names.join("; ")));
    }
    out
}

fn describe_review(r: &PartyReview) -> String {
    let mut out = format!("{} names without a record", r.mention_total);
    for m in &r.mentions {
        out.push_str(&format!(
            "\n- {} ({}), in {} documents",
            m.name,
            m.kind.as_str(),
            m.document_count
        ));
        if !m.candidates.is_empty() {
            let candidates: Vec<_> = m.candidates.iter().map(named).collect();
            out.push_str(&format!("; could be {}", candidates.join(" or ")));
        }
    }
    out.push_str(&format!("\n\n{} proposed facts", r.proposal_total));
    for f in &r.proposals {
        out.push_str(&format!("\n- {}: {}", named(&f.party), describe_fact(f)));
        if let Some(quote) = &f.quote {
            out.push_str(&format!("; the document says \"{quote}\""));
        }
    }
    out.push_str(&format!("\n\n{} look-alikes", r.duplicates.len()));
    for d in &r.duplicates {
        out.push_str(&format!(
            "\n- {} and {} share \"{}\"",
            named(&d.first),
            named(&d.second),
            d.reason
        ));
    }
    out
}

fn answer(
    record: Result<PartyRecord, crate::errors::ApiError>,
) -> Result<CallToolResult, McpError> {
    match record {
        Ok(r) => format::text_and_json(describe(&r), &r),
        Err(e) => failure(e),
    }
}

#[tool_router(router = parties_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Find people and organisations by any part of their name, or by phone number, email, ID number or tax code. Without a query, lists them all.",
        annotations(
            title = "Find People and Organisations",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn find_parties(
        &self,
        Parameters(p): Parameters<FindPartiesParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let query = PartyListQuery {
            order: None,
            kind: p.kind,
            query: p.query,
            limit: p.limit,
            offset: p.offset,
        };
        match service::list(&self.state, user.id, query).await {
            Ok(page) => {
                let mut out = format!("{} found", page.total);
                for p in &page.parties {
                    let about = p.description.as_ref().map(|d| format!(", {d}"));
                    out.push_str(&format!(
                        "\n- {} (ID: {}), {}{}, {} documents",
                        p.name,
                        p.id,
                        p.kind,
                        about.unwrap_or_default(),
                        p.document_count
                    ));
                }
                format::text_and_json(out, &page)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Everything known about a person or organisation: facts with their dates and source documents, relations, age, death anniversary. Secret values are masked unless reveal is true.",
        annotations(
            title = "Get Person or Organisation",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_party(
        &self,
        Parameters(p): Parameters<GetPartyParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::load(&self.state, user.id, p.id, p.reveal).await)
    }

    #[tool(
        description = "Every field that can be recorded about a person or an organisation, with its key and what it holds.",
        annotations(
            title = "Get Record Fields",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_party_fields(
        &self,
        Parameters(p): Parameters<PartyFieldsParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        Self::caller(&parts)?;
        let all = catalogue::catalogue();
        let mut out = String::new();
        for group in all.groups.iter().filter(|g| g.kind == p.kind) {
            out.push_str(&format!("{}\n", group.en));
            for f in all
                .fields
                .iter()
                .filter(|f| f.kind == p.kind && f.group == group.key)
            {
                let shape = format!("{:?}", f.shape).to_lowercase();
                let many = if f.many { ", several" } else { "" };
                out.push_str(&format!(
                    "- {}: {} / {} ({shape}{many})\n",
                    f.key, f.en, f.vi
                ));
            }
        }
        Ok(CallToolResult::success(vec![
            rmcp::model::ContentBlock::text(out),
        ]))
    }

    #[tool(
        description = "Make a record for a person or organisation, with any facts known. Look with find_parties first: one party has one record. Documents that print its ID number or tax code are linked to it.",
        annotations(
            title = "Create Person or Organisation",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_party(
        &self,
        Parameters(p): Parameters<CreatePartyParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::create(&self.state, user.id, p.kind, &p.name, p.facts).await)
    }

    #[tool(
        description = "Rename a person or organisation. The old name is kept as another name, so documents that print it are still recognised.",
        annotations(
            title = "Rename Person or Organisation",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn rename_party(
        &self,
        Parameters(p): Parameters<RenamePartyParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::rename(&self.state, user.id, p.id, &p.name).await)
    }

    #[tool(
        description = "Delete the record of a person or organisation with all its facts. Documents are kept.",
        annotations(
            title = "Delete Person or Organisation",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn delete_party(
        &self,
        Parameters(p): Parameters<PartyIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::delete(&self.state, user.id, p.id).await {
            Ok(()) => format::text_and_json(
                format!("Record {} deleted; its documents are kept.", p.id),
                &serde_json::json!({ "id": p.id, "deleted": true }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Record one fact about a person or organisation: a date, number, address, relation, job, event. Say when it held and which document states it. A relation needs recording on one side only.",
        annotations(
            title = "Add Fact",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_party_fact(
        &self,
        Parameters(p): Parameters<AddFactParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::add_fact(&self.state, user.id, p.party_id, p.into()).await)
    }

    #[tool(
        description = "Change a fact: correct it, or give an end date to what no longer holds instead of deleting it. A proposed fact that is changed counts as checked.",
        annotations(
            title = "Update Fact",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn update_party_fact(
        &self,
        Parameters(p): Parameters<UpdateFactParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::update_fact(&self.state, user.id, p.fact_id, p.changes).await)
    }

    #[tool(
        description = "Delete a fact that was recorded by mistake. For something that was true once, set its end with update_party_fact.",
        annotations(
            title = "Delete Fact",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn delete_party_fact(
        &self,
        Parameters(p): Parameters<FactIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::delete_fact(&self.state, user.id, p.fact_id).await {
            Ok(()) => format::text_and_json(
                format!("Fact {} deleted.", p.fact_id),
                &serde_json::json!({ "id": p.fact_id, "deleted": true }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Documents that concern a person or organisation, newest first by the date they carry, with the party's role in each.",
        annotations(
            title = "List Documents of a Party",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_party_documents(
        &self,
        Parameters(p): Parameters<PartyDocumentsParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::documents(&self.state, user.id, p.id, p.limit, p.offset).await {
            Ok(page) => {
                let mut out = format!("{} documents", page.total);
                for d in &page.documents {
                    let date = d.document_date.map(|d| format!(", {d}"));
                    let roles = if d.roles.is_empty() {
                        String::new()
                    } else {
                        format!(", as {}", d.roles.join(", "))
                    };
                    out.push_str(&format!(
                        "\n- {} (ID: {}){}{roles}",
                        d.name,
                        d.document_id,
                        date.unwrap_or_default()
                    ));
                }
                format::text_and_json(out, &page)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "The people and organisations a document concerns, with their roles, and the names in it that have no record yet.",
        annotations(
            title = "Get Document Parties",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_document_parties(
        &self,
        Parameters(p): Parameters<DocumentIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::of_document(&self.state, user.id, p.document_id).await {
            Ok(d) => format::text_and_json(describe_document(&d), &d),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Link a document to a person or organisation it concerns, or change the roles of the link.",
        annotations(
            title = "Link Document to Party",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn link_document_party(
        &self,
        Parameters(p): Parameters<LinkPartyParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::link(&self.state, user.id, p.document_id, p.party_id, p.roles).await {
            Ok(d) => format::text_and_json(describe_document(&d), &d),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Remove the link between a document and a person or organisation. Analysis will not make it again.",
        annotations(
            title = "Unlink Document from Party",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn unlink_document_party(
        &self,
        Parameters(p): Parameters<UnlinkPartyParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::unlink(&self.state, user.id, p.document_id, p.party_id).await {
            Ok(()) => format::text_and_json(
                "Unlinked.",
                &serde_json::json!({ "document_id": p.document_id, "party_id": p.party_id, "linked": false }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "What waits for a decision about people and organisations: names found in documents that have no record (settle_party_name), facts proposed by analysis with the document's words (decide_party_facts), and records that look alike (merge_parties, or mark_parties_distinct). Secret values are masked unless reveal is true.",
        annotations(
            title = "Review People and Organisations",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn review_parties(
        &self,
        Parameters(p): Parameters<ReviewParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::review(&self.state, user.id, p.kind, p.reveal).await {
            Ok(r) => format::text_and_json(describe_review(&r), &r),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Decide what a name found in documents stands for: an existing record, a new one, or nothing worth recording. Every document printing the name follows, later ones too.",
        annotations(
            title = "Settle a Name",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn settle_party_name(
        &self,
        Parameters(p): Parameters<SettleNameParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let decision = SettleMention {
            kind: p.kind,
            name: p.name,
            action: p.action,
            party_id: p.party_id,
        };
        match service::settle(&self.state, user.id, decision).await {
            Ok(Some(r)) => format::text_and_json(describe(&r), &r),
            Ok(None) => format::text_and_json("The name is ignored.", &serde_json::Value::Null),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Accept or reject facts proposed by analysis. An accepted fact replaces the current value of a field that holds one value; a rejected one is not proposed again.",
        annotations(
            title = "Decide Proposed Facts",
            read_only_hint = false,
            // It replaces what was there.
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn decide_party_facts(
        &self,
        Parameters(p): Parameters<DecideFactsParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::decide(&self.state, user.id, &p.fact_ids, p.accept).await {
            Ok(n) => {
                let done = if p.accept { "accepted" } else { "rejected" };
                format::text_and_json(format!("{n} {done}."), &serde_json::json!({ done: n }))
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Make two records of the same person or organisation one. Nothing is lost: separate_party undoes it.",
        annotations(
            title = "Merge Records",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn merge_parties(
        &self,
        Parameters(p): Parameters<PairParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::merge(&self.state, user.id, p.id, p.other_id).await)
    }

    #[tool(
        description = "Undo a merge: the record that was merged into another stands on its own again, with everything it had. get_party lists merged records.",
        annotations(
            title = "Separate Records",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn separate_party(
        &self,
        Parameters(p): Parameters<PartyIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        answer(service::separate(&self.state, user.id, p.id).await)
    }

    #[tool(
        description = "Remember that two records that look alike are different parties, so they are no longer offered for merging.",
        annotations(
            title = "Mark Records as Different",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn mark_parties_distinct(
        &self,
        Parameters(p): Parameters<PairParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::mark_distinct(&self.state, user.id, p.id, p.other_id).await {
            Ok(()) => format::text_and_json(
                "Remembered as different.",
                &serde_json::json!({ "id": p.id, "other_id": p.other_id, "distinct": true }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Birthdays, death anniversaries (giỗ, by the lunar calendar), other anniversaries and expiring papers in the coming days, soonest first.",
        annotations(
            title = "Upcoming Dates",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_upcoming_dates(
        &self,
        Parameters(p): Parameters<UpcomingParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::upcoming(&self.state, user.id, p.kind, p.days).await {
            Ok(dates) => {
                let mut out = format!("{} dates", dates.len());
                for d in &dates {
                    let kind = format!("{:?}", d.kind).to_lowercase();
                    let lunar = d.lunar.as_ref().map(|l| format!(", {l} lunar"));
                    out.push_str(&format!(
                        "\n- {}: {kind} of {} ({}{})",
                        d.date,
                        named(&d.party),
                        d.field,
                        lunar.unwrap_or_default()
                    ));
                }
                format::text_and_json(out, &serde_json::json!({ "dates": dates }))
            }
            Err(e) => failure(e),
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewParams {
    /// person or organization; both by default.
    pub kind: Option<PartyKind>,
    /// Show secret values in full.
    #[serde(default)]
    pub reveal: bool,
}
