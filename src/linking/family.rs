//! A family in rows, one for each generation, seen from one person.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use super::graph::{Graph, Id, Standing};

/// Most people shown.
const MAX_PEOPLE: usize = 40;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Family {
    /// Everyone with their row: 0 for the person asked about, -1 for the parents.
    pub rows: BTreeMap<i32, Vec<Id>>,
    pub couples: Vec<Tie>,
    /// A couple or a single parent (then the same person twice), and a child.
    pub parents: Vec<Tie>,
    /// How many relatives of each person are not shown.
    pub more: BTreeMap<Id, usize>,
}

/// Two people of a family and how sure it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Tie {
    pub a: Id,
    pub b: Id,
    pub child: Option<Id>,
    pub standing: Standing,
    pub ended: bool,
}

#[derive(Default)]
struct Kin {
    parents: BTreeMap<Id, Standing>,
    children: BTreeMap<Id, Standing>,
    spouses: BTreeMap<Id, (Standing, bool)>,
    siblings: BTreeSet<Id>,
}

/// Everyone's closest relatives.
fn kin(graph: &Graph, suggested: bool, open: &impl Fn(Id) -> bool) -> HashMap<Id, Kin> {
    let mut kin: HashMap<Id, Kin> = HashMap::new();
    for r in &graph.relations {
        let wanted = suggested || r.standing == Standing::Stated;
        if !r.is_family() || !wanted || !open(r.from) || !open(r.to) {
            continue;
        }
        let keep = |all: &mut BTreeMap<Id, Standing>, who: Id| {
            let known = all.entry(who).or_insert(r.standing);
            *known = (*known).max(r.standing);
        };
        let (child, parent) = match r.field.as_str() {
            "rel.father" | "rel.mother" => (r.from, r.to),
            "rel.child" => (r.to, r.from),
            "rel.spouse" | "rel.partner" => {
                for (a, b) in [(r.from, r.to), (r.to, r.from)] {
                    let spouses = &mut kin.entry(a).or_default().spouses;
                    let known = spouses.entry(b).or_insert((r.standing, r.ended));
                    known.0 = known.0.max(r.standing);
                    known.1 |= r.ended;
                }
                continue;
            }
            "rel.sibling" => {
                kin.entry(r.from).or_default().siblings.insert(r.to);
                kin.entry(r.to).or_default().siblings.insert(r.from);
                continue;
            }
            _ => continue,
        };
        keep(&mut kin.entry(child).or_default().parents, parent);
        keep(&mut kin.entry(parent).or_default().children, child);
    }
    kin
}

