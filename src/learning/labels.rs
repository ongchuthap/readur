//! Learns one model for each label from the documents that have it, and finds out on documents
//! kept back how far each model can be trusted.

use uuid::Uuid;

use super::classifier::{Example, Linear};
use super::features::{Rarity, Sparse};
use super::model::{LabelModel, Model};
use super::words::mix;

/// Fewer examples show nothing.
pub const LEAST_EXAMPLES: usize = 6;
/// What a label is not has to be known as well.
pub const LEAST_OTHERS: usize = 6;
/// The part of a label's own labelling that has to be right.
pub const SURE: f32 = 0.9;
/// The part of suggestions that has to be right.
const WORTH_ASKING: f32 = 0.5;
/// Parts the examples are split in; each is judged by a model that has not seen it.
const FOLDS: usize = 5;
/// The user may just not have come to a document without any label of theirs, so it says little,
/// and all of them together no more than this many times what the examples say. Ten bills labelled
/// out of a hundred are still learned; a label without a pattern is not.
const UNLABELLED: f32 = 0.3;
const ALL_UNLABELLED: f32 = 5.0;
/// The user looked at it, and gave it other labels.
const LOOKED_AT: f32 = 1.0;
/// The user looked at it and said no.
const REFUSED: f32 = 3.0;
/// A few examples are heard among thousands of others, but do not drown them in turn.
const HEAVIEST: f32 = 30.0;
/// Labels learned at the same time; the rest of the machine is for the user.
const THREADS: usize = 2;

/// The documents one label can be learned from, as positions in the list of all.
#[derive(Debug, Clone, Default)]
pub struct Lesson {
    pub label_id: Uuid,
    /// Given or confirmed by the user.
    pub given: Vec<usize>,
    /// Taken off or refused by the user.
    pub refused: Vec<usize>,
    /// Given by something else and not confirmed: says nothing either way.
    pub unsure: Vec<usize>,
}

/// How far a label can be trusted.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// Too few examples.
    TooFew,
    /// Learned, but wrong too often to say anything.
    Silent,
    Suggests,
    /// Right often enough to act by itself.
    Sure,
}

/// How a label did on documents its model had not seen.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tested {
    pub label_id: Uuid,
    pub trust: Trust,
    pub examples: usize,
    /// Of the documents it would label, the part that has the label. What it would label is what
    /// it does by itself when it is sure, and what it suggests otherwise.
    pub precision: Option<f32>,
    /// Of the documents that have the label, the part it finds.
    pub recall: Option<f32>,
    /// Documents without any label of the user's that it would label as well: for those nobody
    /// knows whether that is right, so they are not in the precision.
    pub others: usize,
}

/// Learns every label of `lessons` from `documents`; `labelled` tells which of them have any
/// label of the user's own.
pub fn learn(
    documents: Vec<Sparse>,
    labelled: &[bool],
    lessons: &[Lesson],
) -> (Model, Vec<Tested>) {
    let rarity = Rarity::of(&documents);
    let vectors: Vec<Sparse> = documents.into_iter().map(|d| rarity.weigh(&d)).collect();
    let mut results: Vec<Option<(Option<LabelModel>, Tested)>> = vec![None; lessons.len()];
    let mut order: Vec<usize> = (0..lessons.len()).collect();
    // Neighbours are of like size, so taking turns gives each thread as much to do.
    order.sort_by_key(|i| std::cmp::Reverse(lessons[*i].given.len()));
    std::thread::scope(|scope| {
        let turns = (0..THREADS).map(|t| order.iter().copied().skip(t).step_by(THREADS));
        let threads: Vec<_> = turns
            .map(|mine| {
                let (mine, vectors): (Vec<usize>, _) = (mine.collect(), &vectors);
                scope.spawn(move || {
                    let learned = |i: usize| (i, learn_label(vectors, labelled, &lessons[i]));
                    mine.into_iter().map(learned).collect::<Vec<_>>()
                })
            })
            .collect();
        for thread in threads {
            for (i, learned) in thread.join().expect("learning does not panic") {
                results[i] = Some(learned);
            }
        }
    });
    let (models, tested): (Vec<_>, Vec<_>) = results.into_iter().flatten().unzip();
    let labels = models.into_iter().flatten().collect();
    (Model { rarity, labels }, tested)
}

