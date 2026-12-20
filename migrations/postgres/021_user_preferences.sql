-- PostgreSQL dialect of ../sqlite/021_user_preferences.sql
-- (same version, same table/columns; TEXT in both dialects).
-- Keep in lockstep with the SQLite file; see src/db.rs.
-- Per-user preferences (fleet theme harmonization, 2026-12-20):
-- the first per-user row in Periodic Lab. Keyed on the Janus
-- subject like app_users, but deliberately no FK to it: a
-- preference must survive even if the app_users snapshot row is
-- ever pruned, and the subject is the identity either way.
-- theme is the user's dark/light choice, stored server-side so
-- it follows them across devices; standalone mode never writes
-- here (the browser's localStorage is the store there — see
-- PUT /api/me/theme in src/auth.rs). Durable: copies in the
-- backend wizard (src/backend.rs), after app_users.

CREATE TABLE IF NOT EXISTS user_preferences (
    user_sub TEXT PRIMARY KEY,
    theme TEXT NOT NULL CHECK (theme IN ('dark', 'light'))
);
