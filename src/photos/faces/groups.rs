//! Which faces are one person.
//!
//! The limits were chosen on Labeled Faces in the Wild. In a library of 400 people a face never
//! joined somebody else's group at `JOIN`; a lower limit joins more of one person's faces and,
//! now and then, a stranger's. What falls between `ASK` and `JOIN` is left for a person to say.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

pub const DIMENSIONS: usize = 128;
/// Likeness from which a face belongs to a group.
const JOIN: f32 = 0.50;
/// Likeness of two groups' middles from which they are one person, and from which to ask.
const MERGE: f32 = 0.60;
const ASK: f32 = 0.42;
/// A face is compared with the group's faces most like it: people are seen from several sides,
/// and one look-alike picture must not decide.
const CLOSEST: usize = 3;

/// A face as a point on the unit sphere: the likeness of two is the cosine of their angle.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedding(Vec<f32>);

impl Embedding {
    pub fn new(numbers: &[f32]) -> Self {
        let length = numbers.iter().map(|v| v * v).sum::<f32>().sqrt();
        let length = length.max(f32::EPSILON);
        Self(numbers.iter().map(|v| v / length).collect())
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (numbers, rest) = bytes.as_chunks::<4>();
        (numbers.len() == DIMENSIONS && rest.is_empty())
            .then(|| Self(numbers.iter().map(|b| f32::from_le_bytes(*b)).collect()))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    pub fn likeness(&self, other: &Self) -> f32 {
        self.0.iter().zip(&other.0).map(|(a, b)| a * b).sum()
    }
}

/// A group with the faces in it.
#[derive(Debug, Clone)]
pub struct Group {
    pub id: Uuid,
    /// Someone said who this is.
    pub named: bool,
    pub faces: Vec<Embedding>,
}

impl Group {
    fn likeness(&self, face: &Embedding) -> f32 {
        let mut all: Vec<f32> = self.faces.iter().map(|f| f.likeness(face)).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        all.truncate(CLOSEST);
        all.iter().sum::<f32>() / all.len().max(1) as f32
    }

    fn middle(&self) -> Embedding {
        let mut sum = [0f32; DIMENSIONS];
        for face in &self.faces {
            sum.iter_mut().zip(&face.0).for_each(|(s, v)| *s += v);
        }
        Embedding::new(&sum)
    }
}

/// Pairs of groups known to be different people.
pub type Apart = HashSet<(Uuid, Uuid)>;

/// The pair in the order it is kept in.
pub fn pair(a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    (a.min(b), a.max(b))
}

/// The group a new face belongs to. Faces of one picture are different people, so groups in
/// `taken` are out of the question.
pub fn home(face: &Embedding, groups: &[Group], taken: &HashSet<Uuid>) -> Option<Uuid> {
    best(
        groups
            .iter()
            .filter(|g| !taken.contains(&g.id))
            .map(|g| (g.likeness(face), g.id)),
        JOIN,
    )
}

fn best<T>(candidates: impl Iterator<Item = (f32, T)>, least: f32) -> Option<T> {
    candidates
        .filter(|(likeness, _)| *likeness >= least)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, found)| found)
}

/// Groups that turned out to be one person now that `changed` has another face, as (kept,
/// dissolved). Never two people who were named or told apart, and never two faces of one picture.
pub fn joined(
    changed: Uuid,
    groups: &[Group],
    apart: &Apart,
    together: &Apart,
) -> Option<(Uuid, Uuid)> {
    let own = groups.iter().find(|g| g.id == changed)?;
    let middle = own.middle();
    let other = best(
        groups
            .iter()
            .filter(|g| g.id != changed && !(g.named && own.named))
            .filter(|g| {
                let pair = pair(g.id, changed);
                !apart.contains(&pair) && !together.contains(&pair)
            })
            .map(|g| (g.middle().likeness(&middle), g)),
        MERGE,
    )?;
    let keep_other = other.named || (!own.named && other.faces.len() >= own.faces.len());
    Some(if keep_other {
        (other.id, own.id)
    } else {
        (own.id, other.id)
    })
}

