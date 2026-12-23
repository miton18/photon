#!/usr/bin/env sh
# Fetch the ONNX/rten model files Photon ML needs into PHOTON_ML_MODELS_DIR.
#
# This is OPTIONAL: models can also be mounted via a volume (see docker-compose).
# The service runs without any models present — each missing model just disables
# its capability (/health reports which are loaded) and that endpoint returns 503.
#
# Capabilities + expected default file names (override via env, see README):
#   SEARCH : siglip2_image.onnx     (SigLIP 2 image encoder, 256x256, 768-d)
#            siglip2_text.onnx      (SigLIP 2 text encoder, multilingual, 768-d)
#            siglip2_tokenizer.json (its tokenizer)
#   OCR    : text-detection.onnx    (ocrs detection model)
#            text-recognition.onnx  (ocrs recognition model)
#   FACES  : scrfd.onnx             (AuraFace SCRFD detector, 640x640)
#            auraface.onnx          (AuraFace/ArcFace embedder, 112x112, 512-d)
#
# Where they come from (each URL can be overridden, see below):
#   - SEARCH: Google's SigLIP 2 base (Apache-2.0), ONNX export published by
#       onnx-community. The 4-bit files (~530 MB in all, instead of 1.5 GB) rank
#       photos as well as the full-precision ones; the 8-bit files do not.
#   - OCR (ocrs): the official robertknight/ocrs-models files.
#   - FACES: the AuraFace pack (fal.ai, Apache-2.0, commercial-OK) — SCRFD
#       detector + ArcFace ResNet100 512-d embedder, fetched BY DEFAULT
#       (detector -> scrfd.onnx, embedder -> auraface.onnx). Override
#       FACE_DET_URL / FACE_REC_URL for a different pack.
#
# Usage:  PHOTON_ML_MODELS_DIR=/models ./fetch-models.sh
set -eu

DIR="${PHOTON_ML_MODELS_DIR:-/models}"
mkdir -p "$DIR"

dl() {
  url="$1"; out="$2"
  if [ -f "$DIR/$out" ]; then
    echo "exists: $out"
    return 0
  fi
  echo "fetching: $out"
  # Download aside, then rename: an interrupted download must not look complete.
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$DIR/$out.part"
  else
    wget -qO "$DIR/$out.part" "$url"
  fi
  mv "$DIR/$out.part" "$DIR/$out"
}

OCR_DET_URL="${OCR_DET_URL:-https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx}"
OCR_REC_URL="${OCR_REC_URL:-https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx}"

# FACE models — the full AuraFace pack (fal.ai, Apache-2.0, commercial-OK):
# SCRFD detector + ArcFace ResNet100 512-d embedder, both ONNX on Hugging Face.
FACE_DET_URL="${FACE_DET_URL:-https://huggingface.co/fal/AuraFace-v1/resolve/main/scrfd_10g_bnkps.onnx}"
FACE_REC_URL="${FACE_REC_URL:-https://huggingface.co/fal/AuraFace-v1/resolve/main/glintr100.onnx}"

SIGLIP2_REPO="https://huggingface.co/onnx-community/siglip2-base-patch16-256-ONNX/resolve/main"
CLIP_IMAGE_URL="${CLIP_IMAGE_URL:-$SIGLIP2_REPO/onnx/vision_model_q4f16.onnx}"
CLIP_TEXT_URL="${CLIP_TEXT_URL:-$SIGLIP2_REPO/onnx/text_model_q4f16.onnx}"
CLIP_TOKENIZER_URL="${CLIP_TOKENIZER_URL:-$SIGLIP2_REPO/tokenizer.json}"

# These models have stable public mirrors — fetch them by default.
dl "$OCR_DET_URL" "${PHOTON_OCR_DETECTION_MODEL:-text-detection.onnx}"
dl "$OCR_REC_URL" "${PHOTON_OCR_RECOGNITION_MODEL:-text-recognition.onnx}"
dl "$FACE_DET_URL" "${PHOTON_FACE_DETECTION_MODEL:-scrfd.onnx}"
dl "$FACE_REC_URL" "${PHOTON_FACE_RECOGNITION_MODEL:-auraface.onnx}"

dl "$CLIP_IMAGE_URL" "${PHOTON_CLIP_IMAGE_MODEL:-siglip2_image.onnx}"
dl "$CLIP_TEXT_URL" "${PHOTON_CLIP_TEXT_MODEL:-siglip2_text.onnx}"
dl "$CLIP_TOKENIZER_URL" "${PHOTON_CLIP_TOKENIZER:-siglip2_tokenizer.json}"

# INPAINT (magic eraser) — a LaMa-style ONNX model. Inputs (in order): image
# [1,3,H,W] in [0,1] + mask [1,1,H,W] in {0,1}; output [1,3,H,W]; H/W multiple of 8.
# Licensing varies (e.g. LaMa weights are Places2-trained), so NO default URL is
# shipped — set INPAINT_MODEL_URL to a model you are licensed to use.
[ -n "${INPAINT_MODEL_URL:-}" ] && dl "$INPAINT_MODEL_URL" "${PHOTON_INPAINT_MODEL:-inpaint.onnx}" || true

# SEGMENT (tap-to-select) — a SAM-family two-graph ONNX export (encoder + decoder),
# e.g. MobileSAM/EfficientSAM (Apache-2.0). No default URL is shipped; set
# SEGMENT_ENCODER_URL / SEGMENT_DECODER_URL to enable.
[ -n "${SEGMENT_ENCODER_URL:-}" ] && dl "$SEGMENT_ENCODER_URL" "${PHOTON_SEGMENT_ENCODER:-sam_encoder.onnx}" || true
[ -n "${SEGMENT_DECODER_URL:-}" ] && dl "$SEGMENT_DECODER_URL" "${PHOTON_SEGMENT_DECODER:-sam_decoder.onnx}" || true

echo "done. models in $DIR:"
ls -la "$DIR"
