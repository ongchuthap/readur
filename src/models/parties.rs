//! People and organisations, what is known about them, and the documents they appear in.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::linking::LikelyRecord;
use super::party_accounts::{AccountDetails, AccountLogin, Login};
use crate::parties::catalogue::{FieldLabel, PartyKind};

/// Enough of a record to name it and open it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema, TS)]
#[ts(export)]
pub struct PartyRef {
    pub id: Uuid,
    pub kind: PartyKind,
    pub name: String,
}

/// A record in a list.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct PartySummary {
    pub id: Uuid,
    /// person or organization
    #[ts(as = "PartyKind")]
    pub kind: String,
    pub name: String,
    /// Job or kind of organisation, when known.
    pub description: Option<String>,
    /// The document holding the portrait or logo.
    pub photo_document_id: Option<Uuid>,
    pub birth_date: Option<String>,
    pub death_date: Option<String>,
    #[ts(type = "number")]
    pub document_count: i64,
    /// Facts found by analysis that nobody has checked.
    #[ts(type = "number")]
    pub proposed_count: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyPage {
    pub parties: Vec<PartySummary>,
    #[ts(type = "number")]
    pub total: i64,
}

/// One thing known about a party, when it held, and which document says so.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema)]
#[ts(export, optional_fields)]
#[serde(default, deny_unknown_fields)]
pub struct FactInput {
    /// A field key of the catalogue, e.g. "birth.date", "phone", "rel.father", "id.tax".
    pub field: String,
    /// Name of a custom field ("record.custom" only).
    pub label: Option<String>,
    /// The value itself: text, a number, an address, a date as written. For a relation, the
    /// position or capacity. For an account, its number or user name, a link to it, or the text of
    /// a payment code.
    pub value: Option<String>,
    /// The other person or organisation of a relation; who looks after an account.
    pub related_party_id: Option<Uuid>,
    /// When it began, happened or was issued, as precisely as known: "12/3/1948", "3/1948",
    /// "khoảng 1948", "29/1/2021 âm lịch".
    pub start: Option<String>,
    /// When it ended or expires.
    pub end: Option<String>,
    pub place: Option<String>,
    /// Number of the decision, certificate or policy.
    pub number: Option<String>,
    /// Who issued it.
    pub issuer: Option<String>,
    pub note: Option<String>,
    /// The document that says so.
    pub document_id: Option<Uuid>,
    /// Accounts only: the service, by its key or a name. It decides the field the account goes in.
    /// Read from the value when absent.
    pub service: Option<String>,
    /// Accounts only.
    pub details: Option<AccountDetails>,
    /// Accounts only: the recorded phone numbers and emails it is opened with. They replace those
    /// it had.
    pub logins: Option<Vec<Login>>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct FactDocument {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyFact {
    pub id: Uuid,
    /// The record it is about.
    pub party: PartyRef,
    pub field: String,
    pub label: Option<String>,
    pub value: String,
    pub related: Option<PartyRef>,
    /// The date as written, and the first and last day it can mean.
    pub start: Option<String>,
    pub start_min: Option<NaiveDate>,
    pub start_max: Option<NaiveDate>,
    pub end: Option<String>,
    pub end_min: Option<NaiveDate>,
    pub end_max: Option<NaiveDate>,
    pub place: Option<String>,
    pub number: Option<String>,
    pub issuer: Option<String>,
    pub note: Option<String>,
    pub document: Option<FactDocument>,
    /// The document's own words.
    pub quote: Option<String>,
    /// Accounts only: key of the service.
    pub service: Option<String>,
    /// Accounts only: the value without a link or words around it.
    pub identifier: Option<String>,
    /// Accounts only: a web address that opens the account.
    pub url: Option<String>,
    pub details: Option<AccountDetails>,
    /// The phone numbers and emails the account is opened with.
    pub logins: Vec<AccountLogin>,
    /// user, ai or import
    pub origin: String,
    /// accepted, proposed or rejected
    pub status: String,
    /// The value is secret and only its last characters are shown; ask with `reveal=true`.
    pub masked: bool,
    /// Something about the value that does not add up: id_length, id_birth_year, id_sex,
    /// tax_code (the check digit is wrong) or account_format (not what the service gives out).
    pub warning: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A relation recorded on another party, seen from this one.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct IncomingRelation {
    pub fact_id: Uuid,
    pub field: String,
    pub party: PartyRef,
    /// What the other party is to this one.
    pub label: FieldLabel,
    pub value: String,
    pub start: Option<String>,
    pub end: Option<String>,
}

/// What follows from a person's dates.
#[derive(Debug, Clone, Default, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Life {
    pub born: Option<String>,
    pub died: Option<String>,
    /// Age now, or at death; within a year when only the year of birth is known.
    pub age: Option<i32>,
    pub deceased: bool,
    /// Day and month of the death anniversary in the lunar calendar, e.g. "29/1".
    pub memorial_lunar: Option<String>,
    /// The next one in the solar calendar.
    pub next_memorial: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyRecord {
    pub id: Uuid,
    pub kind: PartyKind,
    pub name: String,
    pub life: Life,
    pub facts: Vec<PartyFact>,
    /// Relations recorded on other parties that point here.
    pub incoming: Vec<IncomingRelation>,
    /// How many more there are that the other party keeps hidden; `reveal=true` shows them.
    pub hidden_incoming: u32,
    /// Records merged into this one, which can be separated again.
    pub merged: Vec<PartyRef>,
    #[ts(type = "number")]
    pub document_count: i64,
    /// Whether the record is left out of the diagrams.
    pub off_diagram: bool,
    /// Whether the record is the user.
    pub is_self: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct CreateParty {
    pub kind: PartyKind,
    pub name: String,
    #[serde(default)]
    #[ts(as = "Option<Vec<FactInput>>")]
    pub facts: Vec<FactInput>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RenameParty {
    pub name: String,
}

/// The other record of a pair.
#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct OtherParty {
    pub party_id: Uuid,
}

/// A document of a party.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct PartyDocument {
    pub document_id: Uuid,
    pub name: String,
    pub document_type: Option<String>,
    pub summary: Option<String>,
    /// The date the document carries.
    pub document_date: Option<NaiveDate>,
    pub roles: Vec<String>,
    pub printed_name: Option<String>,
    /// `user` when someone linked them, `auto` when analysis did.
    pub origin: String,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyDocumentPage {
    pub documents: Vec<PartyDocument>,
    #[ts(type = "number")]
    pub total: i64,
}

/// A party of a document.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DocumentParty {
    pub party: PartyRef,
    pub roles: Vec<String>,
    /// The name as the document prints it, when it differs.
    pub printed_name: Option<String>,
    pub origin: String,
    pub reason: Option<String>,
}

/// Who a document concerns, and the names in it nobody has settled yet.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DocumentParties {
    pub parties: Vec<DocumentParty>,
    /// Records it mentions something of that is not theirs alone: a phone number without the name,
    /// an account two people share, a customer number of a home.
    pub suggested: Vec<DocumentParty>,
    pub unsettled: Vec<Mention>,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
#[serde(default)]
pub struct LinkParty {
    /// Role keys of the catalogue, e.g. ["issuer"]. Absent leaves the roles of an existing link.
    pub roles: Option<Vec<String>>,
}

/// A name found in documents that belongs to no record.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Mention {
    pub kind: PartyKind,
    pub name: String,
    #[ts(type = "number")]
    pub document_count: i64,
    /// Some of those documents, newest first.
    pub documents: Vec<FactDocument>,
    pub roles: Vec<String>,
    /// Numbers printed with the name.
    pub numbers: Vec<String>,
    /// Records it could be, likeliest first.
    pub candidates: Vec<PartyRef>,
    /// The tentative record it has until somebody decides, to show who it appears with.
    pub party_id: Option<Uuid>,
    /// What speaks for and against records of this name, where the papers say something.
    pub likely: Vec<LikelyRecord>,
}

/// Two records that may be the same party.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DuplicatePair {
    pub first: PartyRef,
    pub second: PartyRef,
    /// The name, phone, email or number they share.
    pub reason: String,
}

/// Everything waiting for a decision.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyReview {
    pub mentions: Vec<Mention>,
    #[ts(type = "number")]
    pub mention_total: i64,
    pub proposals: Vec<PartyFact>,
    #[ts(type = "number")]
    pub proposal_total: i64,
    pub duplicates: Vec<DuplicatePair>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema, TS, schemars::JsonSchema)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum MentionAction {
    /// It is the record `party_id`.
    Link,
    /// Make a record for it.
    Create,
    /// Never ask about this name again.
    Ignore,
}

