//! Reading the dates of tool parameters, with an error that says what a date looks like.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{de::Error, Deserialize, Deserializer};

/// A day; for a field with `default`.
pub fn day<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDate>, D::Error> {
    read(d, |t| t.parse().ok(), "a day such as \"2024-05-15\"")
}

/// A local time; for a field with `default`. A day alone is its start.
pub fn time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDateTime>, D::Error> {
    let day = |t: &str| t.parse::<NaiveDate>().ok()?.and_hms_opt(0, 0, 0);
    read(
        d,
        |t| t.parse().ok().or_else(|| day(t)),
        "a local time such as \"1998-02-03T08:00:00\", without a time zone",
    )
}

fn read<'de, D: Deserializer<'de>, T>(
    d: D,
    parse: impl Fn(&str) -> Option<T>,
    expected: &str,
) -> Result<Option<T>, D::Error> {
    let Some(text) = Option::<String>::deserialize(d)? else {
        return Ok(None);
    };
    parse(text.trim())
        .map(Some)
        .ok_or_else(|| D::Error::custom(format!("{text:?} is not {expected}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Debug, Deserialize)]
    struct Params {
        #[serde(default, deserialize_with = "day")]
        from: Option<NaiveDate>,
        #[serde(default, deserialize_with = "time")]
        taken_at: Option<NaiveDateTime>,
    }

    #[test]
    fn dates_are_read_or_explained() {
        let read = |v| serde_json::from_value::<Params>(v);
        let given = json!({ "from": "2024-05-15", "taken_at": "1998-02-03T08:00:00" });
        let given = read(given).unwrap();
        assert_eq!(given.from.unwrap().to_string(), "2024-05-15");
        assert_eq!(given.taken_at.unwrap().to_string(), "1998-02-03 08:00:00");
        let day = read(json!({ "from": null, "taken_at": "1998-02-03" })).unwrap();
        assert_eq!(day.from, None);
        assert_eq!(day.taken_at.unwrap().to_string(), "1998-02-03 00:00:00");
        let error = |v| read(v).unwrap_err().to_string();
        let slashes = error(json!({ "from": "15/5/2024" }));
        assert!(
            slashes.contains("\"15/5/2024\"") && slashes.contains("2024-05-15"),
            "{slashes}"
        );
        let zone = error(json!({ "taken_at": "1998-02-03T08:00:00Z" }));
        assert!(zone.contains("without a time zone"), "{zone}");
    }
}