/// The family around `center`: `up` generations of ancestors and `down` of descendants, with
/// their spouses, and the brothers and sisters of the person asked about.
pub fn family(
    graph: &Graph,
    center: Id,
    up: i32,
    down: i32,
    suggested: bool,
    open: impl Fn(Id) -> bool,
) -> Family {
    let kin = kin(graph, suggested, &open);
    let none = Kin::default();
    let of = |p: Id| kin.get(&p).unwrap_or(&none);

    let mut row: HashMap<Id, i32> = HashMap::from([(center, 0)]);
    let mut queue: VecDeque<(Id, Reach)> = VecDeque::from([(center, Reach::Center)]);
    while let Some((person, reach)) = queue.pop_front() {
        let here = row[&person];
        let relatives = of(person);
        let mut found: Vec<(Id, i32, Reach)> = Vec::new();
        if matches!(reach, Reach::Center | Reach::Up) && here > -up {
            found.extend(relatives.parents.keys().map(|p| (*p, here - 1, Reach::Up)));
        }
        if matches!(reach, Reach::Center) {
            found.extend(relatives.siblings.iter().map(|p| (*p, here, Reach::Beside)));
        }
        if matches!(reach, Reach::Up) && here == -1 && down > 0 {
            // Children of the parents: brothers and sisters.
            found.extend(relatives.children.keys().map(|p| (*p, 0, Reach::Beside)));
        }
        if matches!(reach, Reach::Center | Reach::Down) && here < down {
            found.extend(
                relatives
                    .children
                    .keys()
                    .map(|p| (*p, here + 1, Reach::Down)),
            );
        }
        if !matches!(reach, Reach::Beside | Reach::Married) {
            // A spouse's children are the couple's, but not the spouse's own parents.
            let next = if matches!(reach, Reach::Center | Reach::Down) {
                Reach::MarriedIn
            } else {
                Reach::Married
            };
            found.extend(relatives.spouses.keys().map(|p| (*p, here, next)));
        }
        if matches!(reach, Reach::MarriedIn) && here < down {
            found.extend(
                relatives
                    .children
                    .keys()
                    .map(|p| (*p, here + 1, Reach::Down)),
            );
        }
        for (relative, at, reach) in found {
            if row.len() < MAX_PEOPLE && !row.contains_key(&relative) {
                row.insert(relative, at);
                queue.push_back((relative, reach));
            }
        }
    }

    let mut family = Family::default();
    for (person, at) in &row {
        family.rows.entry(*at).or_default().push(*person);
        let relatives = of(*person);
        let everyone = relatives
            .parents
            .keys()
            .chain(relatives.children.keys())
            .chain(relatives.spouses.keys())
            .chain(&relatives.siblings);
        let hidden: BTreeSet<&Id> = everyone.filter(|p| !row.contains_key(p)).collect();
        if !hidden.is_empty() {
            family.more.insert(*person, hidden.len());
        }
        for (spouse, (standing, ended)) in &relatives.spouses {
            if person < spouse && row.contains_key(spouse) {
                family.couples.push(Tie {
                    a: *person,
                    b: *spouse,
                    child: None,
                    standing: *standing,
                    ended: *ended,
                });
            }
        }
        let parents: Vec<(Id, Standing)> = relatives
            .parents
            .iter()
            .filter(|(p, _)| row.contains_key(p))
            .map(|(p, s)| (*p, *s))
            .collect();
        let ends = match parents[..] {
            [] => continue,
            [one] => vec![(one.0, one.0, one.1)],
            [a, b] => vec![(a.0, b.0, a.1.min(b.1))],
            // More than two, as papers sometimes disagree: each on their own.
            _ => parents.iter().map(|p| (p.0, p.0, p.1)).collect(),
        };
        family
            .parents
            .extend(ends.into_iter().map(|(a, b, standing)| Tie {
                a,
                b,
                child: Some(*person),
                standing,
                ended: false,
            }));
    }
    for people in family.rows.values_mut() {
        people.sort_by(|a, b| {
            graph.nodes[*a]
                .name
                .cmp(&graph.nodes[*b].name)
                .then(a.cmp(b))
        });
    }
    family.couples.sort_by_key(|t| (t.a, t.b));
    family.parents.sort_by_key(|t| (t.a, t.b, t.child));
    family
}

impl Family {
    /// Puts each row in the order it is drawn: couples side by side, the husband first, and
    /// children under their parents from the eldest. `born` is a year of birth.
    pub fn arrange(
        &mut self,
        born: impl Fn(Id) -> Option<i32>,
        female: impl Fn(Id) -> Option<bool>,
    ) {
        let mut spouses: HashMap<Id, Vec<Id>> = HashMap::new();
        for tie in &self.couples {
            spouses.entry(tie.a).or_default().push(tie.b);
            spouses.entry(tie.b).or_default().push(tie.a);
        }
        let mut parents: HashMap<Id, BTreeSet<Id>> = HashMap::new();
        for tie in &self.parents {
            let child = tie.child.expect("parents of a child");
            parents.entry(child).or_default().extend([tie.a, tie.b]);
        }
        let age = |p: &Id| born(*p).unwrap_or(i32::MAX);
        // A person with those married to them, unless one of the couple stands already.
        let place = |row: &mut Vec<Id>, person: Id, people: &[Id]| {
            if row.contains(&person) {
                return;
            }
            let mut others = spouses.get(&person).cloned().unwrap_or_default();
            others.retain(|o| people.contains(o) && !row.contains(o));
            let husband_first = female(person) == Some(true) && others.len() == 1;
            let at = row.len() + usize::from(husband_first);
            row.extend(others);
            row.insert(at, person);
        };

        let mut rows: BTreeMap<i32, Vec<Id>> = BTreeMap::new();
        let lowest = self.rows.keys().next_back().copied().unwrap_or(0);
        for (at, people) in self.rows.range(0..=lowest) {
            let mut row = Vec::with_capacity(people.len());
            let above = at.checked_sub(1).and_then(|a| rows.get(&a));
            let mut own: Vec<Id> = people.clone();
            // Who married into the family comes after who was born into it.
            let position = |p: &Id| {
                let mine = parents.get(p)?;
                match above {
                    Some(above) => above.iter().position(|a| mine.contains(a)),
                    None => Some(0),
                }
            };
            own.sort_by_key(|p| (position(p).unwrap_or(usize::MAX), age(p)));
            for person in own {
                place(&mut row, person, people);
            }
            rows.insert(*at, row);
        }
        for (at, people) in self.rows.range(..0).rev() {
            let mut row = Vec::with_capacity(people.len());
            for child in &rows[&(at + 1)] {
                let mut own: Vec<Id> = parents.get(child).into_iter().flatten().copied().collect();
                own.retain(|p| people.contains(p));
                own.sort_by_key(|p| female(*p) == Some(true));
                for person in own {
                    place(&mut row, person, people);
                }
            }
            for person in people {
                place(&mut row, *person, people);
            }
            rows.insert(*at, row);
        }
        self.rows = rows;
    }
}