/// What to do with a name found in documents. The decision also holds for later documents.
#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct SettleMention {
    pub kind: PartyKind,
    pub name: String,
    pub action: MentionAction,
    pub party_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct DecideFacts {
    pub fact_ids: Vec<Uuid>,
    /// Keep them on the record, or reject them for good.
    pub accept: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum DateKind {
    Birthday,
    /// Death anniversary, by the lunar calendar when the lunar day is known.
    Memorial,
    Anniversary,
    /// A paper, card or contract runs out.
    Expiry,
}

/// A day coming up.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct UpcomingDate {
    pub date: NaiveDate,
    pub kind: DateKind,
    pub party: PartyRef,
    pub fact_id: Uuid,
    pub field: String,
    /// Which birthday or anniversary it is.
    pub years: Option<i32>,
    /// The day in the lunar calendar, for a memorial kept by it.
    pub lunar: Option<String>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartyListQuery {
    pub kind: Option<PartyKind>,
    /// Any part of a name, or a whole phone number, ID or tax code. Accents do not matter.
    pub query: Option<String>,
    /// By name unless given.
    #[param(inline)]
    pub order: Option<PartyOrder>,
    /// Default 50, at most 200.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartyOrder {
    #[default]
    Name,
    /// Whoever is in the most documents and photos lately; one added 90 days ago counts half.
    Recent,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RevealQuery {
    /// Show secret values in full.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReviewQuery {
    /// Only people, or organisations.
    pub kind: Option<PartyKind>,
    /// Show secret values in full.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartyPageQuery {
    /// Default 50, at most 200.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DatesQuery {
    /// Only of people, or of organisations.
    pub kind: Option<PartyKind>,
    /// How many days ahead to look; default 60, at most 400.
    pub days: Option<u32>,
}

/// What an import did.
#[derive(Debug, Clone, Default, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct ImportOutcome {
    /// Records made.
    pub created: u32,
    /// Existing records recognised by a shared number, phone or email, or the same name.
    pub updated: u32,
    pub facts_added: u32,
    /// Entries left out, and why.
    pub skipped: Vec<String>,
}
