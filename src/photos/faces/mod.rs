//! Finds faces and tells whether two are the same person, on this machine only: YuNet finds
//! them, SFace turns each into 128 numbers that lie close together for one person.

pub mod groups;
pub mod models;

use std::borrow::Cow;

use image::{imageops, DynamicImage, GenericImageView, Rgb, RgbImage};

pub use groups::Embedding;
pub use models::Models;

/// How sure the detector must be.
const MIN_SCORE: f32 = 0.75;
/// Faces smaller than this many pixels, or this share of the picture's longest side, are people
/// in the background and too coarse to compare.
const MIN_PIXELS: f32 = 44.0;
const MIN_SHARE: f32 = 0.025;
/// Two boxes that share more than this are one face.
const SAME_BOX: f32 = 0.3;
const MAX_FACES: usize = 60;

/// Where a face is, in pixels of the picture.
#[derive(Debug, Clone)]
pub struct Found {
    pub score: f32,
    /// Left, top, width, height.
    pub area: [f32; 4],
    /// Eyes, nose, corners of the mouth.
    pub marks: [[f32; 2]; 5],
}

/// A face as it is stored.
#[derive(Debug, Clone)]
pub struct Face {
    pub score: f32,
    /// Left, top, width, height as shares of the picture's sides.
    pub area: [f32; 4],
    pub embedding: Embedding,
}

/// Every face in the picture worth comparing, largest first.
pub fn read(models: &Models, picture: &DynamicImage) -> anyhow::Result<Vec<Face>> {
    // Copied only when it has to be: this can be 400 MB.
    let pixels = match picture {
        DynamicImage::ImageRgb8(pixels) => Cow::Borrowed(pixels),
        other => Cow::Owned(other.to_rgb8()),
    };
    let (width, height) = (pixels.width() as f32, pixels.height() as f32);
    let mut found = find(models, &pixels)?;
    found.retain(|f| {
        let side = f.area[2].min(f.area[3]);
        side >= MIN_PIXELS && side >= MIN_SHARE * width.max(height)
    });
    found.sort_by(|a, b| (b.area[2] * b.area[3]).total_cmp(&(a.area[2] * a.area[3])));
    found.truncate(MAX_FACES);
    found
        .iter()
        .map(|f| {
            let [x, y, w, h] = f.area;
            Ok(Face {
                score: f.score,
                area: [x / width, y / height, w / width, h / height],
                embedding: models.embed(&aligned(&pixels, &f.marks))?,
            })
        })
        .collect()
}

/// Looks at the picture at every size the detector takes: small faces need the large one, faces
/// that fill the picture the small one.
fn find(models: &Models, picture: &RgbImage) -> anyhow::Result<Vec<Found>> {
    let longest = picture.width().max(picture.height());
    let mut all: Vec<Found> = Vec::new();
    for detector in models.detectors() {
        // The larger size shows nothing new in a small picture.
        if detector.side > models::SMALL_SIDE && longest <= models::SMALL_SIDE {
            continue;
        }
        let scale = (detector.side as f32 / longest as f32).min(1.0);
        let side = |pixels: u32| ((pixels as f32 * scale) as u32).max(1);
        let small = imageops::thumbnail(picture, side(picture.width()), side(picture.height()));
        for mut face in detector.run(&small)? {
            face.area = face.area.map(|v| v / scale);
            face.marks = face.marks.map(|m| m.map(|v| v / scale));
            all.push(face);
        }
    }
    Ok(without_repeats(all))
}

fn without_repeats(mut found: Vec<Found>) -> Vec<Found> {
    found.retain(|f| f.score >= MIN_SCORE);
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Found> = Vec::new();
    for face in found {
        if kept.iter().all(|k| overlap(&k.area, &face.area) < SAME_BOX) {
            kept.push(face);
        }
    }
    kept
}

/// Shared area over covered area.
fn overlap(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let along = |i: usize| ((a[i] + a[i + 2]).min(b[i] + b[i + 2]) - a[i].max(b[i])).max(0.0);
    let shared = along(0) * along(1);
    shared / (a[2] * a[3] + b[2] * b[3] - shared).max(f32::EPSILON)
}

/// Where SFace expects the marks in its 112 by 112 picture.
const MARKS: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

