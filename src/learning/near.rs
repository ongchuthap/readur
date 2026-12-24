//! Whether two texts are the same paper read twice: scanned again, or a scan and the file it was
//! printed from. Two papers of one form are not, however alike they are, so what counts is what
//! tells papers apart: their numbers, dates, amounts and names. A difference that recognition
//! makes is none, as long as there are no more of them than its other mistakes explain.

use std::collections::{HashMap, HashSet};

use super::words::{hash, mix, Word};

/// Words read of one document.
pub const MAX_WORDS: usize = 20_000;
/// Shorter texts are too alike by chance.
pub const LEAST_WORDS: usize = 40;
/// Bands of rows: two texts that share four pairs of words in ten meet in one band or more
/// nine times in ten, two that share one in ten hardly ever.
const BANDS: usize = 40;
const ROWS: usize = 3;
/// Loose letters are what is left of a text that could not be read.
const MOST_LETTERS: f32 = 0.35;

/// What is kept of a text to find others like it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Print {
    /// Texts that are nearly the same have at least one of these in common.
    pub bands: Vec<i32>,
    /// Its numbers, hashed.
    pub marks: Vec<i32>,
}

/// `None` for a text too short or too badly read to compare.
pub fn print(words: &[Word]) -> Option<Print> {
    let plain = || words.iter().filter(|w| !w.is_number());
    let letters = plain().filter(|w| w.plain.len() == 1).count();
    if plain().count() < LEAST_WORDS || letters as f32 > MOST_LETTERS * words.len() as f32 {
        return None;
    }
    // Numbers differ between readings more than words do, so any number is the same here.
    let names: Vec<String> = words
        .iter()
        .map(|w| match w.is_number() {
            true => "#".to_string(),
            false => w.plain.replace(['i', 'l'], "l"),
        })
        .collect();
    let pairs: HashSet<u64> = names.windows(2).map(|w| hash(&[&w[0], &w[1]])).collect();
    let least = |seed: usize| {
        let seed = mix(seed as u64 + 1);
        pairs.iter().map(|p| mix(p ^ seed)).min().unwrap_or(0)
    };
    let band = |b: usize| {
        let rows = (0..ROWS).map(|r| least(b * ROWS + r));
        rows.fold(b as u64, |state, row| mix(state ^ row)) as i32
    };
    let marks: HashSet<i32> = words
        .iter()
        .filter(|w| w.is_number())
        .map(|w| hash(&[&number(&w.plain)]) as i32)
        .collect();
    let mut marks: Vec<i32> = marks.into_iter().collect();
    marks.sort_unstable();
    Some(Print {
        bands: (0..BANDS).map(band).collect(),
        marks,
    })
}

/// The part of the numbers two texts have in common. Both lists are sorted.
pub fn shared(a: &[i32], b: &[i32]) -> f32 {
    let common = a.iter().filter(|m| b.binary_search(m).is_ok()).count();
    common as f32 / (a.len() + b.len() - common).max(1) as f32
}

/// A number as compared: without the marks inside it or a unit after it, and with the letters
/// that recognition takes for digits as digits.
fn number(plain: &str) -> String {
    let digit = |c: char| match c {
        'o' => '0',
        'l' | 'i' => '1',
        'z' => '2',
        's' => '5',
        'b' => '8',
        c => c,
    };
    let kept: String = plain
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(digit)
        .collect();
    let bare = kept.trim_end_matches(['d', 'v', 'n']);
    if bare.is_empty() {
        kept
    } else {
        bare.to_string()
    }
}

/// The number a paper has of its own, as offices write it at the head: "125/QĐ-UBND".
fn own_number(words: &[Word]) -> Option<&str> {
    const HEAD: usize = 80;
    let of_office = |w: &&Word| {
        w.plain.split_once('/').is_some_and(|(digits, office)| {
            digits.chars().all(char::is_numeric) && office.chars().any(char::is_alphabetic)
        })
    };
    let found = words.iter().take(HEAD).find(of_office)?;
    Some(&found.plain)
}

/// Digits and letters recognition takes for each other.
const ALIKE: [&str; 16] = [
    "0689", "17l4", "27", "38", "35", "56", "il1t", "o0ac", "ce", "eo", "nhr", "hb", "uv", "mn",
    "gq9", "tf",
];

