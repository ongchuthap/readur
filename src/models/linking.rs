//! Who has to do with whom, as the diagrams, the reader and the agents get it.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::parties::FactDocument;
use crate::linking::around::LinkGroup;
use crate::linking::score::Reason;
use crate::parties::catalogue::{FieldLabel, PartyKind};

/// A record on a diagram.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NetworkParty {
    pub id: Uuid,
    pub kind: PartyKind,
    pub name: String,
    /// Only a name found in documents; nobody confirmed who it is.
    pub tentative: bool,
}

/// How much a link says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LinkKind {
    /// The two are often seen together, more than chance would have it when `sure`.
    Together,
    /// A paper says so, and nobody confirmed it.
    Proposed,
    /// Entered or confirmed, or read by a rule that proved itself.
    Stated,
}

/// What two records have in common in the archive. Copies of a paper count once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Shared {
    pub papers: u32,
    /// Occasions on which photos of both were taken.
    pub photo_sessions: u32,
    /// The latest of them that has a date.
    pub last: Option<NaiveDate>,
    /// More for papers with few others in them.
    pub strength: f32,
    /// The same with what is three years older counting half.
    pub recent: f32,
    /// Too often for chance.
    pub sure: bool,
}

/// A relation, seen from one of the two.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NetworkRelation {
    /// To confirm or reject it with; none for the sides of a contract.
    pub fact_id: Option<Uuid>,
    /// A field of the catalogue, `signed` (the two sides of a contract) or `sold`.
    pub field: String,
    /// What the other one is.
    pub label: FieldLabel,
    /// The position or capacity.
    pub note: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub ended: bool,
    /// `stated` or `proposed`
    pub kind: LinkKind,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Neighbour {
    pub party: NetworkParty,
    pub group: LinkGroup,
    /// The strongest there is.
    pub kind: LinkKind,
    /// What it is to the one in the middle.
    pub relations: Vec<NetworkRelation>,
    pub shared: Shared,
}

/// A line between two records on a diagram.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NetworkLink {
    pub a: Uuid,
    pub b: Uuid,
    pub kind: LinkKind,
    /// What `b` is to `a`.
    pub relations: Vec<NetworkRelation>,
    pub shared: Shared,
}

/// How many of each kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct KindCounts {
    pub person: u32,
    pub organization: u32,
}

/// Everybody around one record.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Around {
    pub center: NetworkParty,
    /// In the order they are worth showing.
    pub nodes: Vec<Neighbour>,
    /// Lines among the nodes; those to the center are in the nodes.
    pub links: Vec<NetworkLink>,
    /// All neighbours that fit the filter, shown or not, by what links them.
    pub total: GroupCounts,
    /// Those of them not in `nodes`.
    pub hidden: KindCounts,
    /// Records in just one paper with it, counted in `total` only when asked for.
    pub once: u32,
    /// Secret relations left out.
    pub secret: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct GroupCounts {
    pub family: u32,
    pub work: u32,
    pub other: u32,
    pub papers: u32,
}

/// Everybody a document names, and the documents next to it.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DocumentAround {
    pub document: FactDocument,
    pub parties: Vec<PartyInDocument>,
    pub documents: Vec<LinkedDocument>,
    pub links: Vec<NetworkLink>,
    /// Records left out of the diagram.
    pub hidden: KindCounts,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct PartyInDocument {
    pub party: NetworkParty,
    pub roles: Vec<String>,
    /// In how many documents it is.
    pub documents: u32,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema, TS)]
#[ts(export)]
pub struct LinkedDocument {
    pub id: Uuid,
    pub name: String,
    pub date: Option<NaiveDate>,
    /// `user` when someone linked them, `auto` when they share names or a number.
    pub origin: String,
    pub reason: Option<String>,
}