/// The face turned, scaled and moved so its marks lie where the model expects them.
fn aligned(picture: &RgbImage, marks: &[[f32; 2]; 5]) -> RgbImage {
    let middle = |points: &[[f32; 2]; 5]| {
        let sum = points
            .iter()
            .fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
        sum.map(|v| v / 5.0)
    };
    let (from, to) = (middle(marks), middle(&MARKS));
    // Least squares for a turn and a scale, written as one complex number.
    let (mut re, mut im, mut size) = (0.0f32, 0.0f32, 0.0f32);
    for (mark, target) in marks.iter().zip(&MARKS) {
        let (sx, sy) = (mark[0] - from[0], mark[1] - from[1]);
        let (tx, ty) = (target[0] - to[0], target[1] - to[1]);
        re += sx * tx + sy * ty;
        im += sx * ty - sy * tx;
        size += sx * sx + sy * sy;
    }
    let size = size.max(f32::EPSILON);
    let (re, im) = (re / size, im / size);
    let whole = (re * re + im * im).max(f32::EPSILON);
    // Shrunk by averaging first when the face is much larger than needed.
    let shrink = (1.0 / whole.sqrt() / 2.0).max(1.0);
    let source;
    let picture = if shrink > 1.0 {
        let side = |pixels: u32| ((pixels as f32 / shrink) as u32).max(1);
        source = imageops::thumbnail(picture, side(picture.width()), side(picture.height()));
        &source
    } else {
        picture
    };
    RgbImage::from_fn(models::FACE_SIDE, models::FACE_SIDE, |x, y| {
        let (dx, dy) = (x as f32 - to[0], y as f32 - to[1]);
        let at_x = (re * dx + im * dy) / whole + from[0];
        let at_y = (re * dy - im * dx) / whole + from[1];
        between(picture, at_x / shrink, at_y / shrink)
    })
}

/// The colour between pixels; black outside the picture.
fn between(picture: &RgbImage, x: f32, y: f32) -> Rgb<u8> {
    let (left, top) = (x.floor(), y.floor());
    let (fx, fy) = (x - left, y - top);
    let at = |dx: i64, dy: i64| {
        let (x, y) = (left as i64 + dx, top as i64 + dy);
        match (u32::try_from(x), u32::try_from(y)) {
            (Ok(x), Ok(y)) if picture.in_bounds(x, y) => picture.get_pixel(x, y).0,
            _ => [0; 3],
        }
    };
    let corners = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
    Rgb(std::array::from_fn(|c| {
        let [a, b, d, e] = corners.map(|p| f32::from(p[c]));
        let upper = a * (1.0 - fx) + b * fx;
        let lower = d * (1.0 - fx) + e * fx;
        (upper * (1.0 - fy) + lower * fy).round() as u8
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(score: f32, area: [f32; 4]) -> Found {
        Found {
            score,
            area,
            marks: [[0.0; 2]; 5],
        }
    }

    #[test]
    fn one_face_seen_twice_is_one() {
        let kept = without_repeats(vec![
            face(0.8, [10.0, 10.0, 50.0, 60.0]),
            face(0.95, [12.0, 9.0, 50.0, 62.0]),
            face(0.9, [200.0, 10.0, 50.0, 60.0]),
            face(0.5, [400.0, 10.0, 50.0, 60.0]),
        ]);
        let scores: Vec<f32> = kept.iter().map(|f| f.score).collect();
        assert_eq!(scores, [0.95, 0.9]);
    }

    #[test]
    fn a_face_already_in_place_is_not_changed() {
        let picture = RgbImage::from_fn(112, 112, |x, y| Rgb([x as u8 * 2, y as u8 * 2, 90]));
        assert_eq!(aligned(&picture, &MARKS), picture);
    }

    #[test]
    fn alignment_undoes_turning_and_scaling() {
        // A quarter turn, four times as large: what is up in the result was to the right.
        let picture = RgbImage::from_fn(448, 448, |x, _| Rgb([(x / 2) as u8, 0, 0]));
        let marks = MARKS.map(|[x, y]| [(112.0 - y) * 4.0, x * 4.0]);
        let upright = aligned(&picture, &marks);
        let row = |y| f32::from(upright.get_pixel(56, y).0[0]);
        assert!(
            row(10) > row(56) && row(56) > row(100),
            "{} {} {}",
            row(10),
            row(56),
            row(100)
        );
        assert!((row(56) - 112.0).abs() < 6.0, "{}", row(56));
    }
}
