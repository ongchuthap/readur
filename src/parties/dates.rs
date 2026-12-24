//! Dates as people write them: "12/3/1948", "tháng 3 năm 1948", "khoảng 1948", "29/1/2021 âm
//! lịch". The text is kept as written; this says which days it can mean.

use chrono::{Datelike, Days, NaiveDate};

use super::lunar::{self, LunarDate};

/// The first and last day a date can mean. An open end is `None` ("before 1950").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub min: Option<NaiveDate>,
    pub max: Option<NaiveDate>,
}

impl Span {
    fn days(min: NaiveDate, max: NaiveDate) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
        }
    }

    /// The day, when only one is possible.
    pub fn day(&self) -> Option<NaiveDate> {
        self.min.filter(|_| self.min == self.max)
    }
}

/// Years either side of an "about".
const ABOUT_YEARS: i32 = 2;

/// What `text` can mean; an empty span when it is not a date.
pub fn span(text: &str) -> Span {
    let lower = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let numbers = numbers(&lower);

    let known = if is_lunar(&lower) {
        lunar_day(text)
            .and_then(|(day, month, leap, year)| {
                lunar::to_solar(LunarDate {
                    day,
                    month,
                    leap,
                    year: year?,
                })
            })
            .map(|d| (d, d))
    } else if let [from @ (1000..), to @ (1000..)] = numbers[..] {
        year(from).zip(year(to)).map(|(a, b)| (a.0, b.1))
    } else if has(&["thập niên", "thập kỷ", "0s"]) {
        numbers.first().and_then(|y| {
            let from = y - y % 10;
            Some((year(from)?.0, year(from + 9)?.1))
        })
    } else {
        solar(&numbers)
    };
    let Some((min, max)) = known.filter(|(min, max)| min <= max) else {
        return Span::default();
    };
    if has(&["trước", "before", "until"]) {
        return Span {
            min: None,
            max: Some(max),
        };
    }
    if has(&["sau", "after", "since"]) {
        return Span {
            min: Some(min),
            max: None,
        };
    }
    if has(&["khoảng", "about", "circa", "ca.", "~", "độ "]) {
        let shift = |d: NaiveDate, years| d.with_year(d.year() + years).unwrap_or(d);
        return Span::days(shift(min, -ABOUT_YEARS), shift(max, ABOUT_YEARS));
    }
    Span::days(min, max)
}

/// The day and month of a date without its year: "26/12", as address books often have birthdays.
/// In a leap year, so that 29 February is one.
pub fn day_without_year(text: &str) -> Option<NaiveDate> {
    const LEAP_YEAR: i32 = 2000;
    let lower = text.to_lowercase();
    match numbers(&lower)[..] {
        [d, m] if !is_lunar(&lower) => {
            NaiveDate::from_ymd_opt(LEAP_YEAR, m.try_into().ok()?, d.try_into().ok()?)
        }
        _ => None,
    }
}

/// Day, month, whether it is a leap month, and the year if given, of a date in the lunar
/// calendar: "29/1", "mùng 5 tháng giêng", "10/6 nhuận 2025".
pub fn lunar_day(text: &str) -> Option<(u32, u32, bool, Option<i32>)> {
    let lower = text
        .to_lowercase()
        .replace("giêng", "1")
        .replace("chạp", "12");
    let numbers = numbers(&lower);
    let (day, month, year) = match numbers[..] {
        [d, m] => (d, m, None),
        [d, m, y @ (1000..)] => (d, m, Some(y)),
        _ => return None,
    };
    let valid = (1..=30).contains(&day) && (1..=12).contains(&month);
    valid.then_some((day as u32, month as u32, lower.contains("nhuận"), year))
}

fn is_lunar(lower: &str) -> bool {
    ["âm lịch", "(âm", " âm", "âl", "lunar"]
        .iter()
        .any(|w| lower.contains(w))
}