/// How somebody was reached, which says whose relatives are looked at next.
#[derive(Clone, Copy)]
enum Reach {
    Center,
    Up,
    Down,
    /// Brothers and sisters.
    Beside,
    /// Married to an ancestor.
    Married,
    /// Married to the person or a descendant.
    MarriedIn,
}

#[cfg(test)]
mod tests {
    use super::super::graph::sample::*;
    use super::*;

    #[test]
    fn generations_are_rows_and_children_hang_from_couples() {
        // 0 and 1 are the parents of 2 and 3; 2 is married to 4 and has the child 5; 4's own
        // father is 6; 0's mother is 7, whose mother is 8.
        let relations = vec![
            relation(0, "rel.spouse", 1),
            relation(2, "rel.father", 0),
            relation(1, "rel.child", 2),
            relation(3, "rel.father", 0),
            relation(2, "rel.spouse", 4),
            relation(5, "rel.mother", 2),
            relation(4, "rel.child", 5),
            relation(4, "rel.father", 6),
            relation(0, "rel.mother", 7),
            relation(7, "rel.mother", 8),
        ];
        let graph = graph(people(9), Vec::new(), relations);
        let found = family(&graph, 2, 2, 2, true, |_| true);
        assert_eq!(found.rows[&-2], [7]);
        assert_eq!(found.rows[&-1], [0, 1]);
        assert_eq!(found.rows[&0], [2, 3, 4]);
        assert_eq!(found.rows[&1], [5]);
        let couples: Vec<_> = found.couples.iter().map(|t| (t.a, t.b)).collect();
        assert_eq!(couples, [(0, 1), (2, 4)]);
        let parents: Vec<_> = found.parents.iter().map(|t| (t.a, t.b, t.child)).collect();
        assert_eq!(
            parents,
            [
                (0, 0, Some(3)),
                (0, 1, Some(2)),
                (2, 4, Some(5)),
                (7, 7, Some(0))
            ]
        );
        // The wife's father and the great-grandmother are only counted.
        assert_eq!(found.more, BTreeMap::from([(4, 1), (7, 1)]));
    }

    #[test]
    fn couples_stand_together_and_children_from_the_eldest() {
        // 6 (father) and 1 (mother) have 5, 2 and 3; 5 is married to the woman 0, 2 to the man
        // 4. The children of 5 are 8 and 7, of 2 is 9.
        let relations = vec![
            relation(6, "rel.spouse", 1),
            relation(5, "rel.father", 6),
            relation(5, "rel.mother", 1),
            relation(2, "rel.father", 6),
            relation(3, "rel.mother", 1),
            relation(5, "rel.spouse", 0),
            relation(2, "rel.spouse", 4),
            relation(8, "rel.father", 5),
            relation(7, "rel.mother", 0),
            relation(9, "rel.mother", 2),
        ];
        let graph = graph(people(10), Vec::new(), relations);
        let arranged = |center| {
            let mut found = family(&graph, center, 1, 1, true, |_| true);
            let born = [(5, 1970), (2, 1960), (3, 1980), (7, 2000), (8, 1995)];
            found.arrange(
                |p| born.iter().find(|b| b.0 == p).map(|b| b.1),
                |p| Some([0, 1, 2].contains(&p)),
            );
            found.rows
        };
        let of_the_son = arranged(5);
        assert_eq!(of_the_son[&-1], [6, 1]);
        assert_eq!(of_the_son[&0], [2, 5, 0, 3]);
        assert_eq!(of_the_son[&1], [8, 7]);
        assert_eq!(arranged(2)[&0], [4, 2, 5]);
    }

    #[test]
    fn what_is_not_confirmed_is_marked_or_left_out() {
        let mut maybe = relation(0, "rel.mother", 1);
        maybe.standing = Standing::Proposed;
        let graph = graph(people(2), Vec::new(), vec![maybe]);
        let with = family(&graph, 0, 1, 1, true, |_| true);
        assert_eq!(with.parents[0].standing, Standing::Proposed);
        assert!(family(&graph, 0, 1, 1, false, |_| true).parents.is_empty());
    }
}