/// Pairs of groups that may be one person, likeliest first.
pub fn questions(
    groups: &[Group],
    apart: &Apart,
    together: &Apart,
    limit: usize,
) -> Vec<(Uuid, Uuid)> {
    let middles: Vec<Embedding> = groups.iter().map(Group::middle).collect();
    let mut found: Vec<(f32, Uuid, Uuid)> = Vec::new();
    for (i, a) in groups.iter().enumerate() {
        for (j, b) in groups.iter().enumerate().take(i) {
            let likeness = middles[i].likeness(&middles[j]);
            let pair = pair(a.id, b.id);
            let open = !(a.named && b.named) && !apart.contains(&pair) && !together.contains(&pair);
            if likeness >= ASK && open {
                found.push((likeness, a.id, b.id));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(limit);
    found.into_iter().map(|(_, a, b)| (a, b)).collect()
}

/// Groups that appear together in one picture, given each face's picture and group.
pub fn seen_together(faces: impl Iterator<Item = (Uuid, Uuid)>) -> Apart {
    let mut pictures: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    for (picture, group) in faces {
        pictures.entry(picture).or_default().insert(group);
    }
    let mut together = Apart::new();
    for groups in pictures.values() {
        for &a in groups {
            together.extend(groups.iter().filter(|b| a < **b).map(|b| (a, *b)));
        }
    }
    together
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face at an angle (in degrees) from the first axis, towards axis `towards`.
    fn at(degrees: f32, towards: usize) -> Embedding {
        let mut numbers = [0f32; DIMENSIONS];
        numbers[0] = degrees.to_radians().cos();
        numbers[towards] = degrees.to_radians().sin();
        Embedding::new(&numbers)
    }

    fn group(n: u128, named: bool, faces: Vec<Embedding>) -> Group {
        Group {
            id: Uuid::from_u128(n),
            named,
            faces,
        }
    }

    #[test]
    fn embeddings_survive_storage() {
        let face = at(30.0, 5);
        assert_eq!(Embedding::from_bytes(&face.to_bytes()), Some(face));
        assert_eq!(Embedding::from_bytes(&[0; 511]), None);
        assert_eq!(Embedding::from_bytes(&[0; 508]), None);
    }

    #[test]
    fn a_face_goes_to_the_most_similar_group_or_none() {
        let groups = [
            group(1, false, vec![at(0.0, 1), at(20.0, 1)]),
            group(2, false, vec![at(80.0, 2)]),
        ];
        let none = HashSet::new();
        let id = |n| Some(Uuid::from_u128(n));
        assert_eq!(home(&at(10.0, 1), &groups, &none), id(1));
        assert_eq!(home(&at(75.0, 2), &groups, &none), id(2));
        assert_eq!(home(&at(80.0, 3), &groups, &none), None);
        // The same face twice in one picture is a picture of a picture, not one person.
        let taken = HashSet::from([Uuid::from_u128(1)]);
        assert_eq!(home(&at(10.0, 1), &groups, &taken), None);
    }

    #[test]
    fn groups_join_unless_someone_said_otherwise() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let groups = |named_a, named_b| {
            vec![
                group(1, named_a, vec![at(0.0, 1)]),
                group(2, named_b, vec![at(30.0, 1), at(35.0, 1)]),
            ]
        };
        let none = Apart::new();
        assert_eq!(joined(a, &groups(false, false), &none, &none), Some((b, a)));
        assert_eq!(joined(a, &groups(true, false), &none, &none), Some((a, b)));
        assert_eq!(joined(a, &groups(true, true), &none, &none), None);
        let known = Apart::from([pair(b, a)]);
        assert_eq!(joined(a, &groups(false, false), &known, &none), None);
        assert_eq!(joined(a, &groups(false, false), &none, &known), None);
    }

    #[test]
    fn what_is_between_same_and_different_is_asked() {
        let groups = [
            group(1, true, vec![at(0.0, 1)]),
            group(2, false, vec![at(62.0, 1)]),
            group(3, false, vec![at(85.0, 2)]),
        ];
        let none = Apart::new();
        let asked = questions(&groups, &none, &none, 10);
        assert_eq!(asked, [(Uuid::from_u128(2), Uuid::from_u128(1))]);
        assert!(joined(Uuid::from_u128(2), &groups, &none, &none).is_none());
    }

    #[test]
    fn people_in_one_picture_are_different() {
        let id = Uuid::from_u128;
        let together = seen_together([(id(9), id(1)), (id(9), id(2)), (id(8), id(3))].into_iter());
        assert_eq!(together, Apart::from([(id(1), id(2))]));
    }
}