fn alike(a: char, b: char) -> bool {
    a == b || ALIKE.iter().any(|set| set.contains(a) && set.contains(b))
}

/// How many letters have to change to make one word of the other; `most` when it is more.
fn changes(a: &[char], b: &[char], most: usize) -> usize {
    if a.len().abs_diff(b.len()) >= most {
        return most;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let same = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = same.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()].min(most)
}

/// Whether one word may be the other read wrong.
fn slip(a: &[char], b: &[char]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.len() == long.len() {
        let differ = short.iter().zip(long).filter(|(x, y)| x != y);
        let alike = differ.clone().all(|(x, y)| alike(*x, *y));
        if alike && differ.count() <= 1 + short.len() / 4 {
            return true;
        }
    }
    let digits = short.iter().filter(|c| c.is_numeric()).count();
    if digits * 2 > short.len() {
        // A digit lost or doubled, or a word grown onto the number; another digit is another
        // number.
        return short.len() >= 4 && short.len() < long.len() && within(short, long);
    }
    // Two words that ran together.
    if short.len() >= 3 && long.len() > short.len() && long.windows(short.len()).any(|w| w == short)
    {
        return true;
    }
    let most = match short.len() {
        0..=3 => return false,
        4..=6 => 1,
        n => n / 3,
    };
    changes(short, long, most + 1) <= most
}

/// Whether the letters of `short` come in `long` in their order, with at most one between them
/// or all others at one end.
fn within(short: &[char], long: &[char]) -> bool {
    if long.windows(short.len()).any(|w| w == short) {
        return true;
    }
    long.len() == short.len() + 1 && changes(short, long, 2) == 1
}

/// Two lists compared as bags: what is in both, what may be the same read wrong, and what is
/// left on each side.
struct Compared {
    same: usize,
    slips: usize,
    left: [usize; 2],
}

/// More left over than this and the texts are different anyway; matching it would take long.
const MOST_LEFT: usize = 1_500;

fn compare(a: &[String], b: &[String]) -> Compared {
    let mut count: HashMap<&str, i64> = HashMap::new();
    a.iter().for_each(|w| *count.entry(w).or_default() += 1);
    b.iter().for_each(|w| *count.entry(w).or_default() -= 1);
    let only = |sign: i64| -> Vec<Vec<char>> {
        let mut only: Vec<&str> = Vec::new();
        for (word, n) in &count {
            only.extend((0..(n * sign).max(0)).map(|_| *word));
        }
        only.sort_unstable();
        only.into_iter().map(|w| w.chars().collect()).collect()
    };
    let (mut left, mut right) = (only(1), only(-1));
    let same = a.len() - left.len();
    let mut slips = 0;
    if left.len().max(right.len()) <= MOST_LEFT {
        left.retain(|word| {
            let found = right.iter().position(|other| slip(word, other));
            if let Some(found) = found {
                right.swap_remove(found);
                slips += 1;
            }
            found.is_none()
        });
    }
    Compared {
        same,
        slips,
        left: [left.len(), right.len()],
    }
}

/// With more mistakes than this the words are more likely others that happen to look alike.
const MOST_NOISE: f32 = 0.25;

/// The most mistakes to put down to chance where `expected` are usual. None where there is no
/// noise at all.
fn chance(expected: f32) -> usize {
    (expected + 1.5 * expected.sqrt()) as usize
}

