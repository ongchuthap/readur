//! Documents about the same things: how much of what is telling in one is in the other.

use super::features::{Rarity, Sparse, BUCKETS};

/// Words kept of each document, the most telling ones.
const KEPT: usize = 400;
/// Counts are kept in steps of this.
const STEP: f32 = 1.0 / 256.0;
/// How many documents the words looked up may bring together, more or less. Rare words come
/// first, so the likeliest documents are among them however large the library is.
const MOST_FOUND: u32 = 1_200;
const MOST_LOOKED_UP: usize = 40;

/// What is kept of a document: places in the vocabulary, ascending, and how much there is of each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Telling {
    pub words: Vec<i32>,
    pub counts: Vec<i16>,
}

/// In how many documents of a library each word is.
#[derive(Debug, Clone, PartialEq)]
pub struct Frequencies {
    pub documents: u32,
    having: Vec<u16>,
}

impl Default for Frequencies {
    fn default() -> Self {
        Self {
            documents: 0,
            having: vec![0; BUCKETS],
        }
    }
}

impl Frequencies {
    pub fn add(&mut self, counts: &Sparse) {
        self.documents += 1;
        for (at, _) in counts {
            let n = &mut self.having[*at as usize];
            *n = n.saturating_add(1);
        }
    }

    pub fn rarity(&self) -> Rarity {
        Rarity::from_counts(self.having.iter().map(|n| u32::from(*n)), self.documents)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.having.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    pub fn from_bytes(documents: u32, bytes: &[u8]) -> Option<Self> {
        let having: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        (having.len() == BUCKETS).then_some(Self { documents, having })
    }
}

impl Telling {
    pub fn of(counts: &Sparse, rarity: &Rarity) -> Self {
        let mut heaviest: Vec<(f32, u32, f32)> = counts
            .iter()
            .map(|(at, n)| (n * rarity.at_first(*at), *at, *n))
            .collect();
        heaviest.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        heaviest.truncate(KEPT);
        heaviest.sort_unstable_by_key(|(_, at, _)| *at);
        Self {
            words: heaviest.iter().map(|(_, at, _)| *at as i32).collect(),
            counts: heaviest
                .iter()
                .map(|(_, _, n)| (n / STEP).min(f32::from(i16::MAX)) as i16)
                .collect(),
        }
    }

    /// Weighed by how rare each word is in the library.
    pub fn weigh(&self, rarity: &Rarity) -> Sparse {
        let words = self.words.iter().zip(&self.counts);
        let counts: Sparse = words
            .filter(|(at, _)| (0..BUCKETS as i32).contains(*at))
            .map(|(at, n)| (*at as u32, f32::from(*n) * STEP))
            .collect();
        rarity.weigh(&counts)
    }
}

/// The words of a weighed document that find others like it, the rarest first.
pub fn look_up(document: &Sparse, frequencies: &Frequencies) -> Vec<i32> {
    let mut words: Vec<(u16, u32)> = document
        .iter()
        .map(|(at, _)| (frequencies.having[*at as usize], *at))
        .filter(|(having, _)| *having > 1)
        .collect();
    words.sort_unstable();
    let mut found = 0;
    words
        .into_iter()
        .take(MOST_LOOKED_UP)
        .take_while(|(having, _)| {
            let enough = found >= MOST_FOUND;
            found += u32::from(*having);
            !enough
        })
        .map(|(_, at)| at as i32)
        .collect()
}

/// How alike two weighed documents are, from 0 to 1.
pub fn likeness(a: &Sparse, b: &Sparse) -> f32 {
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    let mut sum = 0.0;
    while let (Some((i, x)), Some((j, y))) = (a.peek(), b.peek()) {
        match i.cmp(j) {
            std::cmp::Ordering::Less => {
                a.next();
            }
            std::cmp::Ordering::Greater => {
                b.next();
            }
            std::cmp::Ordering::Equal => {
                sum += x * y;
                a.next();
                b.next();
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::features::{count, Paper};

    fn counts(text: &str) -> Sparse {
        count(&Paper {
            text: text.into(),
            ..Paper::default()
        })
    }

    #[test]
    fn papers_about_the_same_are_alike() {
        let texts = [
            "hợp đồng thuê nhà giữa bên cho thuê và bên thuê, giá thuê mỗi tháng",
            "hợp đồng thuê nhà, bên thuê đặt cọc hai tháng giá thuê",
            "đơn thuốc bệnh viện, uống ngày hai lần sau khi ăn",
            "đơn thuốc phòng khám, tái khám sau bảy ngày",
        ];
        let mut frequencies = Frequencies::default();
        let all: Vec<Sparse> = texts.iter().map(|t| counts(t)).collect();
        all.iter().for_each(|c| frequencies.add(c));
        let kept = Frequencies::from_bytes(4, &frequencies.to_bytes()).unwrap();
        assert_eq!(kept, frequencies);
        let rarity = frequencies.rarity();
        let all: Vec<Sparse> = all
            .iter()
            .map(|c| Telling::of(c, &rarity).weigh(&rarity))
            .collect();
        let near = likeness(&all[0], &all[1]);
        assert!(near > 4.0 * likeness(&all[0], &all[2]), "{near}");
        assert!(!look_up(&all[0], &frequencies).is_empty());
        assert!(near <= likeness(&all[0], &all[0]) && likeness(&all[0], &all[0]) <= 1.001);
    }

    #[test]
    fn words_that_are_everywhere_are_not_looked_up() {
        let mut frequencies = Frequencies::default();
        for n in 0..5_000 {
            frequencies.add(&vec![(1, 1.0), (2 + n / 10, 1.0)]);
        }
        let looked_up = look_up(&vec![(1, 0.5), (2, 0.5), (900, 0.5)], &frequencies);
        assert_eq!(looked_up, [2, 1]);
        let mut wide = Frequencies::default();
        for _ in 0..5_000 {
            wide.add(&vec![(1, 1.0), (2, 1.0)]);
        }
        assert_eq!(look_up(&vec![(1, 0.5), (2, 0.5)], &wide), [1]);
    }
}
