-- CAST SESSIONS — a TV fetches the images it displays by itself, without the
-- user's session. Each cast mints a random token that unlocks ONLY the photos
-- being cast, for a few hours, and is deleted when casting stops. The user's
-- read access is checked again on every fetch. Kept in Postgres so that any
-- instance behind the load balancer can serve the TV.
CREATE TABLE IF NOT EXISTS cast_sessions (
    token      TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    photo_ids  JSONB NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS cast_sessions_user_idx ON cast_sessions (user_id);
