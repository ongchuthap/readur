//! What was learned, small enough to keep in the database, and what it says of a document.

use std::io::{Read, Write};

use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use uuid::Uuid;

use super::classifier::Linear;
use super::features::{count, printed, Paper, Rarity, Sparse, BUCKETS};

/// Raise it when words are hashed or weighed in another way. A model of another version is not
/// read, and learned anew.
pub const VERSION: u8 = 1;
/// Words kept for each label; the rest weigh next to nothing.
const KEPT: usize = 6_000;
/// Words given as the reason for a label.
const REASONS: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub rarity: Rarity,
    pub labels: Vec<LabelModel>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LabelModel {
    pub label_id: Uuid,
    bias: f32,
    /// By place in the vocabulary, in steps of `step`.
    weights: Vec<(u32, i16)>,
    step: f32,
    /// The score from which on it is right often enough to act by itself.
    sure: Option<f32>,
    /// The score from which on it is worth asking.
    ask: Option<f32>,
}

/// A label the model would give a document.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    pub label_id: Uuid,
    /// It is right often enough to be given without asking.
    pub sure: bool,
    /// How far the score is above the least that is worth asking.
    pub margin: f32,
    /// The words of the document that spoke most for it.
    pub because: Vec<String>,
}

impl LabelModel {
    pub fn new(label_id: Uuid, linear: &Linear, sure: Option<f32>, ask: Option<f32>) -> Self {
        let mut kept: Vec<(u32, f32)> = (0u32..).zip(linear.weights.iter().copied()).collect();
        kept.retain(|(_, w)| *w != 0.0);
        if kept.len() > KEPT {
            kept.select_nth_unstable_by(KEPT, |a, b| b.1.abs().total_cmp(&a.1.abs()));
            kept.truncate(KEPT);
            kept.sort_unstable_by_key(|(at, _)| *at);
        }
        let largest = kept.iter().fold(0f32, |max, (_, w)| max.max(w.abs()));
        let step = (largest / f32::from(i16::MAX)).max(f32::MIN_POSITIVE);
        let weights = kept.into_iter().map(|(at, w)| (at, (w / step) as i16));
        Self {
            label_id,
            bias: linear.bias,
            weights: weights.collect(),
            step,
            sure,
            ask,
        }
    }

    /// The part each word of the document has in the score, for those that have any.
    fn parts<'a>(&'a self, document: &'a Sparse) -> impl Iterator<Item = (u32, f32)> + 'a {
        document.iter().filter_map(|(at, n)| {
            let found = self.weights.binary_search_by_key(at, |(at, _)| *at).ok()?;
            Some((*at, f32::from(self.weights[found].1) * self.step * n))
        })
    }

    fn judge(&self, document: &Sparse) -> Option<Judged> {
        let score = self.bias + self.parts(document).map(|(_, part)| part).sum::<f32>();
        let margin = score - self.ask?;
        (margin >= 0.0).then(|| Judged {
            label_id: self.label_id,
            sure: self.sure.is_some_and(|sure| score >= sure),
            margin,
            because: Vec::new(),
        })
    }
}

impl Model {
    /// The labels a document should have, the surest first, without reasons.
    pub fn judge(&self, counts: &Sparse) -> Vec<Judged> {
        let document = self.rarity.weigh(counts);
        let mut judged: Vec<Judged> = self
            .labels
            .iter()
            .filter_map(|label| label.judge(&document))
            .collect();
        judged.sort_by(|a, b| {
            (b.sure, b.margin)
                .partial_cmp(&(a.sure, a.margin))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        judged
    }

    /// The labels a document should have, the surest first, and the words that say so.
    pub fn suggest(&self, paper: &Paper) -> Vec<Judged> {
        let counts = count(paper);
        let mut judged = self.judge(&counts);
        if judged.is_empty() {
            return judged;
        }
        let document = self.rarity.weigh(&counts);
        for judged in &mut judged {
            let label = self.labels.iter().find(|l| l.label_id == judged.label_id);
            let mut parts: Vec<_> = label.iter().flat_map(|l| l.parts(&document)).collect();
            parts.retain(|(_, part)| *part > 0.0);
            parts.sort_by(|a, b| b.1.total_cmp(&a.1));
            parts.truncate(REASONS * 5);
            judged.because = reasons(paper, &parts);
        }
        judged
    }

    pub fn to_bytes(&self) -> std::io::Result<Vec<u8>> {
        let mut out = DeflateEncoder::new(vec![VERSION], Compression::default());
        out.write_all(self.rarity.steps())?;
        out.write_all(&(self.labels.len() as u32).to_le_bytes())?;
        for label in &self.labels {
            out.write_all(label.label_id.as_bytes())?;
            // A score is always a number, so "not a number" can stand for none.
            for number in [
                label.bias,
                label.step,
                label.sure.unwrap_or(f32::NAN),
                label.ask.unwrap_or(f32::NAN),
            ] {
                out.write_all(&number.to_le_bytes())?;
            }
            out.write_all(&(label.weights.len() as u32).to_le_bytes())?;
            for (at, _) in &label.weights {
                out.write_all(&at.to_le_bytes())?;
            }
            for (_, weight) in &label.weights {
                out.write_all(&weight.to_le_bytes())?;
            }
        }
        out.finish()
    }

    /// `None` for a model of another version, or one that cannot be read.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (VERSION, packed) = bytes.split_first().map(|(v, rest)| (*v, rest))? else {
            return None;
        };
        let mut from = DeflateDecoder::new(packed);
        let mut steps = vec![0; BUCKETS];
        from.read_exact(&mut steps).ok()?;
        let rarity = Rarity::from_steps(steps)?;
        let labels = u32::from_le_bytes(take(&mut from)?);
        let labels = (0..labels)
            .map(|_| read_label(&mut from))
            .collect::<Option<_>>()?;
        Some(Self { rarity, labels })
    }
}

