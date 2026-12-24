//! What the two networks have in common. tract runs them in plain Rust.

use anyhow::{Context, Result};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tract_onnx::prelude::*;

pub type Plan = Arc<TypedSimplePlan>;

/// Reads a network whose file may say for which size of picture it was made; that is left out.
pub fn network(file: &Path) -> Result<InferenceModel> {
    tract_onnx::onnx()
        .with_ignore_output_shapes(true)
        .with_ignore_value_info(true)
        .model_for_path(file)
        .with_context(|| file.display().to_string())
}

/// Prepares a network for pictures of a size, which may be left open with a symbol.
pub fn plan(mut network: InferenceModel, height: TDim, width: TDim) -> Result<Plan> {
    let shape = tvec!(1.to_dim(), 3.to_dim(), height, width);
    network.set_input_fact(0, f32::fact(shape).into())?;
    network.into_optimized()?.into_runnable()
}

/// A network prepared for pictures of the sizes that came last. One prepared for a size takes half
/// the time of one prepared for any, but the preparation takes a tenth of a second and 10 MB.
pub struct Fitted {
    network: InferenceModel,
    kept: usize,
    /// By height and width, the last used at the end.
    ready: Mutex<Vec<([usize; 2], Plan)>>,
}

impl Fitted {
    pub fn new(network: InferenceModel, kept: usize) -> Self {
        Self {
            network,
            kept,
            ready: Mutex::default(),
        }
    }

    pub fn plan(&self, size: [usize; 2]) -> Result<Plan> {
        let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        let plan = match ready.iter().position(|(of, _)| *of == size) {
            Some(at) => ready.remove(at).1,
            None => plan(self.network.clone(), size[0].to_dim(), size[1].to_dim())?,
        };
        if ready.len() == self.kept {
            ready.remove(0);
        }
        ready.push((size, plan.clone()));
        Ok(plan)
    }
}

/// What a network is given: `value(x, y, plane)` for blue, green and red.
pub fn input(
    width: usize,
    height: usize,
    value: impl Fn(usize, usize, usize) -> f32,
) -> Result<Tensor> {
    let mut input = Vec::with_capacity(3 * width * height);
    for plane in 0..3 {
        for y in 0..height {
            input.extend((0..width).map(|x| value(x, y, plane)));
        }
    }
    Tensor::from_shape(&[1, 3, height, width], &input)
}
