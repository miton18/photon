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

/// Lowest cosine similarity at which a photo counts as a match, for a model
/// without a [`Calibration`]. Rough: see there why.
const UNCALIBRATED_MIN_SCORE: f32 = 0.07;

/// What makes scores comparable from one query and one photo to the next.
///
/// Raw similarities have a baseline that has nothing to do with the content: some
/// queries ("zzzz") are fairly close to every photo, and some photos (screenshots,
/// documents, blurry shots) are fairly close to every query. A fixed threshold then
/// returns half of the library. Both baselines are removed here, on the query side
/// only, so the stored photo vectors stay as they are:
///   - `query_offset`, the common part of everyday queries, is subtracted from the
///     query, which cancels the photo's baseline;
///   - the score of the average photo (`image_mean`) is added to the threshold,
///     which cancels the query's baseline.
#[derive(serde::Deserialize)]
struct Calibration {
    /// The model it was measured on; useless with any other.
    model: String,
    /// How far above the average photo a match must be.
    min_margin: f32,
    /// Mean vector of ~1800 varied public photos (Open Images).
    image_mean: Vec<f32>,
    /// 0.8 x the mean vector of 80 everyday French nouns.
    query_offset: Vec<f32>,
}

impl Calibration {
    /// The built-in calibration, if it belongs to this model.
    fn for_model(name: &str, dim: usize) -> Result<Option<Self>> {
        let c: Self = serde_json::from_str(include_str!("siglip2_calibration.json"))
            .context("reading the search calibration")?;
        Ok((c.model == name && c.image_mean.len() == dim && c.query_offset.len() == dim)
            .then_some(c))
    }

    fn apply(&self, embedding: &[f32]) -> Query {
        let shifted: Vec<f32> = embedding
            .iter()
            .zip(&self.query_offset)
            .map(|(x, o)| x - o)
            .collect();
        let embedding = l2_normalize(&shifted);
        let average_photo: f32 = embedding
            .iter()
            .zip(&self.image_mean)
            .map(|(x, m)| x * m)
            .sum();
        Query {
            embedding,
            min_score: average_photo + self.min_margin,
        }
    }
}

/// A search query, ready to be compared with photo vectors.
pub struct Query {
    /// L2-normalized.
    pub embedding: Vec<f32>,
    /// Cosine similarity from which a photo matches THIS query.
    pub min_score: f32,
}

/// Loaded encoders. Sessions are wrapped in a `Mutex` because `ort` session
/// `run` takes `&mut self`; inference is CPU-bound and serialized per request.
pub struct Clip {
    image: Mutex<Session>,
    text: Mutex<Session>,
    tokenizer: Tokenizer,
    calibration: Option<Calibration>,
    /// Embedding dimension, inferred from the text encoder's first run.
    pub dim: usize,
}

impl Clip {
    /// Try to load both encoders and the tokenizer. Returns `Ok(None)`
    /// (capability unavailable) when any file is missing, `Err` only on a genuine
    /// load failure.
    pub fn try_load(
        model_name: &str,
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
            calibration: None,
            // Re-derived from the first text run below.
            dim: 0,
        };
        let dim = clip.encode_text("dim probe")?.len();
        let calibration = Calibration::for_model(model_name, dim)?;
        if calibration.is_none() {
            tracing::warn!(model_name, dim, "no search calibration for this model");
        }
        Ok(Some(Self {
            dim,
            calibration,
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

    /// Embed a free-text query, in any language, into the same space.
    pub fn embed_query(&self, text: &str) -> Result<Query> {
        let embedding = self.encode_text(text)?;
        Ok(match &self.calibration {
            Some(c) => c.apply(&embedding),
            None => Query {
                embedding,
                min_score: UNCALIBRATED_MIN_SCORE,
            },
        })
    }

    fn encode_text(&self, text: &str) -> Result<Vec<f32>> {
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

    #[test]
    fn calibration_only_applies_to_its_model() {
        let load = |name, dim| Calibration::for_model(name, dim).unwrap().is_some();
        assert!(load("siglip2-base-patch16-256", 768));
        assert!(!load("siglip2-base-patch16-256", 512));
        assert!(!load("ViT-B-32", 768));
    }

    /// A photo passes when it is `min_margin` above the average photo for the
    /// shifted query, whatever the baselines were.
    #[test]
    fn calibration_removes_both_baselines() {
        let c = Calibration {
            model: String::new(),
            min_margin: 0.1,
            image_mean: vec![0.6, 0.0, 0.8],
            query_offset: vec![0.0, 0.0, 0.8],
        };
        let q = c.apply(&[0.6, 0.0, 0.8]);
        assert_eq!(q.embedding, [1.0, 0.0, 0.0]);
        assert!((q.min_score - 0.7).abs() < 1e-6, "got {}", q.min_score);
    }

    /// Runs only where the real models are installed (`PHOTON_ML_MODELS_DIR`).
    #[test]
    #[ignore = "needs the SigLIP 2 model files"]
    fn french_and_english_queries_agree() {
        crate::onnx::init().unwrap();
        let config = crate::config::Config::from_env();
        let clip = Clip::try_load(
            &config.clip_model_name,
            &config.model_path(&config.clip_image_file),
            &config.model_path(&config.clip_text_file),
            &config.model_path(&config.clip_tokenizer_file),
        )
        .unwrap()
        .expect("model files present");
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        let fr = clip.encode_text("Une voiture jaune").unwrap();
        let same = dot(&fr, &clip.encode_text("a yellow car").unwrap());
        let other = dot(&fr, &clip.encode_text("a birthday cake").unwrap());
        assert!(same > other + 0.1, "same {same}, other {other}");
    }
}
