//! The two models run by tract, a runtime written in Rust: nothing native to ship.

use std::path::Path;
use std::sync::Arc;

use tract_onnx::prelude::*;

use super::{fbank, VoiceModel, PRINT_SAMPLES, WINDOW};
use crate::error::{AppError, AppResult};

pub(super) struct Onnx {
    speech: Arc<TypedRunnableModel>,
    prints: Arc<TypedRunnableModel>,
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::Model(format!("voice model: {error}"))
}

fn load(path: &Path, shape: &[usize]) -> AppResult<Arc<TypedRunnableModel>> {
    tract_onnx::onnx()
        // Both models carry notes about their shapes that tract can't read.
        .with_ignore_output_shapes(true)
        .with_ignore_value_info(true)
        .model_for_path(path)
        .and_then(|m| m.with_input_fact(0, InferenceFact::dt_shape(f32::datum_type(), shape)))
        .and_then(|m| m.into_optimized())
        .and_then(|m| m.into_runnable())
        .map_err(failed)
}

impl Onnx {
    pub(super) fn load(speech: &Path, prints: &Path) -> AppResult<Self> {
        Ok(Self { speech: load(speech, &[1, 1, WINDOW])?, prints: load(prints, &[1, 300, fbank::BANDS])? })
    }
}

impl VoiceModel for Onnx {
    fn frames(&self, window: &[f32]) -> AppResult<Vec<usize>> {
        let input = Tensor::from_shape(&[1, 1, WINDOW], window).map_err(failed)?;
        let output = self.speech.run(tvec!(input.into())).map_err(failed)?;
        let scores = output[0].to_plain_array_view::<f32>().map_err(failed)?;
        let classes = scores.shape().last().copied().unwrap_or(1);
        Ok(scores
            .as_slice()
            .ok_or_else(|| failed("unexpected output"))?
            .chunks_exact(classes)
            .map(|frame| frame.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i))
            .collect())
    }

    fn print(&self, samples: &[f32]) -> AppResult<Vec<f32>> {
        debug_assert_eq!(samples.len(), PRINT_SAMPLES);
        let features = fbank::features(samples);
        let input = Tensor::from_shape(&[1, features.len() / fbank::BANDS, fbank::BANDS], &features).map_err(failed)?;
        let output = self.prints.run(tvec!(input.into())).map_err(failed)?;
        Ok(output[0].to_plain_array_view::<f32>().map_err(failed)?.iter().copied().collect())
    }
}
