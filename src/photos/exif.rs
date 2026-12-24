//! What a camera wrote into the file.

use std::io::Cursor;

use chrono::{NaiveDate, NaiveDateTime};
use exif::{Exif, In, Rational, Reader, Tag, Value};
use serde_json::{json, Map};

use crate::places;

/// What the file says about how it was taken.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Taken {
    /// The camera's clock, which shows the time where it was.
    pub at: Option<NaiveDateTime>,
    pub position: Option<(f64, f64)>,
    pub camera: Option<String>,
    /// Lens, exposure and the like, as a person would write them.
    pub details: Map<String, serde_json::Value>,
}

/// The orientation tag, 1 to 8.
pub fn orientation(data: &[u8]) -> Option<u8> {
    let exif = parse(data)?;
    let value = exif.get_field(Tag::Orientation, In::PRIMARY)?;
    u8::try_from(value.value.get_uint(0)?).ok()
}

fn parse(data: &[u8]) -> Option<Exif> {
    Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut Cursor::new(data))
        .or_else(|e| e.distill_partial_result(|_| ()))
        .ok()
}

pub fn read(data: &[u8]) -> Taken {
    let Some(exif) = parse(data) else {
        return Taken::default();
    };
    Taken {
        // The last is when the picture was edited, or all that some apps write.
        at: [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime]
            .into_iter()
            .find_map(|tag| clock(&text(&exif, tag)?)),
        position: position(&exif),
        camera: camera(&exif),
        details: details(&exif),
    }
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    let Value::Ascii(parts) = &exif.get_field(tag, In::PRIMARY)?.value else {
        return None;
    };
    let text = String::from_utf8_lossy(parts.first()?);
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| text.chars().take(200).collect())
}

fn number(exif: &Exif, tag: Tag) -> Option<f64> {
    let value = &exif.get_field(tag, In::PRIMARY)?.value;
    let number = match value {
        Value::Rational(v) => v.first()?.to_f64(),
        Value::SRational(v) => v.first()?.to_f64(),
        other => f64::from(other.get_uint(0)?),
    };
    number.is_finite().then_some(number)
}

/// "2024:05:15 14:30:22". A camera whose clock was never set writes zeros or the year it was
/// designed; only the first can be told.
fn clock(written: &str) -> Option<NaiveDateTime> {
    let at = NaiveDateTime::parse_from_str(written.get(..19)?, "%Y:%m:%d %H:%M:%S").ok()?;
    let first_photograph = NaiveDate::from_ymd_opt(1826, 1, 1)?;
    (at.date() >= first_photograph).then_some(at)
}

fn position(exif: &Exif) -> Option<(f64, f64)> {
    let degrees = |tag| match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(parts) => {
            let part = |i: usize| parts.get(i).map_or(0.0, Rational::to_f64);
            Some(part(0) + part(1) / 60.0 + part(2) / 3600.0)
        }
        _ => None,
    };
    let sign = |tag, negative: &str| {
        let written = text(exif, tag).unwrap_or_default();
        if written.eq_ignore_ascii_case(negative) {
            -1.0
        } else {
            1.0
        }
    };
    let lat = degrees(Tag::GPSLatitude)? * sign(Tag::GPSLatitudeRef, "S");
    let lon = degrees(Tag::GPSLongitude)? * sign(Tag::GPSLongitudeRef, "W");
    places::is_position(lat, lon).then_some((lat, lon))
}

/// "Apple iPhone 15 Pro", "Canon EOS R6": the maker once.
fn camera(exif: &Exif) -> Option<String> {
    let maker = text(exif, Tag::Make);
    let model = text(exif, Tag::Model);
    match (maker, model) {
        (Some(maker), Some(model)) => {
            let first = maker.split_whitespace().next().unwrap_or_default();
            let named = model.to_lowercase().starts_with(&first.to_lowercase());
            Some(if named {
                model
            } else {
                format!("{maker} {model}")
            })
        }
        (maker, model) => model.or(maker),
    }
}