/// How alike two readings of one paper are, 0 to 1; `None` when they are different papers or it
/// cannot be told. `numbers` are the numbers of the papers themselves, where known.
pub fn same_paper(a: &[Word], b: &[Word], numbers: [Option<&str>; 2]) -> Option<f32> {
    let part = |words: &[Word], numbers: bool| -> Vec<String> {
        let wanted = words.iter().filter(|w| w.is_number() == numbers);
        let form = |w: &Word| {
            if numbers {
                number(&w.plain)
            } else {
                w.plain.clone()
            }
        };
        wanted.map(form).collect()
    };
    let (words_a, words_b) = (part(a, false), part(b, false));
    let words = compare(&words_a, &words_b);
    let (shorter, longer) = (
        words_a.len().min(words_b.len()),
        words_a.len().max(words_b.len()),
    );
    let found = (words.same + words.slips) as f32;
    let (of_shorter, of_longer) = (found / shorter.max(1) as f32, found / longer.max(1) as f32);
    if shorter < LEAST_WORDS || of_shorter < 0.8 || of_longer < 0.65 {
        return None;
    }
    // How often recognition went wrong, seen where the words are known to be the same.
    let noise = words.slips as f32 / found;
    if noise > MOST_NOISE {
        return None;
    }
    let other = words.left[0].min(words.left[1]);
    if other > chance(0.3 * noise * found).max(1) {
        return None;
    }
    let (marks_a, marks_b) = (part(a, true), part(b, true));
    let marks = compare(&marks_a, &marks_b);
    let all = marks_a.len().min(marks_b.len()) as f32;
    // A number has more letters than most words, and one misread digit is enough.
    if marks.slips > chance(3.0 * noise * all)
        || marks.left[0].min(marks.left[1]) > chance(0.75 * noise.min(0.1) * all)
    {
        return None;
    }
    let own = |read: Option<&str>, words| {
        let printed = read.or_else(|| own_number(words))?;
        Some(number(&crate::utils::accents::plain_words(printed)))
    };
    if let (Some(a), Some(b)) = (own(numbers[0], a), own(numbers[1], b)) {
        // Not even for a slip: decisions 125 and 126 are often two of one day and one text.
        if a != b {
            return None;
        }
    }
    Some(of_longer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::words::words;

    const DECISION: &str = "ỦY BAN NHÂN DÂN TỈNH SÔNG LAM. Số: 125/QĐ-UBND, ngày 03 tháng 04 năm \
        2026. QUYẾT ĐỊNH về việc khen thưởng thành tích xuất sắc. Căn cứ Luật Tổ chức chính quyền \
        địa phương; theo đề nghị của Chánh Văn phòng. Điều 1. Tặng Bằng khen cho ông Trần Đức Hải \
        kèm theo tiền thưởng 1.250.000 đồng. Điều 2. Quyết định này có hiệu lực kể từ ngày ký. \
        Điều 3. Các đơn vị liên quan chịu trách nhiệm thi hành quyết định này.";

    fn same(a: &str, b: &str) -> bool {
        same_paper(&words(a, MAX_WORDS), &words(b, MAX_WORDS), [None, None]).is_some()
    }

    fn changed(changes: &[(&str, &str)]) -> String {
        let replace = |text: String, (from, to): &(&str, &str)| {
            assert!(text.contains(from), "{from}");
            text.replace(from, to)
        };
        changes.iter().fold(DECISION.to_string(), replace)
    }

    #[test]
    fn a_reading_with_mistakes_is_the_same_paper() {
        let scan = changed(&[
            ("NHÂN DÂN", "NHAN DÀN"),
            ("thưởng thành", "thưởngthành"),
            ("Căn cứ", "Căn eứ"),
            ("Chánh", "Chánb"),
            ("trách nhiệm", "trách nhlệm"),
            ("1.250.000", "1.250.00O"),
            ("liên quan", "liên quan TT"),
        ]);
        assert!(same(DECISION, DECISION) && same(DECISION, &scan) && same(&scan, DECISION));
        let print = |text| print(&words(text, MAX_WORDS)).unwrap();
        let (a, b) = (print(DECISION), print(&scan));
        assert!(a.bands.iter().any(|band| b.bands.contains(band)));
        assert_eq!(shared(&a.marks, &b.marks), 1.0);
    }

    #[test]
    fn another_number_amount_or_name_is_another_paper() {
        for other in [
            changed(&[("125/QĐ", "126/QĐ")]),
            changed(&[("1.250.000", "2.310.500")]),
            changed(&[("ngày 03", "ngày 08")]),
            changed(&[("Trần Đức Hải", "Phạm Thu Hương")]),
        ] {
            assert!(!same(DECISION, &other), "{other}");
        }
    }

    #[test]
    fn a_part_of_a_paper_is_not_the_paper() {
        let longer = format!(
            "{DECISION} {}",
            "Phụ lục kèm theo danh sách đơn vị ".repeat(20)
        );
        assert!(!same(DECISION, &longer));
    }

    #[test]
    fn short_and_unreadable_texts_take_no_part() {
        assert_eq!(print(&words("Số 12, ngày 3 tháng 4", MAX_WORDS)), None);
        assert_eq!(print(&words(&"x q hoa ".repeat(50), MAX_WORDS)), None);
    }
}