fn take<const N: usize>(from: &mut impl Read) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn read_label(from: &mut impl Read) -> Option<LabelModel> {
    let label_id = Uuid::from_bytes(take(from)?);
    let mut number = || take(from).map(f32::from_le_bytes);
    let (bias, step, sure, ask) = (number()?, number()?, number()?, number()?);
    let count = u32::from_le_bytes(take(from)?) as usize;
    if count > KEPT {
        return None;
    }
    let places: Vec<u32> = (0..count)
        .map(|_| take(from).map(u32::from_le_bytes))
        .collect::<Option<_>>()?;
    let weights: Vec<i16> = (0..count)
        .map(|_| take(from).map(i16::from_le_bytes))
        .collect::<Option<_>>()?;
    let known = |score: f32| (!score.is_nan()).then_some(score);
    Some(LabelModel {
        label_id,
        bias,
        weights: places.into_iter().zip(weights).collect(),
        step,
        sure: known(sure),
        ask: known(ask),
    })
}

/// The heaviest words as printed. A bare number says nothing, and neither does a pair that has a
/// word already named, unless it completes it: "điện" becomes "tiền điện".
fn reasons(paper: &Paper, parts: &[(u32, f32)]) -> Vec<String> {
    let places: Vec<u32> = parts.iter().map(|(at, _)| *at).collect();
    let printed = printed(paper, &places);
    let plain = crate::utils::accents::plain_words;
    let mut named: Vec<(String, &String)> = Vec::new();
    for shown in places.iter().filter_map(|at| printed.get(at)) {
        let word = plain(shown);
        if !word.chars().any(char::is_alphabetic) || word.chars().count() < 2 {
            continue;
        }
        let has = |words: &str, one: &str| words.split(' ').any(|w| w == one);
        let known: Vec<usize> = (0..named.len())
            .filter(|i| word.split(' ').any(|w| has(&named[*i].0, w)))
            .collect();
        if known.is_empty() {
            if named.len() < REASONS {
                named.push((word, shown));
            }
        } else if known.iter().all(|i| !named[*i].0.contains(' ')) {
            named[known[0]] = (word, shown);
            for i in known[1..].iter().rev() {
                named.remove(*i);
            }
        }
    }
    named.into_iter().map(|(_, shown)| shown.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(text: &str) -> Paper {
        Paper {
            text: text.into(),
            ..Paper::default()
        }
    }

    fn model(known: &Paper) -> Model {
        let counts = count(known);
        let telling = ["hoá đơn", "tiền điện"].map(|words| count(&paper(words)));
        let mut linear = Linear {
            weights: vec![0.0; BUCKETS],
            bias: -0.5,
        };
        counts
            .iter()
            .for_each(|(at, _)| linear.weights[*at as usize] = 1.0);
        for (at, _) in telling.iter().flatten() {
            linear.weights[*at as usize] = 2.0;
        }
        let label = LabelModel::new(Uuid::from_u128(7), &linear, None, Some(0.0));
        Model {
            rarity: Rarity::of(&[counts.clone(), counts]),
            labels: vec![label],
        }
    }

    #[test]
    fn a_model_survives_the_database() {
        let known = paper("hoá đơn tiền điện EVN");
        let model = model(&known);
        let bytes = model.to_bytes().unwrap();
        assert_eq!(Model::from_bytes(&bytes).unwrap(), model);
        assert!(Model::from_bytes(&bytes[..bytes.len() / 2]).is_none());
        assert!(Model::from_bytes(&[VERSION + 1]).is_none() && Model::from_bytes(&[]).is_none());
    }

    #[test]
    fn reasons_are_words_of_the_document() {
        let known = paper("hoá đơn tiền điện EVN");
        let judged = model(&known).suggest(&paper("TIỀN ĐIỆN tháng 3 của EVN, Hoá Đơn 7"));
        assert!(!judged[0].sure);
        let mut because = judged[0].because.clone();
        because.sort();
        assert_eq!(because, ["EVN", "hoá đơn", "tiền điện"]);
    }
}
