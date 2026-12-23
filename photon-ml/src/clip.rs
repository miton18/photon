//! CLIP-style image + text encoders (SigLIP 2, multilingual) via ONNX Runtime
//! (`ort`).
//!
//! Produces L2-normalized embeddings in a shared image/text space so the Photon
//! server can match free-text queries against photo content by cosine
//! similarity. Loading is fallible and non-panicking: if a model file is absent
//! the capability simply reports "not loaded" and the endpoint returns 503.

use std::path::Path;
use std::sync::Mutex;

use anyhow::{anyhow, Context, Result};
use image::imageops::FilterType;
use ort::session::Session;
use ort::value::Tensor;
use tokenizers::Tokenizer;

use crate::onnx::open_session;

/// SigLIP 2 preprocessing (big_vision `siglip2_b16_256`): the whole image is
/// stretched to a square — no crop, so nothing at the edges is lost — and scaled
/// to [-1, 1].
const IMAGE_SIZE: u32 = 256;
/// Text context length the model was trained with; shorter queries are padded.
const CONTEXT_LEN: usize = 64;
/// Gemma vocabulary special ids.
const PAD_ID: i64 = 0;
const EOS_ID: i64 = 1;

/// Lowest cosine similarity at which a photo counts as a match for a query. This
/// is a property of the MODEL, not of the search: SigLIP scores are much lower
/// than CLIP's (good matches sit around 0.08–0.15). 0.07 was the best trade-off
/// on 38 everyday French queries over ~900 labelled photos (recall 0.82,
/// precision 0.62).
pub const MIN_SCORE: f32 = 0.07;

/// Loaded encoders. Sessions are wrapped in a `Mutex` because `ort` session
/// `run` takes `&mut self`; inference is CPU-bound and serialized per request.
pub struct Clip {
    image: Mutex<Session>,
    text: Mutex<Session>,
    tokenizer: Tokenizer,
    /// Embedding dimension, inferred from the text encoder's first run.
    pub dim: usize,
}

impl Clip {
    /// Try to load both encoders and the tokenizer. Returns `Ok(None)`
    /// (capability unavailable) when any file is missing, `Err` only on a genuine
    /// load failure.
    pub fn try_load(
        image_path: &Path,
        text_path: &Path,
        tokenizer_path: &Path,
    ) -> Result<Option<Self>> {
        if !image_path.exists() || !text_path.exists() || !tokenizer_path.exists() {
            return Ok(None);
        }
        let tokenizer = Tokenizer::from_file(tokenizer_path)
            .map_err(|e| anyhow!("loading tokenizer {}: {e}", tokenizer_path.display()))?;
        let clip = Self {
            image: Mutex::new(open_session(image_path)?),
            text: Mutex::new(open_session(text_path)?),
            tokenizer,
            // Re-derived from the first text run below.
            dim: 0,
        };
        let probe = clip.embed_text("dim probe")?;
        Ok(Some(Self {
            dim: probe.len(),
            ..clip
        }))
    }

    /// Embed raw image bytes into the shared space (L2-normalized).
    pub fn embed_image(&self, bytes: &[u8]) -> Result<Vec<f32>> {
        let img = image::load_from_memory(bytes)
            .context("decoding image")?
            .to_rgb8();
        let resized =
            image::imageops::resize(&img, IMAGE_SIZE, IMAGE_SIZE, FilterType::Triangle);
        // CHW f32 in [-1, 1].
        let plane = (IMAGE_SIZE * IMAGE_SIZE) as usize;
        let mut data = vec![0f32; 3 * plane];
        for (i, px) in resized.pixels().enumerate() {
            for c in 0..3 {
                data[c * plane + i] = px[c] as f32 / 127.5 - 1.0;
            }
        }
        let input = Tensor::from_array((
            vec![1usize, 3, IMAGE_SIZE as usize, IMAGE_SIZE as usize],
            data,
        ))?;
        let mut sess = self.image.lock().expect("clip image lock");
        let outputs = sess.run(ort::inputs![input])?;
        Ok(l2_normalize(&pooled_output(&outputs)?))
    }

