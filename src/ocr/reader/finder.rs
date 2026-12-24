//! Finds the lines of text in a picture.

use anyhow::{Context, Result};
use image::{imageops, RgbImage};
use std::path::Path;
use tract_onnx::prelude::*;

use super::{
    networks::{input, network, Fitted},
    shapes::{upright, Point, Quad, Rectangle},
};

/// Longer sides are made this long. Pictures are never enlarged.
const LONGEST: f32 = 1280.0;
/// The network takes sides that are a multiple of this.
const STEP: usize = 32;
/// How likely a point is part of a text to be counted as one.
const INK: f32 = 0.2;
/// How likely the points of a line are on average.
const LINE: f32 = 0.4;
/// The network marks the middle of a line. Its edge is this times area / outline further out.
const MISSING_EDGE: f32 = 1.4;
const THINNEST: f32 = 3.0;
const MOST_LINES: usize = 3000;

/// Means and deviations of the pictures the network was trained on, for blue, green and red.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DEVIATION: [f32; 3] = [0.229, 0.224, 0.225];

/// Sizes of picture the network is kept ready for. Pages of one document are mostly of one size.
const KEPT: usize = 4;

pub struct Finder(Fitted);

impl Finder {
    pub fn load(file: &Path) -> Result<Self> {
        Ok(Self(Fitted::new(network(file)?, KEPT)))
    }

    /// Where the lines of text are, in no particular order.
    pub fn find(&self, picture: &RgbImage) -> Result<Vec<Quad>> {
        let (width, height) = picture.dimensions();
        let scale = (LONGEST / width.max(height) as f32).min(1.0);
        let [small_width, small_height] = [width, height].map(|side| {
            let steps = (side as f32 * scale / STEP as f32).round() as usize;
            steps.max(1) * STEP
        });
        let small = imageops::resize(
            picture,
            small_width as u32,
            small_height as u32,
            imageops::FilterType::Triangle,
        );
        let input = input(small_width, small_height, |x, y, plane| {
            let colour = small.get_pixel(x as u32, y as u32).0[2 - plane];
            (f32::from(colour) / 255.0 - MEAN[plane]) / DEVIATION[plane]
        })?;
        let answer = self
            .0
            .plan([small_height, small_width])?
            .run(tvec!(input.into()))?;
        let answer = answer.first().context("the finder gave no answer")?;
        let ink = answer.to_plain_array_view::<f32>()?;
        let ink: Vec<f32> = ink.iter().copied().collect();
        anyhow::ensure!(ink.len() == small_width * small_height, "unexpected finder");
        let back = [
            width as f32 / small_width as f32,
            height as f32 / small_height as f32,
        ];
        let lines = lines(&ink, small_width).into_iter();
        Ok(lines
            .map(|line| upright(line.corners().map(|p| [p[0] * back[0], p[1] * back[1]])))
            .collect())
    }
}

/// The lines in a map that says how likely each point is part of a text.
fn lines(ink: &[f32], width: usize) -> Vec<Rectangle> {
    let mut seen: Vec<bool> = ink.iter().map(|likely| *likely <= INK).collect();
    let mut found = Vec::new();
    for start in 0..ink.len() {
        if seen[start] || found.len() == MOST_LINES {
            continue;
        }
        let outline = patch(&mut seen, start, width);
        let line = Rectangle::around(&outline).filter(|line| {
            line.width.min(line.height) >= THINNEST && likely(ink, width, line) >= LINE
        });
        found.extend(line.map(|line| {
            let (area, outline) = (line.width * line.height, 2.0 * (line.width + line.height));
            line.grown(area * MISSING_EDGE / outline)
        }));
    }
    found
}

/// Marks everything that hangs together with `start` as seen, and gives the ends of its rows.
fn patch(seen: &mut [bool], start: usize, width: usize) -> Vec<Point> {
    let mut rows: std::collections::BTreeMap<usize, (usize, usize)> = Default::default();
    let height = seen.len() / width;
    let mut next = vec![start];
    seen[start] = true;
    while let Some(at) = next.pop() {
        let (x, y) = (at % width, at / width);
        let row = rows.entry(y).or_insert((x, x));
        *row = (row.0.min(x), row.1.max(x));
        for y in y.saturating_sub(1)..=(y + 1).min(height - 1) {
            for x in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                let near = y * width + x;
                if !seen[near] {
                    seen[near] = true;
                    next.push(near);
                }
            }
        }
    }
    let ends = |(y, (left, right)): (usize, (usize, usize))| {
        [[left as f32, y as f32], [right as f32, y as f32]]
    };
    rows.into_iter().flat_map(ends).collect()
}

/// How likely the points in `line` are part of a text, on average.
fn likely(ink: &[f32], width: usize, line: &Rectangle) -> f32 {
    let height = ink.len() / width;
    let corners = line.corners();
    let range = |axis: usize, end: usize| {
        let on_axis = corners.map(|p| p[axis]);
        let low = on_axis.iter().copied().fold(f32::MAX, f32::min).max(0.0);
        let high = on_axis.iter().copied().fold(0.0, f32::max);
        low as usize..=(high.ceil() as usize).min(end - 1)
    };
    let (mut sum, mut count) = (0.0, 0u32);
    for y in range(1, height) {
        for x in range(0, width) {
            if line.contains([x as f32, y as f32]) {
                sum += ink[y * width + x];
                count += 1;
            }
        }
    }
    sum / count.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map 60 points wide with rectangles of ink on it: left, top, right, bottom, how likely.
    fn map(patches: &[(usize, usize, usize, usize, f32)]) -> Vec<f32> {
        let mut ink = vec![0.0; 60 * 40];
        for (left, top, right, bottom, likely) in patches {
            for y in *top..*bottom {
                ink[y * 60 + left..y * 60 + right].fill(*likely);
            }
        }
        ink
    }

    #[test]
    fn every_patch_of_ink_is_a_line_and_specks_are_not() {
        let found = lines(
            &map(&[
                (5, 5, 46, 10, 0.9),
                (5, 20, 26, 25, 0.8),
                (50, 30, 52, 32, 0.9),
                (30, 20, 50, 25, 0.3),
            ]),
            60,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        // 40 by 4 between the outer points, and 160 * 1.4 / 88 more on every side
        let long = found[0].width.max(found[0].height);
        assert!(
            (long - 40.0 - 2.0 * 160.0 * 1.4 / 88.0).abs() < 0.01,
            "{long}"
        );
        assert_eq!(found[0].centre, [25.0, 7.0]);
    }

    #[test]
    fn an_empty_map_has_no_lines() {
        assert!(lines(&map(&[]), 60).is_empty());
    }
}
