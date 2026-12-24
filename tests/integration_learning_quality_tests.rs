//! How well labels are learned, measured on made-up papers.
//!
//! The papers are synthetic: a small number of templates with invented names, numbers and OCR
//! mistakes. Real papers vary far more, so these numbers show that the method works and stays
//! within its limits, not how often it will be right in somebody's archive.
//!
//! `cargo test --release --test integration_learning_quality_tests -- --ignored --nocapture`

use std::collections::BTreeSet;
use std::time::Instant;

use readur::learning::features::{count, Paper, Sparse};
use readur::learning::labels::{learn, Lesson, Tested, Trust};
use readur::learning::model::Model;
use uuid::Uuid;

#[path = "support/papers.rs"]
mod papers;
use papers::{Dice, Made, KINDS};

/// Labels that follow a person or a place across all kinds of paper, and one without a pattern.
const CHILD: &str = "Gia Linh";
const HOUSE: &str = "Nhà Hàng Tre";
const WHIM: &str = "Quan trọng";

fn make(dice: &mut Dice) -> Made {
    let kind = dice.below(KINDS);
    let mut made = papers::paper(dice, kind);
    let rate = [0.0, 0.01, 0.03, 0.06][dice.below(4)];
    made.text = papers::scanned(dice, &made.text, rate);
    if matches!(kind, 9 | 10 | 17 | 18) && dice.chance(0.3) {
        made.text.push_str("\nHọ tên: Đỗ Gia Linh");
        made.labels.push(CHILD);
    }
    if matches!(kind, 3 | 4 | 6) && dice.chance(0.4) {
        made.text.push_str("\nĐịa chỉ: 45 phố Hàng Tre");
        made.labels.push(HOUSE);
    }
    if dice.chance(0.05) {
        made.labels.push(WHIM);
    }
    made
}

fn read(made: &Made) -> Paper {
    let some = |text: &str| (!text.is_empty()).then(|| text.to_string());
    Paper {
        name: made.name.clone(),
        issuer: some(&made.issuer),
        kind: some(made.kind),
        text: made.text.clone(),
    }
}

struct Measured {
    name: &'static str,
    tested: Tested,
    /// Right, wrong and missed on new papers: when sure, and when suggesting too.
    sure: [usize; 3],
    asked: [usize; 3],
}

fn precision([right, wrong, _]: [usize; 3]) -> f64 {
    right as f64 / (right + wrong).max(1) as f64
}

fn recall([right, _, missed]: [usize; 3]) -> f64 {
    right as f64 / (right + missed).max(1) as f64
}

/// Learns from `size` papers of which the user labelled the part `labelled`, forgetting one
/// label in thirty, and tries the model on 1,000 new ones.
fn measure(size: usize, labelled: f64) -> Vec<Measured> {
    let mut dice = Dice::new(2026);
    let library: Vec<Made> = (0..size).map(|_| make(&mut dice)).collect();
    let names: BTreeSet<&str> = library.iter().flat_map(|m| m.labels.clone()).collect();
    let names: Vec<&str> = names.into_iter().collect();
    let mut lessons: Vec<Lesson> = (0..names.len())
        .map(|i| Lesson {
            label_id: Uuid::from_u128(i as u128),
            ..Lesson::default()
        })
        .collect();
    let mut own = vec![false; size];
    for (i, made) in library.iter().enumerate() {
        if !dice.chance(labelled) {
            continue;
        }
        for label in made.labels.iter().filter(|_| dice.chance(0.97)) {
            let place = names.iter().position(|n| n == label).unwrap();
            lessons[place].given.push(i);
            own[i] = true;
        }
    }
    let counts: Vec<Sparse> = library.iter().map(|m| count(&read(m))).collect();
    let started = Instant::now();
    let (model, tested) = learn(counts, &own, &lessons);
    let bytes = model.to_bytes().unwrap();
    println!(
        "{size} papers, {:.0}% labelled: learned {} labels in {:?}, {} KB",
        labelled * 100.0,
        names.len(),
        started.elapsed(),
        bytes.len() / 1024
    );
    let model = Model::from_bytes(&bytes).unwrap();
    let mut all: Vec<Measured> = names
        .iter()
        .zip(tested)
        .map(|(name, tested)| Measured {
            name,
            tested,
            sure: [0; 3],
            asked: [0; 3],
        })
        .collect();
    for _ in 0..1000 {
        let made = make(&mut dice);
        let judged = model.suggest(&read(&made));
        for label in &mut all {
            let has = made.labels.contains(&label.name);
            let found = judged.iter().find(|j| j.label_id == label.tested.label_id);
            for (said, sums) in [
                (found.is_some_and(|j| j.sure), &mut label.sure),
                (found.is_some(), &mut label.asked),
            ] {
                match (said, has) {
                    (true, true) => sums[0] += 1,
                    (true, false) => sums[1] += 1,
                    (false, true) => sums[2] += 1,
                    (false, false) => {}
                }
            }
        }
    }
    all
}

#[test]
fn labels_it_is_sure_of_are_right() {
    let measured = measure(600, 1.0);
    let whim = measured.iter().find(|m| m.name == WHIM).unwrap();
    assert_ne!(whim.tested.trust, Trust::Sure);
    let sure: Vec<&Measured> = measured
        .iter()
        .filter(|m| m.tested.trust == Trust::Sure)
        .collect();
    assert!(sure.len() >= 10, "{} labels", sure.len());
    for label in sure {
        let right = precision(label.sure);
        assert!(right >= 0.9, "{}: {right}", label.name);
    }
}

#[test]
#[ignore = "a measurement; takes long without --release"]
fn quality_by_label() {
    for (size, labelled) in [(1000, 1.0), (3000, 0.3), (3000, 0.06)] {
        println!();
        let measured = measure(size, labelled);
        println!("label           examples  trust     by itself: P     R   suggested: P     R");
        for m in &measured {
            println!(
                "{:15} {:8}  {:9} {:>12.3} {:.3} {:>12.3} {:.3}",
                m.name,
                m.tested.examples,
                format!("{:?}", m.tested.trust),
                precision(m.sure),
                recall(m.sure),
                precision(m.asked),
                recall(m.asked)
            );
        }
    }
}
