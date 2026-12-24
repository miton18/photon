# photon-ml — CLIP embedding + OCR + face sidecar (Rust)

A small, CPU-friendly **Rust** ([axum](https://github.com/tokio-rs/axum)) service
that gives Photon **open-vocabulary context recognition**: it turns images and
text into vectors in the **same** embedding space (CLIP-style, with the
multilingual [SigLIP 2](https://huggingface.co/google/siglip2-base-patch16-256) model), so a free-text query like `yellow car` / `voiture jaune` can be
matched against photo *content* by cosine similarity — no fixed label set.

It also does **OCR** (text extraction) so any text inside a photo (signs, labels,
documents) becomes searchable in Photon, and **face detection + embedding** so
the server can cluster faces into People.

This is a drop-in replacement for the former Python/FastAPI sidecar: the HTTP
contract (paths + request/response JSON) is **identical**, so the Rust server's
`MlClient` (`server/src/ml.rs`) is unchanged. The whole project is now Rust.

The server (`server/`) talks to this sidecar over HTTP and is gated entirely on
the `PHOTON_ML_URL` env var: when unset, the server never calls this service and
runs exactly as before (offline).

## Inference stack

| Capability | Library | Runtime | Models |
|------------|---------|---------|--------|
| Image/text embeddings | [`ort`](https://crates.io/crates/ort) 2.0.0-rc.15 (ONNX Runtime), [`tokenizers`](https://crates.io/crates/tokenizers) | ONNX Runtime (bundled) | SigLIP 2 base (Apache-2.0) ONNX, 4-bit |
| OCR | [`ocrs`](https://crates.io/crates/ocrs) 0.14 (+ [`rten`](https://crates.io/crates/rten) 0.28) | rten (pure Rust) | ocrs detection + recognition `.onnx` |
| Faces | [`ort`](https://crates.io/crates/ort) (AuraFace: SCRFD + ArcFace) | ONNX Runtime (bundled) | AuraFace pack (Apache-2.0) ONNX |

ONNX Runtime is fetched and **statically bundled into the binary** at build time
via `ort`'s `download-binaries` feature — no preinstalled `libonnxruntime` is
required at runtime. Image decoding/preprocessing uses the [`image`](https://crates.io/crates/image)
crate.

## Endpoints

| Method | Path           | Body                       | Response                          |
|--------|----------------|----------------------------|-----------------------------------|
| GET    | `/health`      | —                          | `{"status":"ok","model":…,"dim":768,"ocr":{…},"faces":{…},"clip_loaded":bool}` |
| POST   | `/embed/image` | raw image bytes            | `{"embedding": [f32; dim]}` (L2-normalized) |
| POST   | `/embed/text`  | `{"text": "voiture jaune"}` | `{"embedding": [f32; dim], "min_score": f32}` (L2-normalized) |
| POST   | `/ocr`         | raw image bytes            | `{"text": "joined\ntext", "lines": ["per","line"]}` |
| POST   | `/faces`       | raw image bytes            | `{"faces": [{"bbox":[x,y,w,h], "embedding":[f32; 512], "score":0.99}]}` (embeddings L2-normalized) |

Embeddings are L2-normalized, so a dot product equals cosine similarity.
`min_score` is the similarity from which a photo counts as a match for this query.
It changes with each query: the text vector and the threshold are calibrated for
the default model (`src/siglip2_calibration.json`), because some queries and some
photos, screenshots above all, are close to everything. With another model, set
`PHOTON_CLIP_MODEL` to its name: the calibration is then left out, for a fixed and
rougher threshold. `/ocr`
returns the recognized text both joined (newline-separated) and per-line; an
image with no detectable text yields an empty string + empty list (HTTP 200).
`/faces` returns one entry per detected face (`bbox` is `[x,y,w,h]` in pixels); an
image with no faces yields an empty list (HTTP 200).

Face embeddings are **sensitive**: the server stores them server-side only and
never returns them in any API response. Clustering into People happens in the
Rust server.

**Resilience:** every endpoint is non-panicking. A missing model file does not
crash the service — that capability is simply disabled, `/health` reports it as
`loaded: false`, and the endpoint returns HTTP 503 with `{"error": …}`. An
undecodable image returns 400. The server's `MlClient` treats any non-200 as "ML
unavailable", so the exact error body is not load-bearing.

## Models & configuration

Models are loaded **once at startup** from a single directory (`PHOTON_ML_MODELS_DIR`,
default `/models`). Per-capability file names are overridable by env so models can
be swapped without code changes (same spirit as the original sidecar):

| Env var | Default | Purpose |
|---------|---------|---------|
| `PHOTON_ML_MODELS_DIR` | `/models` | directory all model files are read from |
| `PHOTON_CLIP_MODEL` | `siglip2-base-patch16-256` | model name reported by `/health` |
| `PHOTON_CLIP_IMAGE_MODEL` | `siglip2_image.onnx` | SigLIP 2 image encoder ONNX file |
| `PHOTON_CLIP_TEXT_MODEL` | `siglip2_text.onnx` | SigLIP 2 text encoder ONNX file |
| `PHOTON_CLIP_TOKENIZER` | `siglip2_tokenizer.json` | tokenizer of the text encoder |
| `PHOTON_OCR_LANGS` | `en,fr` | OCR langs reported by `/health` |
| `PHOTON_OCR_DETECTION_MODEL` | `text-detection.onnx` | ocrs detection model |
| `PHOTON_OCR_RECOGNITION_MODEL` | `text-recognition.onnx` | ocrs recognition model |
| `PHOTON_FACE_MODEL` | `auraface` | face pack name reported by `/health` |
| `PHOTON_FACE_DETECTION_MODEL` | `scrfd.onnx` | AuraFace SCRFD detector ONNX (Apache-2.0) |
| `PHOTON_FACE_RECOGNITION_MODEL` | `auraface.onnx` | AuraFace/ArcFace 512-d embedder ONNX (Apache-2.0) |
| `RUST_LOG` | `info` | tracing filter |

Expected model formats:

- **Image encoder**: input `[1,3,256,256]` f32 in `[-1, 1]` (RGB, CHW, whole image
  stretched to a square), output `pooler_output` `[1, dim]` (768 for SigLIP 2 base).
- **Text encoder**: input `[1,64]` int64 token ids (lowercased text, Gemma
  tokenizer, `<eos>`, padded with 0), output `pooler_output` `[1, dim]`. `dim` is
  inferred from it at startup and reported by `/health`.
- **OCR**: ocrs `.onnx` (or `.rten`) detection + recognition models.
- **SCRFD** (detection, AuraFace): input `[1,3,640,640]` f32, `(px-127.5)/128`
  RGB CHW (letterboxed top-left). Score + bbox-distance heads over strides 8/16/32
  (2 anchors); `distance2bbox` decode, NMS-filtered, mapped back to source pixels.
- **AuraFace** (embedding, ArcFace ResNet100): input `[1,3,112,112]` f32,
  `(px-127.5)/127.5` RGB CHW, output `[1,512]`, L2-normalized here.

### Obtaining models

The service builds and starts with **no models present** (capabilities just stay
disabled). To enable them, either mount a `/models` volume or bake models in.
`fetch-models.sh` downloads the search, OCR and face models by default (~800 MB):

```bash
PHOTON_ML_MODELS_DIR=./models ./fetch-models.sh
docker compose run --rm photon-ml fetch-models.sh        # or into the compose volume
```

See the comments in `fetch-models.sh` for sources (onnx-community's export of
Google's SigLIP 2 for search; ocrs-models for OCR; the fal.ai AuraFace pack for
faces). Override
`FACE_DET_URL` / `FACE_REC_URL` to use a different (licensed) face pack.

## Build & run

```bash
cargo build --release          # bundles ONNX Runtime (needs network at build)
PHOTON_ML_MODELS_DIR=./models ./target/release/photon-ml
```

With Docker (also wired into the root `docker-compose.yml` as service `photon-ml`):

```bash
docker build -t photon-ml .
docker run -p 8000:8000 -v "$PWD/models:/models" photon-ml
```

> Note: `cargo build` / `docker build` need network access for `ort` to download
> the ONNX Runtime binaries. The downloaded runtime is bundled into the binary,
> so the runtime container itself needs no `libonnxruntime`.

Smoke test:

```bash
curl localhost:8000/health
curl -X POST localhost:8000/embed/text -H 'content-type: application/json' \
     -d '{"text":"voiture jaune"}'
curl -X POST localhost:8000/embed/image \
     -H 'content-type: application/octet-stream' --data-binary @photo.jpg
curl -X POST localhost:8000/ocr \
     -H 'content-type: application/octet-stream' --data-binary @photo.jpg
curl -X POST localhost:8000/faces \
     -H 'content-type: application/octet-stream' --data-binary @photo.jpg
```

To enable the feature in the server, set `PHOTON_ML_URL=http://photon-ml:8000`
(compose does this for you).