/// Someone in a family.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Relative {
    pub party: NetworkParty,
    /// Dates of birth and death as recorded.
    pub born: Option<String>,
    pub died: Option<String>,
    pub female: Option<bool>,
    /// Close relatives of theirs that are not shown.
    pub more: u32,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Generation {
    /// 0 is that of the person asked about, -1 their parents'.
    pub row: i32,
    pub people: Vec<Relative>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Couple {
    pub a: Uuid,
    pub b: Uuid,
    pub kind: LinkKind,
    pub ended: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Parentage {
    /// One or two.
    pub parents: Vec<Uuid>,
    pub child: Uuid,
    pub kind: LinkKind,
}

/// A family in generations.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct FamilyTree {
    pub center: Uuid,
    pub rows: Vec<Generation>,
    pub couples: Vec<Couple>,
    pub parents: Vec<Parentage>,
}

/// A record on the way from one to another, and what links it to the one before.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct WayStep {
    pub party: NetworkParty,
    /// None for the first.
    pub link: Option<NetworkLink>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Way {
    pub steps: Vec<WayStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LeftOutWhy {
    /// The user's own record.
    Myself,
    /// In so many papers that it links everybody with everybody.
    Everywhere,
    /// The user keeps it off the diagrams.
    OffDiagram,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LeftOut {
    pub party: NetworkParty,
    pub why: LeftOutWhy,
}

/// How two records are linked.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Connection {
    /// The best first; empty when there is none within `max_steps`.
    pub ways: Vec<Way>,
    pub max_steps: u32,
    /// Records no way was looked for through; name them in `include` to have them in.
    pub left_out: Vec<LeftOut>,
}

/// A statement about two records, with the words it was read from.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct EvidenceFact {
    pub fact_id: Uuid,
    /// The record it is recorded with, and the other one.
    pub party: Uuid,
    pub related: Uuid,
    pub field: String,
    /// What `related` is to `party`.
    pub label: FieldLabel,
    pub note: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub kind: LinkKind,
    /// user, ai, import or rule
    pub origin: String,
    pub document: Option<FactDocument>,
    pub quote: Option<String>,
    /// Where the quote stands in the document's text, in UTF-16 units.
    pub quote_start: Option<i32>,
    pub quote_end: Option<i32>,
}

/// A document two records are both in.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema, TS)]
#[ts(export)]
pub struct EvidenceDocument {
    pub id: Uuid,
    pub name: String,
    pub date: Option<NaiveDate>,
    pub is_photo: bool,
    /// What each is to it.
    pub a_roles: Vec<String>,
    pub b_roles: Vec<String>,
}

/// Why two records are linked.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Evidence {
    pub a: NetworkParty,
    pub b: NetworkParty,
    pub shared: Shared,
    pub facts: Vec<EvidenceFact>,
    /// Newest first.
    pub documents: Vec<EvidenceDocument>,
    #[ts(type = "number")]
    pub document_total: i64,
    /// Secret relations left out.
    pub secret: u32,
}

/// People and organisations that have more to do with each other than with the rest.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Cluster {
    /// The id of its best linked record: ask for `within` with it.
    pub id: Uuid,
    pub top: Vec<NetworkParty>,
    pub size: u32,
    pub documents: u32,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct ClusterLink {
    pub a: Uuid,
    pub b: Uuid,
    /// How many of one are linked with one of the other.
    pub links: u32,
}

/// The whole archive at a glance, or one cluster of it.
#[derive(Debug, Clone, Default, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Clusters {
    pub clusters: Vec<Cluster>,
    pub links: Vec<ClusterLink>,
    /// The smaller ones not listed, and how many records are in them.
    pub small_clusters: u32,
    pub small_size: u32,
    /// Records linked with nobody.
    pub alone: u32,
    /// The records themselves: of the cluster asked for, or all when there are few.
    pub nodes: Vec<NetworkParty>,
    pub node_links: Vec<NetworkLink>,
    /// Records of the cluster not in `nodes`.
    pub hidden: u32,
    pub left_out: Vec<LeftOut>,
}

/// Where a name stands in the text, in UTF-16 units, as a string is counted in JavaScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct TextSpan {
    pub start: u32,
    pub end: u32,
}

