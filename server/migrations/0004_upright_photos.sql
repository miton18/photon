-- Whether a photo's dimensions and face boxes describe it as displayed, with its
-- EXIF orientation applied. FALSE for photos imported before orientation was taken
-- into account: the `rebuild_thumbnails` job turns them once.
ALTER TABLE photos ADD COLUMN IF NOT EXISTS upright BOOLEAN NOT NULL DEFAULT FALSE;
