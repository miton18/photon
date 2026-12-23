//! Shared ONNX Runtime plumbing: the process-wide environment and the session
//! constructor used by every `ort`-backed capability.

use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use ort::environment::Environment;
use ort::session::{builder::GraphOptimizationLevel, Session};

/// `ort` allows a single environment per process and every session needs it.
static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();

/// Create the ONNX Runtime environment. Call once, before loading any model; it
/// does NOT require model files.
pub fn init() -> Result<()> {
    let env = ort::init().with_name("photon-ml").build()?;
    let _ = ENVIRONMENT.set(env);
    Ok(())
}

/// Open the ONNX model at `path`, fully optimized and using every CPU.
pub fn open_session(path: &Path) -> Result<Session> {
    let env = ENVIRONMENT
        .get()
        .context("ONNX Runtime environment is not initialized")?;
    build_session(env, path).with_context(|| format!("loading ONNX model {}", path.display()))
}

fn build_session(env: &Environment, path: &Path) -> ort::Result<Session> {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    Session::builder(env)?
        .with_optimization_level(GraphOptimizationLevel::Level3)?
        .with_intra_threads(threads)?
        .commit_from_file(path)
}
