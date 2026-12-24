//! The day by which a paper wants something done, or on which it runs out.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::Regex;

use super::letterhead::regex;
use super::numbers::days;
use super::text::Text;

/// How far before a date its label may begin.
const LOOK_BACK: usize = 200;
/// Only a paper this short asks for one thing by one day; a law or a plan names many.
const SHORT_LETTER: usize = 8_000;
/// A date further ahead is a misread one.
const YEARS_AHEAD: i32 = 60;

/// Names the deadline outright. What stands between it and the date has no other number.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?x)(?:^|[^a-z])(?:
        han\ (?:cuoi(?:\ cung)?|chot|nop|tra|thanh\ toan|dong|nhan|phan\ hoi|su\ dung|dang\ ky)
      | (?:ngay\ )?(?:den|dao|het)\ han | ngay\ het\ hieu\ luc
      | (?:co\ )?(?:gia\ tri|hieu\ luc)(?:\ su\ dung)?\ (?:den|toi)
      | due(?:\ date|\ by|\ on|:) | pay(?:able|ment)?\ (?:due|by) | deadline
      | (?:expiry|expiration)(?:\ date)? | expires(?:\ on)? | valid\ (?:until|thru|through|to)
      | fallig(?:\ am|keit(?:sdatum)?)? | zahlbar\ bis | gultig\ bis
      | (?:date\ d')?echeance | date\ limite | valable\ jusqu'au
      | (?:fecha\ de\ )?vencimiento | vence(?:\ el)? | valid[oa]\ hasta | fecha\ limite
      )(?:$|[^a-z0-9][^\d\n]{0,40}$)",
    )
});
/// The end of a stretch of time the paper is good for: "có hiệu lực từ ngày … đến hết ngày …".
static STRETCH: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:thoi han|hieu luc|gia tri|valid|laufzeit)[^\n;]*[^a-z](?:den|toi|to|until|bis)(?: het)?(?: ngay)?\s*:?\s*$",
    )
});
/// Something to be done before the day: "gửi báo cáo về Sở trước ngày …".
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[^a-z])(?:gui|nop|bao cao|hoan thanh|thanh toan|dong (?:tien|phi|hoc|thue|bao hiem)|tra (?:loi|no|tien)|phan hoi|dang ky|bo sung|xong)[^a-z][^\n;.]*(?:truoc|cham nhat(?: la)?|muon nhat(?: la)?|khong qua|han den)(?: het)?(?: ngay)?\s*:?\s*$",
    )
});
static ISO_DAY: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:^|[^\d\-])((?:19|20)\d{2})-(\d{2})-(\d{2})(?:$|[^\d\-])"));

fn iso_days(plain: &str) -> impl Iterator<Item = (Range<usize>, NaiveDate)> + '_ {
    ISO_DAY.captures_iter(plain).filter_map(|c| {
        let part = |i: usize| c[i].parse::<u32>().ok();
        let date = NaiveDate::from_ymd_opt(c[1].parse().ok()?, part(2)?, part(3)?)?;
        Some((c.get(1)?.start()..c.get(3)?.end(), date))
    })
}

/// What stands before a date: its own line or, when nothing does, the line above, where a table
/// has its label.
fn before<'t>(text: &'t Text, at: usize) -> &'t str {
    let start = text.line(at).0;
    let own = &text.plain[start..at];
    let (from, to) = if own.trim().is_empty() && start > 0 {
        let end = text.plain[..start].trim_end().len();
        (text.line(end.saturating_sub(1)).0, end)
    } else {
        (start, at)
    };
    &text.plain[from.max(to.saturating_sub(LOOK_BACK))..to]
}

/// The deadline of a paper dated `paper_day`. One that is named goes before one that is asked for
/// in a sentence, and of several the first.
pub fn due_day(text: &Text, paper_day: Option<NaiveDate>) -> Option<NaiveDate> {
    let last_year = chrono::Utc::now().year() + YEARS_AHEAD;
    let mut found: Vec<_> = days(&text.plain)
        .into_iter()
        .chain(iso_days(&text.plain))
        .filter(|(_, date)| {
            date.year() <= last_year && paper_day.is_none_or(|written| *date >= written)
        })
        .map(|(span, date)| (before(text, span.start), span.start, date))
        .collect();
    found.sort_by_key(|(_, at, _)| *at);
    let asks = (text.len() <= SHORT_LETTER).then_some(&ASKED);
    [&NAMED, &STRETCH]
        .into_iter()
        .chain(asks)
        .find_map(|label| {
            let labelled = found.iter().find(|(said, _, _)| label.is_match(said));
            labelled.map(|(_, _, date)| *date)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due(raw: &str) -> Option<String> {
        due_after(raw, None)
    }

    fn due_after(raw: &str, day: Option<(i32, u32, u32)>) -> Option<String> {
        let day = day.and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d));
        due_day(&Text::new(raw), day).map(|d| d.to_string())
    }

    #[test]
    fn a_named_deadline_is_read() {
        for (raw, expected) in [
            ("Hạn thanh toán: 25/12/2026", "2026-12-25"),
            ("Ngày hết hạn 01.03.2027", "2027-03-01"),
            ("Có giá trị đến: 14/05/2031", "2031-05-14"),
            (
                "Thời hạn nộp hồ sơ\nHạn chót: ngày 5 tháng 1 năm 2027",
                "2027-01-05",
            ),
            ("Payment due by 2026-11-30", "2026-11-30"),
            ("Rechnung 17\nZahlbar bis 15.01.2027", "2027-01-15"),
            ("Date d'échéance : 28/02/2027", "2027-02-28"),
            ("Fecha de vencimiento: 03/04/2027", "2027-04-03"),
        ] {
            assert_eq!(due(raw).as_deref(), Some(expected), "{raw}");
        }
    }

    #[test]
    fn a_label_above_its_date_counts() {
        assert_eq!(
            due("Tiền điện tháng 11\nHạn thanh toán\n10/12/2026").as_deref(),
            Some("2026-12-10")
        );
    }

    #[test]
    fn the_end_of_a_contract_is_its_deadline() {
        assert_eq!(
            due("Hợp đồng có hiệu lực từ ngày 01/01/2026 đến hết ngày 31/12/2026.").as_deref(),
            Some("2026-12-31")
        );
    }

    #[test]
    fn a_letter_may_ask_for_something_by_a_day() {
        let letter =
            "Đề nghị các đơn vị gửi báo cáo về Sở Nội vụ trước ngày 15/8/2026 để tổng hợp.";
        assert_eq!(
            due_after(letter, Some((2026, 7, 1))).as_deref(),
            Some("2026-08-15")
        );
        // One long gone when the paper was written is not its deadline.
        assert_eq!(due_after(letter, Some((2026, 9, 1))), None);
    }

    #[test]
    fn a_named_deadline_goes_before_one_in_a_sentence() {
        let raw = "Nộp hồ sơ trước ngày 01/02/2027.\nHạn thanh toán: 20/02/2027";
        assert_eq!(due(raw).as_deref(), Some("2027-02-20"));
    }

    #[test]
    fn other_days_are_not_deadlines() {
        for raw in [
            "Hà Nội, ngày 25 tháng 12 năm 2026",
            "Ngày sinh: 01/02/1990",
            "Công trình xây dựng trước ngày 01/7/2004 được giữ nguyên",
            "Nghị định có hiệu lực từ ngày 01/01/2027",
            "Căn cứ Luật số 22/2026/QH15 ngày 10/12/2026",
            "Hạn thanh toán: 30 ngày kể từ ngày 01/12/2026",
        ] {
            assert_eq!(due(raw), None, "{raw}");
        }
    }
}