/// A record a name could be.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LikelyRecord {
    pub party: NetworkParty,
    /// 0 to 1
    pub probability: f32,
    /// What speaks for and against it.
    pub reasons: Vec<Reason>,
}

/// A name in the text of a document.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NameInText {
    pub kind: PartyKind,
    pub name: String,
    /// Who it is; absent while undecided.
    pub party: Option<NetworkParty>,
    /// The record an undecided name has on the diagrams.
    pub tentative_id: Option<Uuid>,
    /// What decided it: `number`, `decided`, `name` or `likely`.
    pub settled_by: Option<String>,
    /// The likeliest records when undecided, and what spoke for the one it was given.
    pub likely: Vec<LikelyRecord>,
    pub spans: Vec<TextSpan>,
}

/// The names in a document's text.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NamesInText {
    pub names: Vec<NameInText>,
    /// The text is still to be read; ask again later.
    pub pending: bool,
}

/// Names written as `[[Name]]`.
#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct ResolveNames {
    pub names: Vec<String>,
}

/// What a name written as `[[Name]]` stands for.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct ResolvedName {
    pub name: String,
    /// The only record of this name.
    pub party: Option<NetworkParty>,
    /// The only document of this name, when no record has it.
    pub document: Option<FactDocument>,
    /// Several records have the name.
    pub candidates: Vec<NetworkParty>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MentionPlace {
    /// The text of a document.
    Text,
    Comment,
    /// A note on a document: its summary or a field of the user's own.
    DocumentNote,
    /// A note on another record.
    RecordNote,
}

/// A place that names a record.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct MentionedIn {
    pub place: MentionPlace,
    pub document: Option<FactDocument>,
    /// The record the note is on.
    pub party: Option<NetworkParty>,
    /// The words around the name.
    pub quote: Option<String>,
    pub date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Mentions {
    /// Notes and comments first, then documents, newest first.
    pub mentions: Vec<MentionedIn>,
    #[ts(type = "number")]
    pub document_total: i64,
}

/// Whether names are read and linked for the user, and how far it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LinkingState {
    pub enabled: bool,
    /// Documents still to be read.
    #[ts(type = "number")]
    pub pending: i64,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct SetLinking {
    pub enabled: bool,
}

/// Which record is the user's own.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct SelfParty {
    pub party: Option<NetworkParty>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct SetSelfParty {
    /// Null when none is.
    pub party_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct SetOffDiagram {
    pub off_diagram: bool,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(default)]
pub struct AroundQuery {
    /// Default 24, at most 40.
    pub limit: Option<usize>,
    /// Only these, separated by commas: family, work, other, papers.
    pub types: Option<String>,
    /// Only what held in this year.
    pub at: Option<i32>,
    /// Whether to show what papers say and nobody confirmed; default true.
    pub suggested: Option<bool>,
    /// Also those in just one paper with it.
    pub once: bool,
    /// Show secret relations.
    pub reveal: bool,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(default)]
pub struct FamilyQuery {
    /// Generations of ancestors; default 2, at most 3.
    pub up: Option<i32>,
    /// Generations of descendants; default 2, at most 3.
    pub down: Option<i32>,
    /// Whether to show what papers say and nobody confirmed; default true.
    pub suggested: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ConnectionQuery {
    pub from: Uuid,
    pub to: Uuid,
    /// Records to look through although they are left out, separated by commas: ids, `myself` or
    /// `everywhere`.
    pub include: Option<String>,
    /// Whether to go by what papers say and nobody confirmed; default true.
    pub suggested: Option<bool>,
    /// Go by secret relations too.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EvidenceQuery {
    pub a: Uuid,
    pub b: Uuid,
    /// Documents at a time; default 20, at most 100.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// Show secret relations.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(default)]
pub struct ClustersQuery {
    /// A cluster's id, or any record in it: its records and their links.
    pub within: Option<Uuid>,
    /// Records to keep although they are left out, separated by commas: ids, `myself` or
    /// `everywhere`.
    pub include: Option<String>,
    /// Whether to go by what papers say and nobody confirmed; default true.
    pub suggested: Option<bool>,
}