fn learn_label(
    vectors: &[Sparse],
    labelled: &[bool],
    lesson: &Lesson,
) -> (Option<LabelModel>, Tested) {
    let mut tested = Tested {
        label_id: lesson.label_id,
        trust: Trust::TooFew,
        examples: lesson.given.len(),
        precision: None,
        recall: None,
        others: 0,
    };
    let examples = examples(vectors, labelled, lesson);
    let others = examples.len() - lesson.given.len();
    if lesson.given.len() < LEAST_EXAMPLES || others < LEAST_OTHERS {
        return (None, tested);
    }
    let judged = judge(&examples);
    // One that looks the same but has no label was more likely forgotten than left out.
    let doubt = |e: &Example<'_>| {
        if e.yes || e.weight >= LOOKED_AT {
            1.0
        } else {
            UNLABELLED
        }
    };
    let sure = threshold(&judged, doubt, SURE);
    let ask = threshold(
        &judged,
        |e| if e.yes { 1.0 } else { e.weight.min(1.0) },
        WORTH_ASKING,
    );
    let ask = match (sure, ask) {
        (Some(sure), Some(ask)) => Some(ask.min(sure)),
        (sure, ask) => ask.or(sure),
    };
    let Some(shown) = sure.or(ask) else {
        tested.trust = Trust::Silent;
        return (None, tested);
    };
    tested.trust = if sure.is_some() {
        Trust::Sure
    } else {
        Trust::Suggests
    };
    let found = || {
        judged
            .iter()
            .map_while(|(score, e)| (*score >= shown).then_some(e))
    };
    let right = found().filter(|e| e.yes).count();
    let wrong = found().filter(|e| !e.yes && e.weight >= LOOKED_AT).count();
    tested.precision = Some(right as f32 / (right + wrong).max(1) as f32);
    tested.recall = Some(right as f32 / lesson.given.len() as f32);
    tested.others = found().count() - right - wrong;
    let linear = Linear::train(&balanced(&examples));
    let model = LabelModel::new(lesson.label_id, &linear, sure, ask);
    (Some(model), tested)
}

fn examples<'a>(vectors: &'a [Sparse], labelled: &[bool], lesson: &Lesson) -> Vec<Example<'a>> {
    let unlabelled = labelled.iter().filter(|own| !**own).count().max(1);
    let least = ALL_UNLABELLED * lesson.given.len() as f32 / unlabelled as f32;
    let least = least.min(UNLABELLED);
    let mut weights: Vec<f32> = labelled
        .iter()
        .map(|own| if *own { LOOKED_AT } else { least })
        .collect();
    for (documents, weight) in [
        (&lesson.unsure, 0.0),
        (&lesson.refused, REFUSED),
        (&lesson.given, LOOKED_AT),
    ] {
        documents.iter().for_each(|d| weights[*d] = weight);
    }
    let mut yes = vec![false; vectors.len()];
    lesson.given.iter().for_each(|d| yes[*d] = true);
    vectors
        .iter()
        .zip(yes)
        .zip(weights)
        .filter(|(_, weight)| *weight > 0.0)
        .map(|((vector, yes), weight)| Example {
            vector,
            yes,
            weight,
        })
        .collect()
}

/// The examples with both sides equally heavy, within reason.
fn balanced<'a>(examples: &[Example<'a>]) -> Vec<Example<'a>> {
    let sum = |yes: bool| -> f32 {
        let side = examples.iter().filter(|e| e.yes == yes);
        side.map(|e| e.weight).sum()
    };
    let heavier = (sum(false) / sum(true).max(1.0)).clamp(1.0, HEAVIEST);
    let mut balanced = examples.to_vec();
    for example in balanced.iter_mut().filter(|e| e.yes) {
        example.weight *= heavier;
    }
    balanced
}

/// The score of every example from a model that was trained without it, highest first.
fn judge<'a>(examples: &[Example<'a>]) -> Vec<(f32, Example<'a>)> {
    let mut order: Vec<usize> = (0..examples.len()).collect();
    order.sort_unstable_by_key(|i| (examples[*i].yes, mix(*i as u64 + 1)));
    let mut fold = vec![0; examples.len()];
    for (turn, i) in order.into_iter().enumerate() {
        fold[i] = turn % FOLDS;
    }
    let mut judged = Vec::with_capacity(examples.len());
    for f in 0..FOLDS {
        let (kept, seen): (Vec<_>, Vec<_>) =
            examples.iter().zip(&fold).partition(|(_, own)| **own == f);
        let seen: Vec<Example<'_>> = seen.into_iter().map(|(e, _)| e.clone()).collect();
        let model = Linear::train(&balanced(&seen));
        judged.extend(
            kept.into_iter()
                .map(|(e, _)| (model.score(e.vector), e.clone())),
        );
    }
    judged.sort_by(|a, b| b.0.total_cmp(&a.0));
    judged
}

