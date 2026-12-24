//! A document as numbers a linear model can weigh: how often each word, pair of words, issuer and
//! kind of paper is in it. Words are hashed into a vocabulary of fixed size, so it never grows
//! and two versions of it never have to be matched.

use std::collections::HashMap;

use super::words::{hash, words, Word};

/// Places in the vocabulary. Words that share one are rare enough not to matter.
pub const BUCKETS: usize = 1 << 18;
/// Words read of one document.
const MAX_WORDS: usize = 4_000;
/// The first page, more or less: it says what a paper is, so it counts double.
const HEAD_WORDS: usize = 400;
const HEAD: f32 = 2.0;
/// The name, issuer and kind are a handful of words against the hundreds of the text.
const NAME: f32 = 2.0;
const ISSUER: f32 = 6.0;
const KIND: f32 = 6.0;

/// What is known of a document that says which labels it should have.
#[derive(Debug, Clone, Default)]
pub struct Paper {
    pub name: String,
    pub issuer: Option<String>,
    pub kind: Option<String>,
    pub text: String,
}

/// Weights by place in the vocabulary, in ascending order.
pub type Sparse = Vec<(u32, f32)>;

/// Calls `f` with the place, the weight and the words themselves of everything in a document.
fn each<'a>(paper: &'a Paper, mut f: impl FnMut(u32, f32, &'a str)) {
    let place = |field: &str, word: &str| (hash(&[field, word]) % BUCKETS as u64) as u32;
    each_word(&paper.text, |i, word, shown| {
        let weight = if i < HEAD_WORDS { HEAD } else { 1.0 };
        f(place("text", word), weight, shown);
    });
    let name = paper.name.rsplit_once('.').map_or(&*paper.name, |n| n.0);
    each_word(name, |_, word, shown| {
        f(place("name", word), NAME, shown);
        f(place("text", word), 1.0, shown);
    });
    for (field, value, weight) in [
        ("issuer", &paper.issuer, ISSUER),
        ("kind", &paper.kind, KIND),
    ] {
        if let Some(value) = value.as_deref().filter(|v| !v.trim().is_empty()) {
            let plain = crate::utils::accents::plain_words(value);
            f(place(field, &plain), weight, value);
        }
    }
}

/// Calls `f` with the position, the plain form and the printed form of every word and of every
/// two words that stand side by side.
fn each_word<'a>(text: &'a str, mut f: impl FnMut(usize, &str, &'a str)) {
    let found = words(text, MAX_WORDS);
    let mut before: Option<&Word> = None;
    for (i, word) in found.iter().enumerate() {
        let shown = &text[word.start..word.end];
        if word.is_number() {
            f(i, &word.shape(), shown);
            before = None;
            continue;
        }
        f(i, &word.plain, shown);
        if let Some(first) = before.filter(|b| beside(&text[b.end..word.start])) {
            let pair = format!("{} {}", first.plain, word.plain);
            f(i, &pair, &text[first.start..word.end]);
        }
        before = Some(word);
    }
}

/// Whether what is between two words does not part them.
fn beside(between: &str) -> bool {
    between.chars().all(|c| c.is_whitespace() || c == '_')
}

/// How much of each word there is. Many repeats of a word count for little more than a few.
pub fn count(paper: &Paper) -> Sparse {
    let mut sums: HashMap<u32, f32> = HashMap::new();
    each(paper, |at, weight, _| {
        *sums.entry(at).or_default() += weight;
    });
    let mut counts: Sparse = sums.into_iter().map(|(at, n)| (at, n.ln_1p())).collect();
    counts.sort_unstable_by_key(|(at, _)| *at);
    counts
}

/// The words of a document at the places asked for, as they are first printed.
pub fn printed(paper: &Paper, wanted: &[u32]) -> HashMap<u32, String> {
    let mut found = HashMap::new();
    each(paper, |at, _, shown| {
        if wanted.contains(&at) {
            found.entry(at).or_insert_with(|| tidy(shown));
        }
    });
    found
}

/// Words on one line and in small letters, except short names in capitals such as EVN.
fn tidy(shown: &str) -> String {
    let word = |w: &str| {
        let letters = w.chars().count();
        if letters <= 5 && letters > 1 && w.is_ascii() && *w == w.to_uppercase() {
            w.to_string()
        } else {
            w.to_lowercase()
        }
    };
    let words = shown.split(|c: char| c.is_whitespace() || c == '_');
    let words: Vec<String> = words.filter(|w| !w.is_empty()).map(word).collect();
    words.join(" ")
}

