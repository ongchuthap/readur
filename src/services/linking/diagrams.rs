//! Neighbours, families, connections and groups, from the graph of the whole archive.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use uuid::Uuid;

use super::super::knowledge::{bad_request, internal};
use super::party;
use crate::{
    errors::ApiError,
    linking::{
        around::{self as ring, Line, LinkGroup, Wanted},
        family as kinship,
        graph::{Graph, Id, Relation, Standing, Together, SIGNED, SOLD},
        overview,
        paths::{Roads, MAX_STEPS},
        persons,
        stats::Trust,
        text::norm,
    },
    models::{
        linking::{
            Around, AroundQuery, Cluster, ClusterLink, Clusters, ClustersQuery, Connection,
            ConnectionQuery, Couple, DocumentAround, Evidence, EvidenceFact, EvidenceQuery,
            FamilyQuery, FamilyTree, Generation, GroupCounts, KindCounts, LeftOut, LeftOutWhy,
            LinkKind, Neighbour, NetworkLink, NetworkParty, NetworkRelation, Parentage,
            PartyInDocument, Relative, Shared, Way, WayStep,
        },
        parties::FactDocument,
    },
    parties::catalogue::{self, FieldLabel, PartyKind},
    utils::bounds::clamp_page,
    AppState,
};

const MAX_NODES: usize = 40;
/// Most records listed as left out.
const MAX_LEFT_OUT: usize = 10;
const MAX_GENERATIONS: i32 = 3;

async fn network(state: &AppState, user_id: Uuid) -> Result<Arc<Graph>, ApiError> {
    let network = state.db.load_network(user_id).await;
    network.map_err(|e| internal("load who is linked with whom", e))
}

/// The graph, and where the given records are in it.
async fn network_of<const N: usize>(
    state: &AppState,
    user_id: Uuid,
    ids: [Uuid; N],
) -> Result<(Arc<Graph>, [Id; N]), ApiError> {
    let mut parties = Vec::with_capacity(N);
    for id in ids {
        parties.push(party(state, user_id, id).await?.id);
    }
    let graph = network(state, user_id).await?;
    let mut places = [0; N];
    for (place, id) in places.iter_mut().zip(&parties) {
        *place = *graph.index.get(id).ok_or(ApiError::NotFound)?;
    }
    Ok((graph, places))
}

fn shown_party(graph: &Graph, id: Id) -> NetworkParty {
    let node = &graph.nodes[id];
    NetworkParty {
        id: node.id,
        kind: node.kind,
        name: node.name.clone(),
        tentative: node.tentative,
    }
}

fn kind_of(standing: Standing) -> LinkKind {
    match standing {
        Standing::Stated => LinkKind::Stated,
        Standing::Proposed => LinkKind::Proposed,
    }
}

fn shared(together: &Together) -> Shared {
    Shared {
        papers: together.papers,
        photo_sessions: together.sessions,
        last: together.last,
        strength: together.strength as f32,
        recent: together.recent as f32,
        sure: together.sure,
    }
}

/// What the other one of a relation is, seen from the record it is recorded with or, `inverse`,
/// from the other end.
fn label_of(kind: PartyKind, field: &str, inverse: bool) -> FieldLabel {
    let label = |vi: &str, en: &str| FieldLabel {
        vi: vi.into(),
        en: en.into(),
    };
    match (field, inverse) {
        (SIGNED, _) => return label("Bên kia của hợp đồng", "Other side of a contract"),
        (SOLD, false) => return label("Bên mua", "Buyer"),
        (SOLD, true) => return label("Bên bán", "Seller"),
        _ => {}
    }
    match catalogue::field(kind, field) {
        Some(known) if inverse => known
            .inverse
            .clone()
            .unwrap_or_else(|| label(&known.vi, &known.en)),
        Some(known) => label(&known.vi, &known.en),
        None => label(field, field),
    }
}

fn shown_relation(graph: &Graph, relation: &Relation, from: Id) -> NetworkRelation {
    let kind = graph.nodes[relation.from].kind;
    NetworkRelation {
        fact_id: relation.fact,
        field: relation.field.clone(),
        label: label_of(kind, &relation.field, relation.from != from),
        note: relation.note.clone(),
        start: relation.start.clone(),
        end: relation.end.clone(),
        ended: relation.ended,
        kind: kind_of(relation.standing),
    }
}

