//! Names made from what a document says of itself: `{date} {type} {number} - {subject}`.

use chrono::{Datelike, NaiveDate};

use super::naming::{at_a_word, capitalised, document_name, stem, MAX_SUBJECT_CHARS};

/// What a template may name.
pub const VARIABLES: [&str; 10] = [
    "date", "year", "month", "due", "type", "number", "issuer", "signer", "subject", "name",
];
const MAX_TEMPLATE_CHARS: usize = 255;

/// What is known of a document for its name.
#[derive(Debug, Clone, Default, sqlx::FromRow)]
pub struct NameFacts {
    pub document_type: Option<String>,
    pub document_number: Option<String>,
    pub correspondent: Option<String>,
    pub signer: Option<String>,
    pub subject: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    /// The name the document arrived with.
    pub arrived_as: String,
    /// The name it has now.
    pub name: String,
}

impl NameFacts {
    fn value(&self, variable: &str) -> Option<String> {
        let value = match variable {
            "date" => self.document_date?.to_string(),
            "year" => self.document_date?.year().to_string(),
            "month" => format!("{:02}", self.document_date?.month()),
            "due" => self.due_date?.to_string(),
            "type" => capitalised(self.document_type.as_deref()?),
            "number" => self.document_number.clone()?,
            "issuer" => self.correspondent.clone()?,
            "signer" => self.signer.clone()?,
            "subject" => at_a_word(self.subject.as_deref()?, MAX_SUBJECT_CHARS),
            "name" => stem(&self.arrived_as).to_string(),
            _ => return None,
        };
        Some(value).filter(|v| !v.trim().is_empty())
    }
}

#[derive(Debug, PartialEq)]
enum Piece<'t> {
    Words(&'t str),
    Variable(&'t str),
}

fn pieces(template: &str) -> Result<Vec<Piece<'_>>, String> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let (words, from) = rest.split_at(open);
        let close = from.find('}').ok_or("A { in the name has no }")?;
        let variable = from[1..close].trim();
        if !VARIABLES.contains(&variable) {
            let known = VARIABLES.map(|v| format!("{{{v}}}")).join(" ");
            return Err(format!("{{{variable}}} is not known; use {known}"));
        }
        if !words.is_empty() {
            found.push(Piece::Words(words));
        }
        found.push(Piece::Variable(variable));
        rest = &from[close + 1..];
    }
    if !rest.is_empty() {
        found.push(Piece::Words(rest));
    }
    Ok(found)
}

/// The template as stored, or why it cannot be used.
pub fn check(template: &str) -> Result<String, String> {
    let template = template.trim();
    if template.chars().count() > MAX_TEMPLATE_CHARS || template.chars().any(char::is_control) {
        return Err(format!(
            "A name template is one line of at most {MAX_TEMPLATE_CHARS} characters"
        ));
    }
    let named = pieces(template)?;
    if !named.iter().any(|p| matches!(p, Piece::Variable(_))) {
        return Err("The name needs at least one of {date}, {type}, {number} …, or every document would be called the same".into());
    }
    Ok(template.to_string())
}

fn is_separator(words: &str) -> bool {
    !words.chars().any(char::is_alphanumeric)
}

/// The file name `template` gives a document. What is not known is left out together with the
/// dash, bracket or space before it; `None` when nothing is known at all.
pub fn render(template: &str, facts: &NameFacts) -> Option<String> {
    let mut name = String::new();
    let mut between = String::new();
    let (mut known, mut after_gap) = (false, false);
    for piece in pieces(template).ok()? {
        match piece {
            Piece::Words(words) if after_gap => {
                between.push_str(words.trim_start_matches([')', ']']));
            }
            Piece::Words(words) => between.push_str(words),
            Piece::Variable(variable) => match facts.value(variable) {
                Some(value) => {
                    if known || !is_separator(&between) || !after_gap {
                        name.push_str(&between);
                    }
                    between.clear();
                    name.push_str(&value);
                    (known, after_gap) = (true, false);
                }
                None => {
                    if is_separator(&between) {
                        between.clear();
                    }
                    after_gap = true;
                }
            },
        }
    }
    if !known {
        return None;
    }
    if !(after_gap && is_separator(&between)) {
        name.push_str(&between);
    }
    document_name(&name, &facts.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper() -> NameFacts {
        NameFacts {
            document_type: Some("quyết định".into()),
            document_number: Some("1204/QĐ-UBND".into()),
            correspondent: Some("UBND tỉnh Lào Cai".into()),
            subject: Some("Về việc trồng cây xanh".into()),
            document_date: NaiveDate::from_ymd_opt(2026, 3, 5),
            arrived_as: "scan 001.PDF".into(),
            name: "scan 001.PDF".into(),
            ..Default::default()
        }
    }

    #[track_caller]
    fn named(template: &str, facts: &NameFacts, expected: &str) {
        assert_eq!(
            render(template, facts).as_deref(),
            Some(expected),
            "{template}"
        );
    }

    #[test]
    fn a_name_is_filled_in() {
        named(
            "{date} {type} {number} - {subject}",
            &paper(),
            "2026-03-05 Quyết định 1204-QĐ-UBND - Về việc trồng cây xanh.PDF",
        );
        named(
            "{year}-{month} {issuer} ({number})",
            &paper(),
            "2026-03 UBND tỉnh Lào Cai (1204-QĐ-UBND).PDF",
        );
        named("{name} đã duyệt", &paper(), "scan 001 đã duyệt.PDF");
    }

    #[test]
    fn what_is_not_known_leaves_no_gap() {
        let mut facts = paper();
        facts.document_number = None;
        named(
            "{date} {type} {number} - {subject}",
            &facts,
            "2026-03-05 Quyết định - Về việc trồng cây xanh.PDF",
        );
        named(
            "{type} ({number}) {issuer}",
            &facts,
            "Quyết định UBND tỉnh Lào Cai.PDF",
        );
        named("{issuer} ({number})", &facts, "UBND tỉnh Lào Cai.PDF");
        named(
            "Văn bản {number} năm {year}",
            &facts,
            "Văn bản năm 2026.PDF",
        );
        facts.document_date = None;
        named("{date} - {type}", &facts, "Quyết định.PDF");
        facts.subject = None;
        named("{type} - {subject}", &facts, "Quyết định.PDF");
        assert_eq!(render("Văn bản {number} {date}", &facts), None);
    }

    #[test]
    fn a_wrong_template_says_why() {
        assert_eq!(check(" {date} {type} ").as_deref(), Ok("{date} {type}"));
        for (template, why) in [
            ("{ngay} {type}", "{ngay} is not known"),
            ("{date", "has no }"),
            ("Hóa đơn", "at least one"),
        ] {
            let said = check(template).unwrap_err();
            assert!(said.contains(why), "{template}: {said}");
        }
    }
}
