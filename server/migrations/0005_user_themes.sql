-- THEME chosen by each account, shared by the web UI and the mobile app.
-- `chosen_at` is when the person picked it on their device (Unix milliseconds):
-- a choice made offline can arrive late, and the most recent one wins.
CREATE TABLE IF NOT EXISTS user_themes (
    user_id   TEXT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    theme     TEXT NOT NULL,
    chosen_at BIGINT NOT NULL
);