fn shown_line(graph: &Graph, line: &Line) -> NetworkLink {
    let relations = line.relations.iter();
    NetworkLink {
        a: graph.nodes[line.a].id,
        b: graph.nodes[line.b].id,
        kind: line.standing().map_or(LinkKind::Together, kind_of),
        relations: relations
            .map(|r| shown_relation(graph, r, line.a))
            .collect(),
        shared: shared(&line.together),
    }
}

fn count_kinds(graph: &Graph, parties: &[Id]) -> KindCounts {
    let of = |kind| {
        parties
            .iter()
            .filter(|p| graph.nodes[**p].kind == kind)
            .count() as u32
    };
    KindCounts {
        person: of(PartyKind::Person),
        organization: of(PartyKind::Organization),
    }
}

fn groups(types: Option<&str>) -> Result<Vec<LinkGroup>, ApiError> {
    let names = types.unwrap_or_default().split(',').map(str::trim);
    names
        .filter(|t| !t.is_empty())
        .map(|name| match name {
            "family" => Ok(LinkGroup::Family),
            "work" => Ok(LinkGroup::Work),
            "other" => Ok(LinkGroup::Other),
            "papers" => Ok(LinkGroup::Papers),
            _ => Err(bad_request(format!(
                "\"{name}\" is no type of link; use family, work, other or papers"
            ))),
        })
        .collect()
}

/// Everybody around one record.
pub async fn around(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    query: AroundQuery,
) -> Result<Around, ApiError> {
    let wanted = Wanted {
        limit: query.limit.unwrap_or(24).clamp(1, MAX_NODES),
        groups: groups(query.types.as_deref())?,
        year: query.at,
        proposed: query.suggested.unwrap_or(true),
        secret: query.reveal,
        once: query.once,
    };
    let (graph, [center]) = network_of(state, user_id, [id]).await?;
    let ring = ring::around(&graph, center, &wanted);
    let shown: Vec<Id> = ring.shown.iter().map(|l| l.b).collect();
    let nodes = ring.shown.iter().map(|line| {
        let link = shown_line(&graph, line);
        Neighbour {
            party: shown_party(&graph, line.b),
            group: line.group(),
            kind: link.kind,
            relations: link.relations,
            shared: link.shared,
        }
    });
    let count = |group| ring.groups.get(&group).copied().unwrap_or_default();
    Ok(Around {
        center: shown_party(&graph, center),
        nodes: nodes.collect(),
        links: ring::among(&graph, &shown, &wanted)
            .iter()
            .map(|line| shown_line(&graph, line))
            .collect(),
        total: GroupCounts {
            family: count(LinkGroup::Family),
            work: count(LinkGroup::Work),
            other: count(LinkGroup::Other),
            papers: count(LinkGroup::Papers),
        },
        hidden: count_kinds(&graph, &ring.hidden),
        once: ring.once,
        secret: ring.secret,
    })
}

