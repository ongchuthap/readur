//! What follows from a person's dates: age, birthdays, the death anniversary (giỗ), and papers
//! about to run out.

use chrono::{Datelike, Days, NaiveDate};

use super::catalogue::{self, FieldShape};
use super::{dates, lunar};
use crate::db::parties::StoredFact;
use crate::models::parties::{DateKind, Life, UpcomingDate};

pub fn life(facts: &[StoredFact], today: NaiveDate) -> Life {
    let accepted = |field: &str| {
        facts
            .iter()
            .find(|f| f.field == field && f.status == "accepted")
    };
    let (born, died) = (accepted("birth.date"), accepted("death.date"));
    let deceased = facts.iter().any(marks_death);
    let end = match (deceased, died) {
        (false, _) => Some((today, today)),
        (true, Some(d)) => d.start_min.zip(d.start_max),
        (true, None) => None,
    };
    let memorial = memorial_day(facts);
    Life {
        age: born
            .and_then(|b| b.start_min.zip(b.start_max))
            .zip(end)
            .and_then(|(born, end)| age(born, end)),
        born: born.and_then(|f| f.start_text.clone()),
        died: died.and_then(|f| f.start_text.clone()),
        deceased,
        memorial_lunar: memorial.map(|(day, month)| format!("{day}/{month}")),
        next_memorial: memorial.and_then(|(day, month)| lunar::next_anniversary(day, month, today)),
    }
}

fn marks_death(fact: &StoredFact) -> bool {
    fact.status == "accepted"
        && matches!(
            fact.field.as_str(),
            "death.date" | "death.date_lunar" | "death.registration" | "burial" | "funeral"
        )
}

/// Whole years between two dates. Within a year when only the years are known, nothing when not
/// even those are.
fn age(born: (NaiveDate, NaiveDate), end: (NaiveDate, NaiveDate)) -> Option<i32> {
    if born.0.year() != born.1.year() || end.0.year() != end.1.year() {
        return None;
    }
    let years = end.1.year() - born.0.year();
    let exact = born.0 == born.1 && end.0 == end.1;
    let before_birthday = (end.0.month(), end.0.day()) < (born.0.month(), born.0.day());
    Some(years - i32::from(exact && before_birthday)).filter(|age| (0..=130).contains(age))
}

/// Lunar day and month of death: as recorded, else reckoned from the solar day.
fn memorial_day(facts: &[StoredFact]) -> Option<(u32, u32)> {
    let text = |field: &str| {
        facts
            .iter()
            .find(|f| f.field == field && f.status == "accepted")
    };
    let recorded = text("death.date_lunar")
        .and_then(|f| dates::lunar_day(f.start_text.as_deref()?))
        .map(|(day, month, ..)| (day, month));
    recorded.or_else(|| {
        let died = text("death.date")?;
        let day = died
            .start_min
            .filter(|_| died.start_min == died.start_max)?;
        let lunar = lunar::from_solar(day);
        Some((lunar.day, lunar.month))
    })
}

/// The days of the next `days` days worth knowing about, soonest first. `facts` holds the facts
/// of each record together.
pub fn upcoming(facts: &[StoredFact], today: NaiveDate, days: u32) -> Vec<UpcomingDate> {
    let last = today + Days::new(days.into());
    let mut found = Vec::new();
    for facts in facts.chunk_by(|a, b| a.party_id == b.party_id) {
        let deceased = facts.iter().any(marks_death);
        for f in facts {
            let on = |date, kind, years, lunar| UpcomingDate {
                date,
                kind,
                party: f.party(),
                fact_id: f.id,
                field: f.field.clone(),
                years,
                lunar,
            };
            if let Some(kind) = yearly(&f.field, deceased) {
                if let Some((date, years)) = next_time(f, today) {
                    found.push(on(date, kind, years, None));
                }
            }
            let expires = f.end_min.filter(|_| f.end_min == f.end_max);
            if let Some(date) = expires.filter(|d| *d >= today && can_expire(f)) {
                found.push(on(date, DateKind::Expiry, None, None));
            }
        }
        let death = facts
            .iter()
            .find(|f| f.field == "death.date_lunar")
            .or_else(|| facts.iter().find(|f| f.field == "death.date"));
        if let (Some(f), Some((day, month))) = (death, memorial_day(facts)) {
            if let Some(date) = lunar::next_anniversary(day, month, today) {
                found.push(UpcomingDate {
                    date,
                    kind: DateKind::Memorial,
                    party: f.party(),
                    fact_id: f.id,
                    field: f.field.clone(),
                    years: f
                        .start_min
                        .filter(|_| f.start_min == f.start_max)
                        .map(|d| lunar::from_solar(date).year - lunar::from_solar(d).year)
                        .filter(|years| *years > 0),
                    lunar: Some(format!("{day}/{month}")),
                });
            }
        }
    }
    found.retain(|d| d.date <= last);
    found.sort_by(|a, b| (a.date, &a.party.name).cmp(&(b.date, &b.party.name)));
    found
}

fn yearly(field: &str, deceased: bool) -> Option<DateKind> {
    match field {
        "birth.date" if !deceased => Some(DateKind::Birthday),
        "marriage" | "anniversary" | "founding.date" => Some(DateKind::Anniversary),
        _ => None,
    }
}