/// The score from which on `wanted` of the examples are right and most of them are found. One
/// more right and one more wrong are assumed, so that a few lucky hits prove nothing: 9 in 10
/// takes 8 without a mistake.
fn threshold(
    judged: &[(f32, Example<'_>)],
    weight: impl Fn(&Example<'_>) -> f32,
    wanted: f32,
) -> Option<f32> {
    let all: f32 = judged
        .iter()
        .filter(|(_, e)| e.yes)
        .map(|(_, e)| weight(e))
        .sum();
    let (mut right, mut wrong) = (1.0, 1.0);
    let mut best: Option<(f32, f32)> = None;
    for (i, (score, example)) in judged.iter().enumerate() {
        if example.yes {
            right += weight(example);
        } else {
            wrong += weight(example);
        }
        let next = judged.get(i + 1).map_or(score - 1.0, |n| n.0);
        // Being right counts twice as much as finding all (the F-measure with beta 1/2).
        let worth = 1.25 * right / (right + wrong + 0.25 * all);
        let enough = right / (right + wrong) >= wanted;
        if enough && next < *score && best.is_none_or(|(most, _)| worth > most) {
            best = Some((worth, (score + next) / 2.0));
        }
    }
    best.map(|(_, score)| score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::features::{count, Paper};

    fn paper(text: String) -> Sparse {
        count(&Paper {
            name: "scan.pdf".into(),
            text,
            ..Paper::default()
        })
    }

    /// `n` papers about electricity, then `n` about schools, with some words of their own.
    fn documents(n: usize) -> Vec<Sparse> {
        let own = |i: usize| {
            format!(
                "trang {} số {}",
                ["một", "hai", "ba"][i % 3],
                ["bốn", "năm"][i % 2]
            )
        };
        let bills = (0..n).map(|i| paper(format!("hoá đơn tiền điện sinh hoạt EVN {}", own(i))));
        let schools = (0..n).map(|i| paper(format!("học bạ học sinh trường tiểu học {}", own(i))));
        bills.chain(schools).collect()
    }

    fn lesson(given: Vec<usize>) -> Lesson {
        Lesson {
            label_id: Uuid::from_u128(1),
            given,
            ..Lesson::default()
        }
    }

    #[test]
    fn a_clear_label_is_learned_and_trusted() {
        let documents = documents(12);
        let (model, tested) = learn(documents.clone(), &[true; 24], &[lesson((0..12).collect())]);
        assert_eq!(tested[0].trust, Trust::Sure, "{tested:?}");
        let bill = model.judge(&paper("Tiền điện tháng này của EVN".into()));
        assert!(bill[0].sure, "{bill:?}");
        assert!(model.judge(&paper("học sinh lớp một".into())).is_empty());
    }

    #[test]
    fn few_examples_are_not_learned_from_and_not_trusted_too_soon() {
        let documents = documents(12);
        let labelled = [true; 24];
        let trust = |n| learn(documents.clone(), &labelled, &[lesson((0..n).collect())]).1[0].trust;
        assert_eq!(trust(5), Trust::TooFew);
        let seven = Lesson {
            unsure: (7..12).collect(),
            ..lesson((0..7).collect())
        };
        assert_eq!(
            learn(documents.clone(), &labelled, &[seven]).1[0].trust,
            Trust::Suggests
        );
    }

    #[test]
    fn a_few_examples_of_many_are_enough_to_ask() {
        let mut documents = documents(120);
        documents.drain(30..120);
        let own: Vec<bool> = (0..150).map(|i| i < 7).collect();
        let (_, tested) = learn(documents, &own, &[lesson((0..7).collect())]);
        let Tested { trust, others, .. } = tested[0];
        assert_eq!(trust, Trust::Suggests, "{tested:?}");
        assert!((18..=23).contains(&others), "{tested:?}");
    }

    #[test]
    fn a_few_forgotten_documents_do_not_spoil_a_label() {
        let documents = documents(20);
        let own: Vec<bool> = (0..40).map(|i| !(17..20).contains(&i)).collect();
        let (_, tested) = learn(documents, &own, &[lesson((0..17).collect())]);
        assert_eq!(
            (tested[0].trust, tested[0].others),
            (Trust::Sure, 3),
            "{tested:?}"
        );
    }

    #[test]
    fn a_label_without_a_pattern_never_acts() {
        let documents = documents(40);
        let every_third = (0..80).filter(|i| mix(*i as u64 + 9) % 3 == 0).collect();
        let (model, tested) = learn(documents.clone(), &[true; 80], &[lesson(every_third)]);
        assert_ne!(tested[0].trust, Trust::Sure, "{tested:?}");
        assert!(documents
            .iter()
            .all(|d| model.judge(d).iter().all(|j| !j.sure)));
    }

    #[test]
    fn what_a_machine_labelled_is_no_example() {
        let documents = documents(12);
        let lesson = Lesson {
            unsure: (0..12).collect(),
            ..lesson(Vec::new())
        };
        let (model, tested) = learn(documents.clone(), &[false; 24], &[lesson]);
        assert_eq!((tested[0].trust, tested[0].examples), (Trust::TooFew, 0));
        assert!(model.labels.is_empty());
    }
}