fn details(exif: &Exif) -> Map<String, serde_json::Value> {
    let exposure = number(exif, Tag::ExposureTime)
        .filter(|s| *s > 0.0)
        .map(|s| match s {
            s if s < 0.4 => format!("1/{:.0} s", 1.0 / s),
            s => format!("{} s", round(s)),
        });
    let height = number(exif, Tag::GPSAltitude).map(|m| {
        let below = exif
            .get_field(Tag::GPSAltitudeRef, In::PRIMARY)
            .and_then(|f| match &f.value {
                Value::Byte(v) => v.first().copied(),
                _ => None,
            });
        if below == Some(1) {
            -m
        } else {
            m
        }
    });
    [
        ("lens", text(exif, Tag::LensModel).map(|v| json!(v))),
        ("exposure", exposure.map(|v| json!(v))),
        (
            "aperture",
            number(exif, Tag::FNumber).map(|v| json!(round(v))),
        ),
        (
            "iso",
            number(exif, Tag::PhotographicSensitivity).map(|v| json!(v)),
        ),
        (
            "focal_length",
            number(exif, Tag::FocalLength).map(|v| json!(round(v))),
        ),
        ("altitude", height.map(|v| json!(v.round()))),
        ("software", text(exif, Tag::Software).map(|v| json!(v))),
        ("artist", text(exif, Tag::Artist).map(|v| json!(v))),
        ("copyright", text(exif, Tag::Copyright).map(|v| json!(v))),
        (
            "description",
            text(exif, Tag::ImageDescription).map(|v| json!(v)),
        ),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_string(), value?)))
    .collect()
}

fn round(number: f64) -> f64 {
    (number * 10.0).round() / 10.0
}

#[cfg(any(test, feature = "test-utils"))]
pub mod samples {
    //! Pictures with a camera's notes in them.

    use std::io::Cursor;

    use exif::{experimental::Writer, Field, In, Rational, Tag, Value};

    fn ascii(tag: Tag, text: &str) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![text.as_bytes().to_vec()]),
        }
    }

    fn rationals(tag: Tag, parts: &[(u32, u32)]) -> Field {
        let parts = parts.iter().map(|&(num, denom)| Rational { num, denom });
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(parts.collect()),
        }
    }

    /// `picture` as JPEG, with the notes an iPhone in Hoàn Kiếm would leave.
    pub fn iphone_jpeg(picture: &image::RgbImage) -> Vec<u8> {
        let fields = [
            ascii(Tag::Make, "Apple"),
            ascii(Tag::Model, "iPhone 15 Pro"),
            ascii(Tag::DateTimeOriginal, "2024:05:15 14:30:22"),
            rationals(Tag::ExposureTime, &[(1, 250)]),
            rationals(Tag::FNumber, &[(178, 100)]),
            ascii(Tag::GPSLatitudeRef, "N"),
            rationals(Tag::GPSLatitude, &[(21, 1), (1, 1), (4332, 100)]),
            ascii(Tag::GPSLongitudeRef, "E"),
            rationals(Tag::GPSLongitude, &[(105, 1), (51, 1), (828, 100)]),
        ];
        let mut writer = Writer::new();
        fields.iter().for_each(|f| writer.push_field(f));
        let mut notes = Cursor::new(Vec::new());
        writer.write(&mut notes, false).unwrap();
        with_notes(picture, notes.get_ref())
    }

    fn with_notes(picture: &image::RgbImage, notes: &[u8]) -> Vec<u8> {
        let mut jpeg = Cursor::new(Vec::new());
        picture
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let jpeg = jpeg.into_inner();
        let mut out = jpeg[..2].to_vec();
        out.extend([0xff, 0xe1]);
        out.extend(u16::try_from(notes.len() + 8).unwrap().to_be_bytes());
        out.extend(b"Exif\0\0");
        out.extend(notes);
        out.extend(&jpeg[2..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phones_notes_are_read() {
        let taken = read(&samples::iphone_jpeg(&image::RgbImage::new(8, 8)));
        assert_eq!(taken.at.unwrap().to_string(), "2024-05-15 14:30:22");
        assert_eq!(taken.camera.as_deref(), Some("Apple iPhone 15 Pro"));
        let (lat, lon) = taken.position.unwrap();
        assert!((lat - 21.0287).abs() < 1e-4 && (lon - 105.8523).abs() < 1e-4);
        assert_eq!(taken.details["exposure"], "1/250 s");
        assert_eq!(taken.details["aperture"], 1.8);
    }

    #[test]
    fn a_picture_without_notes_says_nothing() {
        let plain = std::fs::read("test_files/exif_orientation_none.jpg").unwrap();
        assert_eq!(read(&plain), Taken::default());
        assert_eq!(read(b"garbage"), Taken::default());
        assert_eq!(orientation(&plain), None);
    }

    #[test]
    fn a_clock_that_was_never_set_is_not_a_date() {
        assert_eq!(clock("0000:00:00 00:00:00"), None);
        assert_eq!(clock("    :  :     :  :  "), None);
        assert_eq!(clock("2024:05"), None);
        assert!(clock("1998:12:31 23:59:59").is_some());
    }
}