/// A phone number, address or profile that ends is merely replaced; papers, cards, policies and
/// contracts run out.
fn can_expire(fact: &StoredFact) -> bool {
    use super::catalogue::PartyKind::{Organization, Person};
    [Person, Organization]
        .into_iter()
        .filter(|k| k.as_str() == fact.party_kind)
        .filter_map(|k| catalogue::field(k, &fact.field))
        .any(|f| {
            f.shape != FieldShape::Contact
                && !matches!(f.key.as_str(), "messaging" | "social_profile")
        })
}

/// The next anniversary of the day a fact starts, and which one it is when the year is known.
fn next_time(fact: &StoredFact, today: NaiveDate) -> Option<(NaiveDate, Option<i32>)> {
    if let Some(day) = fact.start_min.filter(|_| fact.start_min == fact.start_max) {
        let date = next_yearly(day, today)?;
        return Some((date, Some(date.year() - day.year())));
    }
    let day = dates::day_without_year(fact.start_text.as_deref()?)?;
    Some((next_yearly(day, today)?, None))
}

/// The next anniversary of `day`; 29 February is kept on the 28th in other years.
fn next_yearly(day: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
    (today.year()..=today.year() + 1)
        .filter(|year| *year > day.year())
        .filter_map(|year| {
            day.with_year(year)
                .or_else(|| NaiveDate::from_ymd_opt(year, 2, 28))
        })
        .find(|date| *date >= today)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn fact(field: &str, start: &str, end: &str) -> StoredFact {
        let (s, e) = (dates::span(start), dates::span(end));
        let text = |t: &str| (!t.is_empty()).then(|| t.to_string());
        StoredFact {
            id: Uuid::new_v4(),
            party_id: Uuid::from_u128(1),
            party_kind: "person".into(),
            party_name: "Nguyễn Văn An".into(),
            field: field.into(),
            label: None,
            value: String::new(),
            norm: String::new(),
            related_id: None,
            related_kind: None,
            related_name: None,
            start_text: text(start),
            start_min: s.min,
            start_max: s.max,
            end_text: text(end),
            end_min: e.min,
            end_max: e.max,
            place: None,
            number: None,
            issuer: None,
            note: None,
            document_id: None,
            document_name: None,
            quote: None,
            service: None,
            details: None,
            origin: "user".into(),
            status: "accepted".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn age_counts_birthdays_and_stops_at_death() {
        let today = d(2026, 12, 23);
        let age = |facts: &[StoredFact]| life(facts, today).age;
        assert_eq!(age(&[fact("birth.date", "24/12/1986", "")]), Some(39));
        assert_eq!(age(&[fact("birth.date", "23/12/1986", "")]), Some(40));
        assert_eq!(age(&[fact("birth.date", "1948", "")]), Some(78));
        assert_eq!(age(&[fact("birth.date", "khoảng 1948", "")]), None);
        let dead = [
            fact("birth.date", "2/5/1940", ""),
            fact("death.date", "12/3/2021", ""),
        ];
        assert_eq!(age(&dead), Some(80));
        // Known to have died, not when.
        assert_eq!(age(&[dead[0].clone(), fact("burial", "", "")]), None);
    }

    #[test]
    fn the_dead_have_a_memorial_and_no_birthday() {
        let today = d(2026, 12, 23);
        let facts = [
            fact("birth.date", "2/1/1940", ""),
            fact("death.date", "12/3/2021", ""),
        ];
        let read = life(&facts, today);
        assert_eq!(read.memorial_lunar.as_deref(), Some("29/1"));
        assert_eq!(read.next_memorial, Some(d(2027, 3, 6)));
        let next = upcoming(&facts, today, 365);
        assert_eq!(next.len(), 1);
        assert_eq!((next[0].kind, next[0].years), (DateKind::Memorial, Some(6)));
    }

    #[test]
    fn a_recorded_lunar_day_beats_the_reckoned_one() {
        let facts = [
            fact("death.date", "2021", ""),
            fact("death.date_lunar", "10/3", ""),
        ];
        let read = life(&facts, d(2026, 12, 23));
        assert_eq!(read.memorial_lunar.as_deref(), Some("10/3"));
        assert_eq!(read.next_memorial, Some(d(2027, 4, 16)));
    }

    #[test]
    fn birthdays_and_expiring_papers_come_up_in_order() {
        let facts = [
            fact("id.passport", "1/2/2017", "1/2/2027"),
            fact("birth.date", "29/2/1988", ""),
            fact("phone", "", "1/1/2027"),
            fact("id.driver", "", "1/2/2020"),
        ];
        let next = upcoming(&facts, d(2026, 12, 23), 90);
        let shown: Vec<_> = next.iter().map(|n| (n.date, n.kind)).collect();
        assert_eq!(
            shown,
            [
                (d(2027, 2, 1), DateKind::Expiry),
                (d(2027, 2, 28), DateKind::Birthday)
            ]
        );
        assert_eq!(next[1].years, Some(39));
    }

    #[test]
    fn a_birthday_without_its_year_still_comes_round() {
        let today = d(2026, 12, 23);
        let birthday = fact("birth.date", "26/12", "");
        assert_eq!(life(std::slice::from_ref(&birthday), today).age, None);
        let next = upcoming(&[birthday], today, 30);
        assert_eq!((next[0].date, next[0].years), (d(2026, 12, 26), None));
        let leap = upcoming(&[fact("birth.date", "29/2", "")], today, 365);
        assert_eq!(leap[0].date, d(2027, 2, 28));
    }
}
