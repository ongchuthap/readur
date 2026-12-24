//! Tools for who has to do with whom. They run the checks of `services/linking`, as
//! `/api/parties` does.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use super::knowledge::failure;
use crate::{
    errors::ApiError,
    mcp::{format, ReadurMcp},
    models::linking::{
        Around, AroundQuery, Connection, ConnectionQuery, DocumentAround, Evidence, EvidenceQuery,
        FamilyQuery, FamilyTree, LinkKind, NamesInText, NetworkLink, NetworkParty, NetworkRelation,
        Shared,
    },
    services::linking as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartyLinksParams {
    /// ID of the person or organisation. Give this or document_id.
    pub party_id: Option<Uuid>,
    /// ID of a document, for those it names and how they are linked.
    pub document_id: Option<Uuid>,
    /// Default 24, at most 40.
    pub limit: Option<usize>,
    /// Only what held in this year.
    pub year: Option<i32>,
    /// Show secret relations (religion, insurance...). Only when the task needs them.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartyFamilyParams {
    /// ID of the person.
    pub id: Uuid,
    /// Generations of ancestors; default 2, at most 3.
    pub up: Option<i32>,
    /// Generations of descendants; default 2, at most 3.
    pub down: Option<i32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartyConnectionParams {
    pub from_id: Uuid,
    pub to_id: Uuid,
    /// Records to look through although they are left out: IDs, "myself" (the user's own record)
    /// or "everywhere" (those in very many documents).
    #[serde(default)]
    pub include: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkEvidenceParams {
    pub party_id: Uuid,
    pub other_id: Uuid,
    /// Documents at a time; default 20, at most 100.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// Show secret relations. Only when the task needs them.
    #[serde(default)]
    pub reveal: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamesInDocumentParams {
    pub document_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OwnRecordParams {
    /// ID of the user's own record; leave out for none.
    pub party_id: Option<Uuid>,
}

fn named(p: &NetworkParty) -> String {
    let unsure = if p.tentative {
        ", only a name in documents"
    } else {
        ""
    };
    format!("{} (ID: {}{unsure})", p.name, p.id)
}

fn describe_relation(r: &NetworkRelation) -> String {
    let mut out = r.label.en.clone();
    if let Some(note) = &r.note {
        out.push_str(&format!(" ({note})"));
    }
    if let Some(start) = &r.start {
        out.push_str(&format!(" from {start}"));
    }
    match &r.end {
        Some(end) => out.push_str(&format!(" until {end}")),
        None if r.ended => out.push_str(", ended"),
        None => {}
    }
    if r.kind == LinkKind::Proposed {
        out.push_str(", unchecked");
    }
    if let Some(id) = r.fact_id {
        out.push_str(&format!(" [fact ID: {id}]"));
    }
    out
}

fn describe_shared(shared: &Shared) -> Option<String> {
    let several = |n: u32, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut parts = Vec::new();
    if shared.papers > 0 {
        parts.push(format!("in {} together", several(shared.papers, "paper")));
    }
    if shared.photo_sessions > 0 {
        let occasions = several(shared.photo_sessions, "occasion");
        parts.push(format!("photographed together on {occasions}"));
    }
    let last = shared.last.map(|day| format!(", last on {day}"));
    (!parts.is_empty()).then(|| parts.join(", ") + &last.unwrap_or_default())
}

fn describe_link(relations: &[NetworkRelation], shared: &Shared) -> String {
    let relations = relations.iter().map(describe_relation);
    relations
        .chain(describe_shared(shared))
        .collect::<Vec<_>>()
        .join("; ")
}

fn describe_links(links: &[NetworkLink], among: &[&NetworkParty]) -> String {
    let name = |id: Uuid| {
        let party = among.iter().find(|p| p.id == id);
        party.map_or_else(|| id.to_string(), |p| p.name.clone())
    };
    let mut out = String::new();
    for link in links.iter().filter(|l| !l.relations.is_empty()) {
        let link_text = describe_link(&link.relations, &link.shared);
        out.push_str(&format!(
            "\n- {} to {}: {link_text}",
            name(link.b),
            name(link.a)
        ));
    }
    if out.is_empty() {
        return out;
    }
    format!("\n\nAmong themselves:{out}")
}

fn describe_around(a: &Around) -> String {
    let mut out = format!("Linked with {}:", named(&a.center));
    for n in &a.nodes {
        let link = describe_link(&n.relations, &n.shared);
        out.push_str(&format!("\n- {}: {link}", named(&n.party)));
    }
    if a.nodes.is_empty() {
        out.push_str(" nobody");
    }
    let hidden = a.hidden.person + a.hidden.organization;
    if hidden > 0 {
        out.push_str(&format!("\n{hidden} more; raise limit"));
    }
    if a.once > 0 {
        out.push_str(&format!("\n{} more are in just one paper with it", a.once));
    }
    if a.secret > 0 {
        out.push_str(&format!("\n{} secret relations left out", a.secret));
    }
    let parties: Vec<&NetworkParty> = a.nodes.iter().map(|n| &n.party).collect();
    out + &describe_links(&a.links, &parties)
}

fn describe_document(d: &DocumentAround) -> String {
    let mut out = format!("{} (ID: {}) names:", d.document.name, d.document.id);
    for p in &d.parties {
        let roles = if p.roles.is_empty() {
            String::new()
        } else {
            format!(" as {}", p.roles.join(", "))
        };
        out.push_str(&format!(
            "\n- {}{roles}, in {} documents",
            named(&p.party),
            p.documents
        ));
    }
    if d.parties.is_empty() {
        out.push_str(" nobody");
    }
    for other in &d.documents {
        let reason = other.reason.as_ref().map(|r| format!(": {r}"));
        out.push_str(&format!(
            "\nLinked with {} (ID: {}){}",
            other.name,
            other.id,
            reason.unwrap_or_default()
        ));
    }
    let parties: Vec<&NetworkParty> = d.parties.iter().map(|p| &p.party).collect();
    out + &describe_links(&d.links, &parties)
}

fn describe_family(tree: &FamilyTree) -> String {
    let everyone = || tree.rows.iter().flat_map(|row| &row.people);
    let name = |id: Uuid| {
        let person = everyone().find(|p| p.party.id == id);
        person.map_or_else(|| id.to_string(), |p| p.party.name.clone())
    };
    let unchecked = |kind| {
        if kind == LinkKind::Proposed {
            " (unchecked)"
        } else {
            ""
        }
    };
    let mut out = String::new();
    for row in &tree.rows {
        out.push_str(&format!("Generation {}\n", row.row));
        for person in &row.people {
            let life = [("born", &person.born), ("died", &person.died)];
            let life: String = life
                .iter()
                .filter_map(|(what, day)| Some(format!(", {what} {}", day.as_ref()?)))
                .collect();
            out.push_str(&format!("- {}{life}\n", named(&person.party)));
        }
    }
    for couple in &tree.couples {
        let ended = if couple.ended { ", ended" } else { "" };
        out.push_str(&format!(
            "{} and {} are a couple{ended}{}\n",
            name(couple.a),
            name(couple.b),
            unchecked(couple.kind)
        ));
    }
    for tie in &tree.parents {
        let parents: Vec<String> = tie.parents.iter().map(|p| name(*p)).collect();
        out.push_str(&format!(
            "{} is a child of {}{}\n",
            name(tie.child),
            parents.join(" and "),
            unchecked(tie.kind)
        ));
    }
    out
}

fn describe_connection(c: &Connection) -> String {
    let mut out = match c.ways.len() {
        0 => format!("No connection within {} steps", c.max_steps),
        n => format!("{n} ways"),
    };
    for (i, way) in c.ways.iter().enumerate() {
        out.push_str(&format!("\n{}.", i + 1));
        for step in &way.steps {
            if let Some(link) = &step.link {
                let link = describe_link(&link.relations, &link.shared);
                out.push_str(&format!(" -> [{link}] ->"));
            }
            out.push_str(&format!(" {}", named(&step.party)));
        }
    }
    if !c.left_out.is_empty() {
        out.push_str("\nNot looked through (name them in include to do so):");
        for l in &c.left_out {
            out.push_str(&format!("\n- {}: {:?}", named(&l.party), l.why));
        }
    }
    out
}

fn describe_evidence(e: &Evidence) -> String {
    let mut out = format!("{} and {}", named(&e.a), named(&e.b));
    for f in &e.facts {
        let (of, other) = if f.party == e.a.id {
            (&e.a, &e.b)
        } else {
            (&e.b, &e.a)
        };
        let note = f.note.as_ref().map(|n| format!(" ({n})"));
        out.push_str(&format!(
            "\n- {}: {} of {}{} [{}, by {}, fact ID: {}]",
            other.name,
            f.label.en,
            of.name,
            note.unwrap_or_default(),
            if f.kind == LinkKind::Stated {
                "recorded"
            } else {
                "unchecked"
            },
            f.origin,
            f.fact_id
        ));
        if let (Some(quote), Some(document)) = (&f.quote, &f.document) {
            out.push_str(&format!(
                "; {} (ID: {}) says \"{quote}\"",
                document.name, document.id
            ));
        }
    }
    if e.secret > 0 {
        out.push_str(&format!("\n{} secret relations left out", e.secret));
    }
    out.push_str(&format!("\nDocuments with both: {}", e.document_total));
    for d in &e.documents {
        let day = d.date.map(|day| format!(", {day}"));
        out.push_str(&format!(
            "\n- {} (ID: {}){}",
            d.name,
            d.id,
            day.unwrap_or_default()
        ));
    }
    out
}

fn describe_names(n: &NamesInText) -> String {
    let mut out = format!("{} names", n.names.len());
    if n.pending {
        out.push_str("; the text is still to be read, ask again later");
    }
    for name in &n.names {
        let who = match &name.party {
            Some(party) => format!("is {}", named(party)),
            None => "undecided (settle_party_name)".to_string(),
        };
        out.push_str(&format!(
            "\n- {} ({}): {who}",
            name.name,
            name.kind.as_str()
        ));
        if name.party.is_none() {
            for l in &name.likely {
                out.push_str(&format!(
                    "; {:.0} % likely {}",
                    l.probability * 100.0,
                    named(&l.party)
                ));
            }
        }
    }
    out
}

fn answer<T: serde::Serialize>(
    found: Result<T, ApiError>,
    describe: impl Fn(&T) -> String,
) -> Result<CallToolResult, McpError> {
    match found {
        Ok(found) => format::text_and_json(describe(&found), &found),
        Err(e) => failure(e),
    }
}

#[tool_router(router = linking_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Who has to do with a person or organisation, the closest first: family, work, contracts, and those often in the same papers and photos. With document_id instead: who the document names, how they are linked, and the documents linked with it. Unchecked relations were read from a paper and nobody confirmed them.",
        annotations(
            title = "Get Links of a Party",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_party_links(
        &self,
        Parameters(p): Parameters<PartyLinksParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match (p.party_id, p.document_id) {
            (Some(id), None) => {
                let query = AroundQuery {
                    limit: p.limit,
                    at: p.year,
                    reveal: p.reveal,
                    ..AroundQuery::default()
                };
                let found = service::around(&self.state, user.id, id, query).await;
                answer(found, describe_around)
            }
            (None, Some(id)) => {
                let found = service::around_document(&self.state, user.id, id).await;
                answer(found, describe_document)
            }
            _ => Ok(format::tool_error("Give either party_id or document_id")),
        }
    }

    #[tool(
        description = "A person's family in generations: parents and grandparents, brothers and sisters, spouses, children and grandchildren.",
        annotations(title = "Get Family", read_only_hint = true, open_world_hint = false)
    )]
    async fn get_party_family(
        &self,
        Parameters(p): Parameters<PartyFamilyParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let query = FamilyQuery {
            up: p.up,
            down: p.down,
            suggested: None,
        };
        let tree = service::family(&self.state, user.id, p.id, query).await;
        answer(tree, describe_family)
    }

    #[tool(
        description = "How two people or organisations are linked through others: at most three ways of at most four steps. The user's own record and those in very many documents are not looked through unless included.",
        annotations(
            title = "Find Connection",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn find_party_connection(
        &self,
        Parameters(p): Parameters<PartyConnectionParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let query = ConnectionQuery {
            from: p.from_id,
            to: p.to_id,
            include: Some(p.include.join(",")),
            suggested: None,
            reveal: false,
        };
        let found = service::connection(&self.state, user.id, query).await;
        answer(found, describe_connection)
    }

    #[tool(
        description = "Why two people or organisations are linked: the relations recorded or read from papers, with the words of the paper, and the documents both are in.",
        annotations(
            title = "Get Evidence of a Link",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_link_evidence(
        &self,
        Parameters(p): Parameters<LinkEvidenceParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let query = EvidenceQuery {
            a: p.party_id,
            b: p.other_id,
            limit: p.limit,
            offset: p.offset,
            reveal: p.reveal,
        };
        let found = service::evidence(&self.state, user.id, query).await;
        answer(found, describe_evidence)
    }

    #[tool(
        description = "The names in a document's text and who each is: a record, or undecided with the likeliest records. settle_party_name decides one for the whole archive.",
        annotations(
            title = "Get Names in a Document",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_document_names(
        &self,
        Parameters(p): Parameters<NamesInDocumentParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let names = service::names_in_text(&self.state, user.id, p.document_id).await;
        answer(names, describe_names)
    }

    #[tool(
        description = "Say which record is the user's own. It is left out where it would link everybody with everybody.",
        annotations(
            title = "Set Own Record",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn set_own_party(
        &self,
        Parameters(p): Parameters<OwnRecordParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let set = service::set_myself(&self.state, user.id, p.party_id).await;
        answer(set, |own| match &own.party {
            Some(party) => format!("The user is {}.", named(party)),
            None => "No record is the user's own.".to_string(),
        })
    }
}