fn numbers(text: &str) -> Vec<i32> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty() && n.len() <= 4)
        .filter_map(|n| n.parse().ok())
        .collect()
}

fn solar(numbers: &[i32]) -> Option<(NaiveDate, NaiveDate)> {
    match *numbers {
        [y @ (1000..)] => year(y),
        [m, y @ (1000..)] | [y @ (1000..), m] => {
            let first = NaiveDate::from_ymd_opt(y, u32::try_from(m).ok()?, 1)?;
            let next = first.checked_add_months(chrono::Months::new(1))?;
            Some((first, next.checked_sub_days(Days::new(1))?))
        }
        [d, m, y @ (1000..)] | [y @ (1000..), m, d] => {
            let (m, d) = (u32::try_from(m).ok()?, u32::try_from(d).ok()?);
            NaiveDate::from_ymd_opt(y, m, d).map(|d| (d, d))
        }
        _ => None,
    }
}

fn year(y: i32) -> Option<(NaiveDate, NaiveDate)> {
    NaiveDate::from_ymd_opt(y, 1, 1).zip(NaiveDate::from_ymd_opt(y, 12, 31))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (String, String) {
        let s = span(text);
        let show = |d: Option<NaiveDate>| d.map_or("-".into(), |d| d.to_string());
        (show(s.min), show(s.max))
    }

    #[test]
    fn dates_are_read_as_vietnamese_papers_write_them() {
        for (text, min, max) in [
            ("12/3/1948", "1948-03-12", "1948-03-12"),
            ("1948-03-12", "1948-03-12", "1948-03-12"),
            ("ngày 12 tháng 3 năm 1948", "1948-03-12", "1948-03-12"),
            ("tháng 2/1948", "1948-02-01", "1948-02-29"),
            ("1948", "1948-01-01", "1948-12-31"),
            ("khoảng 1948", "1946-01-01", "1950-12-31"),
            ("1948 - 1950", "1948-01-01", "1950-12-31"),
            ("thập niên 1950", "1950-01-01", "1959-12-31"),
            ("1950s", "1950-01-01", "1959-12-31"),
            ("trước 1950", "-", "1950-12-31"),
            ("sau 30/4/1975", "1975-04-30", "-"),
            ("29/1/2021 âm lịch", "2021-03-12", "2021-03-12"),
            ("1/6 nhuận 2025 (âm lịch)", "2025-07-25", "2025-07-25"),
            ("mùng 1 tháng Giêng năm 2027 ÂL", "2027-02-06", "2027-02-06"),
        ] {
            assert_eq!(read(text), (min.into(), max.into()), "{text}");
        }
    }

    #[test]
    fn what_is_not_a_date_means_nothing() {
        for text in [
            "",
            "không rõ",
            "31/2/2020",
            "12/13/14",
            "0912345678",
            "29/1 âm lịch",
        ] {
            assert_eq!(span(text), Span::default(), "{text}");
        }
    }

    #[test]
    fn a_lunar_day_needs_no_year() {
        assert_eq!(lunar_day("29/1"), Some((29, 1, false, None)));
        assert_eq!(lunar_day("23 tháng Chạp"), Some((23, 12, false, None)));
        assert_eq!(lunar_day("31/1"), None);
        assert_eq!(lunar_day("2021"), None);
    }

    #[test]
    fn only_a_single_day_is_a_day() {
        assert!(span("12/3/1948").day().is_some());
        assert!(span("1948").day().is_none());
    }

    #[test]
    fn a_day_can_come_without_its_year() {
        let day = |text| day_without_year(text).map(|d| (d.day(), d.month()));
        assert_eq!(day("26/12"), Some((26, 12)));
        assert_eq!(day("29 tháng 2"), Some((29, 2)));
        for text in ["26/12/1990", "12/1990", "31/2", "15/7 âm lịch", "1990", ""] {
            assert_eq!(day(text), None, "{text}");
        }
    }
}