    /// Embed a free-text query, in any language, into the same space
    /// (L2-normalized).
    pub fn embed_text(&self, text: &str) -> Result<Vec<f32>> {
        let input = Tensor::from_array((vec![1usize, CONTEXT_LEN], self.tokenize(text)?))?;
        let mut sess = self.text.lock().expect("clip text lock");
        let outputs = sess.run(ort::inputs![input])?;
        Ok(l2_normalize(&pooled_output(&outputs)?))
    }

    /// Lowercase (the model only ever saw lowercase text), encode, end with EOS,
    /// then pad to the context length. A long query is cut but keeps its EOS.
    fn tokenize(&self, text: &str) -> Result<Vec<i64>> {
        let encoding = self
            .tokenizer
            .encode(text.to_lowercase(), false)
            .map_err(|e| anyhow!("tokenizing query: {e}"))?;
        Ok(frame_tokens(encoding.get_ids()))
    }
}

/// `ids… <eos> <pad>…`, exactly [`CONTEXT_LEN`] long.
fn frame_tokens(ids: &[u32]) -> Vec<i64> {
    let mut out: Vec<i64> = ids
        .iter()
        .take(CONTEXT_LEN - 1)
        .map(|&id| i64::from(id))
        .collect();
    out.push(EOS_ID);
    out.resize(CONTEXT_LEN, PAD_ID);
    out
}

/// The sentence/image embedding of an encoder. The usual ONNX exports also return
/// the per-token `last_hidden_state`, and list it first.
fn pooled_output(outputs: &ort::session::SessionOutputs) -> Result<Vec<f32>> {
    match outputs.get("pooler_output") {
        Some(v) => Ok(v.try_extract_tensor::<f32>()?.1.to_vec()),
        None => Ok(first_f32_output(outputs)?.1),
    }
}

/// L2-normalize a vector; a zero vector is returned unchanged.
fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter().map(|x| x / norm).collect()
    } else {
        v.to_vec()
    }
}

/// Extract the first tensor output as an owned `(shape, data)` pair.
pub fn first_f32_output(
    outputs: &ort::session::SessionOutputs,
) -> Result<(Vec<usize>, Vec<f32>)> {
    let (name, _) = outputs
        .iter()
        .next()
        .ok_or_else(|| anyhow!("model produced no outputs"))?;
    let (shape, data) = outputs[name].try_extract_tensor::<f32>()?;
    Ok((shape.iter().map(|&d| d as usize).collect(), data.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_tokens_appends_eos_and_pads() {
        let ids = frame_tokens(&[2039, 28646, 51279]);
        assert_eq!(ids.len(), CONTEXT_LEN);
        assert_eq!(ids[..5], [2039, 28646, 51279, EOS_ID, PAD_ID]);
    }

    #[test]
    fn frame_tokens_keeps_eos_when_the_query_is_too_long() {
        let ids = frame_tokens(&[7; 200]);
        assert_eq!(ids.len(), CONTEXT_LEN);
        assert_eq!(ids[CONTEXT_LEN - 2..], [7, EOS_ID]);
    }

    /// Runs only where the real models are installed (`PHOTON_ML_MODELS_DIR`).
    #[test]
    #[ignore = "needs the SigLIP 2 model files"]
    fn french_and_english_queries_agree() {
        crate::onnx::init().unwrap();
        let config = crate::config::Config::from_env();
        let clip = Clip::try_load(
            &config.model_path(&config.clip_image_file),
            &config.model_path(&config.clip_text_file),
            &config.model_path(&config.clip_tokenizer_file),
        )
        .unwrap()
        .expect("model files present");
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        let fr = clip.embed_text("Une voiture jaune").unwrap();
        let same = dot(&fr, &clip.embed_text("a yellow car").unwrap());
        let other = dot(&fr, &clip.embed_text("a birthday cake").unwrap());
        assert!(same > other + 0.1, "same {same}, other {other}");
    }
}
