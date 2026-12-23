-- SigLIP 2 replaces CLIP ViT-B-32 for smart search: 768 dimensions instead of 512.
-- Nothing reads or writes `clip_embedding_vec` yet, so there is no data to convert.
-- The vectors in use (`clip_embedding`, float8[]) take any dimension; the
-- `embed_photos` job recomputes the ones that come from the previous model.
DROP INDEX IF EXISTS photos_clip_embedding_vec_idx;
ALTER TABLE photos DROP COLUMN IF EXISTS clip_embedding_vec;
ALTER TABLE photos ADD COLUMN clip_embedding_vec vector(768);
CREATE INDEX photos_clip_embedding_vec_idx
    ON photos USING ivfflat (clip_embedding_vec vector_cosine_ops)
    WITH (lists = 100);