/// Everybody a document names, the documents linked with it, and the lines among them.
pub async fn around_document(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<DocumentAround, ApiError> {
    let failed = |e| internal("load what the document names", e);
    let db = &state.db;
    let document = db.text_of_document(user_id, document_id).await;
    let (name, _) = document.map_err(failed)?.ok_or(ApiError::NotFound)?;
    let members = db.members_of_document(user_id, document_id).await;
    let members = members.map_err(failed)?;
    let documents = db.linked_documents(user_id, document_id).await;
    let documents = documents.map_err(failed)?;
    let graph = network(state, user_id).await?;

    let mut members: Vec<(Id, Vec<String>)> = members
        .into_iter()
        .filter_map(|(party, roles)| Some((*graph.index.get(&party)?, roles)))
        .filter(|(party, _)| !graph.nodes[*party].off)
        .collect();
    let rank = |roles: &[String]| {
        let place = |role: &String| {
            let known = &catalogue::catalogue().roles;
            known.iter().position(|r| r.key == *role)
        };
        roles.iter().filter_map(place).min().unwrap_or(usize::MAX)
    };
    members.sort_by_key(|(party, roles)| {
        (
            rank(roles),
            graph.nodes[*party].tentative,
            std::cmp::Reverse(graph.papers_of(*party)),
            *party,
        )
    });
    let hidden: Vec<Id> = members
        .split_off(members.len().min(MAX_NODES))
        .iter()
        .map(|(party, _)| *party)
        .collect();
    let shown: Vec<Id> = members.iter().map(|(party, _)| *party).collect();
    // This document is one all of them are in: only what is beyond it says something.
    let links = ring::among(&graph, &shown, &Wanted::default());
    Ok(DocumentAround {
        document: FactDocument {
            id: document_id,
            name,
        },
        links: links.iter().map(|l| shown_line(&graph, l)).collect(),
        parties: members
            .into_iter()
            .map(|(party, roles)| PartyInDocument {
                party: shown_party(&graph, party),
                roles,
                documents: graph.papers_of(party) as u32,
            })
            .collect(),
        documents,
        hidden: count_kinds(&graph, &hidden),
    })
}

/// A person's family in generations.
pub async fn family(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    query: FamilyQuery,
) -> Result<FamilyTree, ApiError> {
    let (graph, [center]) = network_of(state, user_id, [id]).await?;
    if graph.nodes[center].kind != PartyKind::Person {
        return Err(bad_request("Only a person has a family"));
    }
    let depth = |rows: Option<i32>| rows.unwrap_or(2).clamp(0, MAX_GENERATIONS);
    let mut family = kinship::family(
        &graph,
        center,
        depth(query.up),
        depth(query.down),
        query.suggested.unwrap_or(true),
        |p| p == center || !graph.nodes[p].off,
    );
    let everyone: Vec<Uuid> = family
        .rows
        .values()
        .flatten()
        .map(|p| graph.nodes[*p].id)
        .collect();
    let facts = state.db.life_facts(user_id, &everyone).await;
    let facts = facts.map_err(|e| internal("load the family", e))?;
    let mut known: HashMap<(Uuid, String), String> = HashMap::new();
    for (party, field, value) in facts {
        known.entry((party, field)).or_insert(value);
    }
    let of = |id: Uuid, field: &str| known.get(&(id, field.to_string())).cloned();
    let female = |p: Id| {
        let node = &graph.nodes[p];
        let sex = of(node.id, "gender").and_then(|s| match s.as_str() {
            "nu" | "female" | "f" => Some(true),
            "nam" | "male" | "m" => Some(false),
            _ => None,
        });
        sex.or_else(|| graph.female_parent(p))
            .or_else(|| persons::named_female(&norm(&node.name)))
    };
    let born = |p: Id| {
        let day = of(graph.nodes[p].id, "birth.date")?;
        let years = day.split(|c: char| !c.is_ascii_digit());
        years.filter(|y| y.len() == 4).find_map(|y| y.parse().ok())
    };
    family.arrange(born, female);
    let relative = |p: &Id| {
        let party = shown_party(&graph, *p);
        Relative {
            born: of(party.id, "birth.date"),
            died: of(party.id, "death.date"),
            female: female(*p),
            more: family.more.get(p).copied().unwrap_or_default() as u32,
            party,
        }
    };
    let id_of = |p: Id| graph.nodes[p].id;
    Ok(FamilyTree {
        center: id_of(center),
        rows: family
            .rows
            .iter()
            .map(|(row, people)| Generation {
                row: *row,
                people: people.iter().map(relative).collect(),
            })
            .collect(),
        couples: family
            .couples
            .iter()
            .map(|tie| Couple {
                a: id_of(tie.a),
                b: id_of(tie.b),
                kind: kind_of(tie.standing),
                ended: tie.ended,
            })
            .collect(),
        parents: family
            .parents
            .iter()
            .filter_map(|tie| {
                let mut parents = vec![id_of(tie.a), id_of(tie.b)];
                parents.dedup();
                Some(Parentage {
                    parents,
                    child: id_of(tie.child?),
                    kind: kind_of(tie.standing),
                })
            })
            .collect(),
    })
}

/// Records left out of what looks at the whole archive, unless they are asked for.
struct Closed {
    why: BTreeMap<Id, LeftOutWhy>,
}

impl Closed {
    fn new(graph: &Graph, include: Option<&str>, always: &[Id]) -> Result<Self, ApiError> {
        let mut myself = false;
        let mut everywhere = false;
        let mut kept: HashSet<Id> = always.iter().copied().collect();
        let names = include.unwrap_or_default().split(',').map(str::trim);
        for name in names.filter(|n| !n.is_empty()) {
            match name {
                "myself" => myself = true,
                "everywhere" => everywhere = true,
                id => {
                    let id = Uuid::parse_str(id).map_err(|_| {
                        bad_request("include takes ids of records, \"myself\" and \"everywhere\"")
                    })?;
                    kept.extend(graph.index.get(&id));
                }
            }
        }
        let why = |(id, node): (Id, &crate::linking::graph::Node)| {
            let why = if node.off {
                LeftOutWhy::OffDiagram
            } else if node.is_self && !myself {
                LeftOutWhy::Myself
            } else if graph.is_everywhere(id) && !everywhere {
                LeftOutWhy::Everywhere
            } else {
                return None;
            };
            (!kept.contains(&id)).then_some((id, why))
        };
        Ok(Self {
            why: graph.nodes.iter().enumerate().filter_map(why).collect(),
        })
    }

    fn open(&self, id: Id) -> bool {
        !self.why.contains_key(&id)
    }

    /// Those in most papers first.
    fn listed(&self, graph: &Graph) -> Vec<LeftOut> {
        let mut all: Vec<(&Id, &LeftOutWhy)> = self.why.iter().collect();
        all.sort_by_key(|(id, _)| (std::cmp::Reverse(graph.papers_of(**id)), **id));
        all.into_iter()
            .take(MAX_LEFT_OUT)
            .map(|(id, why)| LeftOut {
                party: shown_party(graph, *id),
                why: *why,
            })
            .collect()
    }
}

/// How two records are linked through others.
pub async fn connection(
    state: &AppState,
    user_id: Uuid,
    query: ConnectionQuery,
) -> Result<Connection, ApiError> {
    let (graph, [from, to]) = network_of(state, user_id, [query.from, query.to]).await?;
    if from == to {
        return Err(bad_request("These are one record"));
    }
    let closed = Closed::new(&graph, query.include.as_deref(), &[from, to])?;
    let suggested = query.suggested.unwrap_or(true);
    let work = tokio::task::spawn_blocking(move || {
        let roads = Roads::new(&graph, |p| closed.open(p), query.reveal, suggested);
        let wanted = Wanted {
            proposed: suggested,
            secret: query.reveal,
            ..Wanted::default()
        };
        let ways = roads.between(from, to).into_iter().map(|way| {
            let first = WayStep {
                party: shown_party(&graph, way[0]),
                link: None,
            };
            let steps = way.windows(2).map(|pair| WayStep {
                party: shown_party(&graph, pair[1]),
                link: Some(shown_line(
                    &graph,
                    &ring::line(&graph, pair[0], pair[1], &wanted),
                )),
            });
            Way {
                steps: std::iter::once(first).chain(steps).collect(),
            }
        });
        Connection {
            ways: ways.collect(),
            max_steps: MAX_STEPS as u32,
            left_out: closed.listed(&graph),
        }
    });
    work.await.map_err(|e| internal("look for a connection", e))
}

/// What stands behind the link of two records: statements with their quotes, and the documents
/// both are in.
pub async fn evidence(
    state: &AppState,
    user_id: Uuid,
    query: EvidenceQuery,
) -> Result<Evidence, ApiError> {
    let failed = |e| internal("load the evidence", e);
    let db = &state.db;
    let (limit, offset) = clamp_page(query.limit, query.offset, 20, 100);
    let (graph, [a, b]) = network_of(state, user_id, [query.a, query.b]).await?;
    let (id_a, id_b) = (graph.nodes[a].id, graph.nodes[b].id);
    let trust = db.rule_trust(user_id).await.map_err(failed)?;
    let stated = db.facts_between(user_id, id_a, id_b).await;
    let documents = db
        .documents_between(user_id, id_a, id_b, limit, offset)
        .await;
    let (documents, document_total) = documents.map_err(failed)?;
    let mut secret = 0;
    let mut facts = Vec::new();
    for fact in stated.map_err(failed)? {
        let kind = PartyKind::parse(&fact.subject_kind).unwrap_or(PartyKind::Person);
        if !query.reveal && catalogue::field(kind, &fact.field).is_some_and(|f| f.secret) {
            secret += 1;
            continue;
        }
        let trusted = fact.rule_key.as_ref().and_then(|r| trust.get(r)) == Some(&Trust::Trusted);
        facts.push(EvidenceFact {
            fact_id: fact.id,
            party: fact.subject,
            related: fact.object,
            label: label_of(kind, &fact.field, false),
            field: fact.field,
            note: fact.note,
            start: fact.start_text,
            end: fact.end_text,
            kind: if fact.status == "accepted" || trusted {
                LinkKind::Stated
            } else {
                LinkKind::Proposed
            },
            origin: fact.origin,
            document: fact
                .document_id
                .zip(fact.document_name)
                .map(|(id, name)| FactDocument { id, name }),
            quote: fact.quote,
            quote_start: fact.quote_start,
            quote_end: fact.quote_end,
        });
    }
    Ok(Evidence {
        a: shown_party(&graph, a),
        b: shown_party(&graph, b),
        shared: shared(&graph.between(a, b)),
        facts,
        documents,
        document_total,
        secret,
    })
}

/// The whole archive in groups, or the records of one group.
pub async fn clusters(
    state: &AppState,
    user_id: Uuid,
    query: ClustersQuery,
) -> Result<Clusters, ApiError> {
    let suggested = query.suggested.unwrap_or(true);
    let (graph, within) = match query.within {
        Some(id) => {
            let (graph, [within]) = network_of(state, user_id, [id]).await?;
            (graph, Some(within))
        }
        None => (network(state, user_id).await?, None),
    };
    let closed = Closed::new(&graph, query.include.as_deref(), &[])?;
    let work = tokio::task::spawn_blocking(move || {
        let open = |p| closed.open(p);
        let wanted = Wanted {
            proposed: suggested,
            ..Wanted::default()
        };
        let left_out = closed.listed(&graph);
        let shown = |nodes: &[Id]| -> (Vec<NetworkParty>, Vec<NetworkLink>) {
            let links = ring::among(&graph, nodes, &wanted);
            (
                nodes.iter().map(|p| shown_party(&graph, *p)).collect(),
                links.iter().map(|l| shown_line(&graph, l)).collect(),
            )
        };
        if let Some(within) = within {
            let members = overview::group_of(&graph, within, open, suggested)?;
            let first = &members[..members.len().min(overview::MAX_NODES)];
            let (nodes, node_links) = shown(first);
            return Some(Clusters {
                clusters: vec![cluster(&graph, &members, graph.papers_about(&members))],
                hidden: (members.len() - first.len()) as u32,
                nodes,
                node_links,
                left_out,
                ..Clusters::default()
            });
        }
        let overview = overview::overview(&graph, open, suggested);
        let (nodes, node_links) = shown(&overview.nodes);
        let clusters: Vec<Cluster> = overview
            .groups
            .iter()
            .map(|g| cluster(&graph, &g.members, g.papers))
            .collect();
        let link = |(a, b, links): &(usize, usize, u32)| ClusterLink {
            a: clusters[*a].id,
            b: clusters[*b].id,
            links: *links,
        };
        Some(Clusters {
            links: overview.links.iter().map(link).collect(),
            small_clusters: overview.small.0 as u32,
            small_size: overview.small.1 as u32,
            alone: overview.alone as u32,
            nodes,
            node_links,
            hidden: 0,
            left_out,
            clusters,
        })
    });
    work.await
        .map_err(|e| internal("group the records", e))?
        .ok_or(ApiError::NotFound)
}

fn cluster(graph: &Graph, members: &[Id], papers: usize) -> Cluster {
    Cluster {
        id: graph.nodes[members[0]].id,
        top: members
            .iter()
            .take(3)
            .map(|p| shown_party(graph, *p))
            .collect(),
        size: members.len() as u32,
        documents: papers as u32,
    }
}