/// How telling each word is: the fewer documents have it, the more.
#[derive(Debug, Clone, PartialEq)]
pub struct Rarity {
    /// By place, in steps of 1/[`STEPS`]; 0 for words that were in fewer than two documents, of
    /// which nothing can be learned.
    steps: Vec<u8>,
}

const STEPS: f32 = 20.0;
/// A document with next to no known words must not pass for a strong case of the few it has.
const LEAST_LENGTH: f32 = 15.0;

fn rarity(having: u32, documents: u32) -> f32 {
    ((1.0 + documents as f32) / (1.0 + having as f32)).ln() + 1.0
}

impl Rarity {
    pub fn of(documents: &[Sparse]) -> Self {
        let mut having = vec![0u32; BUCKETS];
        for (at, _) in documents.iter().flatten() {
            having[*at as usize] += 1;
        }
        Self::from_counts(having.into_iter(), documents.len() as u32)
    }

    /// From the number of documents each word is in, of `documents` in all.
    pub fn from_counts(having: impl Iterator<Item = u32>, documents: u32) -> Self {
        let step = |n: u32| match n {
            0 | 1 => 0,
            n => (rarity(n, documents) * STEPS).round() as u8,
        };
        Self {
            steps: having.map(step).collect(),
        }
    }

    /// How telling a word is when choosing what to keep of a new document: one that no other
    /// document has may be in the next.
    pub fn at_first(&self, at: u32) -> f32 {
        match self.steps[at as usize] {
            0 => 5.0,
            step => f32::from(step) / STEPS,
        }
    }

    pub fn from_steps(steps: Vec<u8>) -> Option<Self> {
        (steps.len() == BUCKETS).then_some(Self { steps })
    }

    pub fn steps(&self) -> &[u8] {
        &self.steps
    }

    /// The document as the model weighs it: known words only, rare ones first, long documents no
    /// heavier than short ones.
    pub fn weigh(&self, counts: &Sparse) -> Sparse {
        let mut weighed: Sparse = counts
            .iter()
            .map(|(at, n)| (*at, n * f32::from(self.steps[*at as usize]) / STEPS))
            .filter(|(_, w)| *w > 0.0)
            .collect();
        let length = weighed.iter().map(|(_, w)| w * w).sum::<f32>().sqrt();
        for (_, w) in &mut weighed {
            *w /= length.max(LEAST_LENGTH);
        }
        weighed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(name: &str, text: &str) -> Paper {
        Paper {
            name: name.into(),
            text: text.into(),
            ..Paper::default()
        }
    }

    #[test]
    fn accents_and_capitals_make_no_difference() {
        let a = count(&paper("a.pdf", "HOÁ ĐƠN tiền điện 1.250.000"));
        let b = count(&paper("a.txt", "hoa don tien dien 9.310.500"));
        assert_eq!(a, b);
    }

    #[test]
    fn a_word_in_the_name_is_known_from_the_text() {
        let name = count(&paper("tien_dien.pdf", ""));
        let text = count(&paper("", "tiền điện"));
        assert!(text.iter().all(|(at, _)| name.iter().any(|(n, _)| n == at)));
    }

    #[test]
    fn words_come_back_as_they_were_printed() {
        let paper = paper("", "TẬP ĐOÀN EVN thu TIỀN  ĐIỆN");
        let counts = count(&paper);
        let places: Vec<u32> = counts.iter().map(|(at, _)| *at).collect();
        let words = printed(&paper, &places);
        assert!(words.values().any(|w| w == "tiền điện"));
        assert!(words.values().any(|w| w == "EVN"));
    }

    #[test]
    fn one_known_word_does_not_fill_a_document() {
        let documents: Vec<Sparse> = (0..4).map(|_| count(&paper("", "hợp đồng thuê"))).collect();
        let rarity = Rarity::of(&documents);
        let weighed = rarity.weigh(&count(&paper("", "hợp zzz yyy")));
        assert_eq!(weighed.len(), 1);
        assert!(weighed[0].1 < 0.3);
    }
}
