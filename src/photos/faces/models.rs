//! The two networks, run by tract in plain Rust. Their files are not part of the program:
//! scripts/fetch-models.sh gets them, and without them photos are shown without people.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use image::RgbImage;
use tract_onnx::prelude::*;

use super::{groups::DIMENSIONS, Embedding, Found};

pub const DETECTOR: &str = "face_detection_yunet_2023mar.onnx";
pub const RECOGNIZER: &str = "face_recognition_sface_2021dec.onnx";

/// Sides of the square the detector looks at.
pub const SMALL_SIDE: u32 = 640;
const LARGE_SIDE: u32 = 1280;
/// Side of the square the recogniser looks at.
pub const FACE_SIDE: u32 = 112;

type Plan = Arc<TypedRunnableModel>;

/// Whether both files are there.
pub fn installed(dir: &Path) -> bool {
    [DETECTOR, RECOGNIZER]
        .iter()
        .all(|name| dir.join(name).is_file())
}

pub struct Models {
    detectors: [Detector; 2],
    recognizer: Plan,
}

pub struct Detector {
    pub side: u32,
    plan: Plan,
}

impl Models {
    /// Reads both files; takes a second.
    pub fn load(dir: &Path) -> Result<Self> {
        let detector = |side| {
            Ok::<_, anyhow::Error>(Detector {
                side,
                plan: plan(&dir.join(DETECTOR), side)?,
            })
        };
        Ok(Self {
            detectors: [detector(SMALL_SIDE)?, detector(LARGE_SIDE)?],
            recognizer: plan(&dir.join(RECOGNIZER), FACE_SIDE)?,
        })
    }

    pub fn detectors(&self) -> &[Detector] {
        &self.detectors
    }

    /// An aligned face as a point on the unit sphere.
    pub fn embed(&self, face: &RgbImage) -> Result<Embedding> {
        let answer = run(&self.recognizer, face, FACE_SIDE, [0, 1, 2])?;
        let numbers = answer.first().context("the recogniser gave no answer")?;
        anyhow::ensure!(numbers.len() == DIMENSIONS, "unexpected recogniser");
        Ok(Embedding::new(numbers))
    }
}

/// The file was exported for one size and says so for every layer; those notes are dropped so it
/// can be planned for another.
fn plan(file: &Path, side: u32) -> Result<Plan> {
    let side = side as usize;
    tract_onnx::onnx()
        .with_ignore_output_shapes(true)
        .with_ignore_value_info(true)
        .model_for_path(file)?
        .with_input_fact(0, f32::fact([1, 3, side, side]).into())?
        .into_optimized()?
        .into_runnable()
        .with_context(|| file.display().to_string())
}

/// Runs a network on a picture in the top left corner of its square, colours in the given order.
fn run(plan: &Plan, picture: &RgbImage, side: u32, order: [usize; 3]) -> Result<Vec<Vec<f32>>> {
    let side = side as usize;
    let mut input = vec![0f32; 3 * side * side];
    for (x, y, pixel) in picture.enumerate_pixels() {
        for (plane, colour) in order.into_iter().enumerate() {
            input[(plane * side + y as usize) * side + x as usize] = f32::from(pixel.0[colour]);
        }
    }
    let input = Tensor::from_shape(&[1, 3, side, side], &input)?;
    let answers = plan.run(tvec!(input.into()))?;
    answers
        .iter()
        .map(|a| Ok(a.to_plain_array_view::<f32>()?.iter().copied().collect()))
        .collect()
}

impl Detector {
    /// Faces in a picture no larger than `side`, repeats included.
    pub fn run(&self, picture: &RgbImage) -> Result<Vec<Found>> {
        // Three grids of cells, each giving a class, an objectness, a box and five marks.
        let answers = run(&self.plan, picture, self.side, [2, 1, 0])?;
        anyhow::ensure!(answers.len() == 12, "unexpected detector");
        let mut found = Vec::new();
        for (grid, cell) in [8u32, 16, 32].into_iter().enumerate() {
            let columns = (self.side / cell) as usize;
            let [class, object, area, marks] = [0, 3, 6, 9].map(|kind| &answers[kind + grid]);
            let cell = cell as f32;
            for i in 0..class.len() {
                let score = (class[i].clamp(0.0, 1.0) * object[i].clamp(0.0, 1.0)).sqrt();
                if score < super::MIN_SCORE {
                    continue;
                }
                let (column, row) = ((i % columns) as f32, (i / columns) as f32);
                let b = &area[i * 4..i * 4 + 4];
                let (width, height) = (b[2].exp() * cell, b[3].exp() * cell);
                let m = &marks[i * 10..i * 10 + 10];
                found.push(Found {
                    score,
                    area: [
                        (column + b[0]) * cell - width / 2.0,
                        (row + b[1]) * cell - height / 2.0,
                        width,
                        height,
                    ],
                    marks: std::array::from_fn(|k| {
                        [(m[2 * k] + column) * cell, (m[2 * k + 1] + row) * cell]
                    }),
                });
            }
        }
        Ok(found)
    }
}
