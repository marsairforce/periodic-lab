-- PostgreSQL dialect of ../sqlite/019_janus_auth.sql (same version,
-- same tables/columns). Difference: BIGINT timestamps (the Any
-- driver decodes i64). Keep in lockstep with the SQLite file;
-- see src/db.rs.
-- Janus indoctrination: local sessions, app-user side table keyed
-- on the Janus subject, OIDC login flows. Same shape as Bandscope
-- migration 013 minus its logbook owner column — Periodic Lab has
-- no per-user data to partition. Tables exist (empty) in
-- standalone mode too, so flipping AUTH_MODE needs no migration.
-- app_users is durable and copies in the backend wizard;
-- sessions/auth_flows are ephemeral and deliberately do not.

CREATE TABLE IF NOT EXISTS app_users (
    sub TEXT PRIMARY KEY,
    username TEXT NOT NULL DEFAULT '',
    display_name TEXT NOT NULL DEFAULT '',
    picture TEXT,
    colour TEXT NOT NULL DEFAULT '#58a6ff',
    roles_json TEXT NOT NULL DEFAULT '[]',
    first_seen_at BIGINT NOT NULL,
    last_login_at BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    sub TEXT NOT NULL REFERENCES app_users(sub) ON DELETE CASCADE,
    csrf_hash TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL,
    last_seen_at BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_sub ON sessions (sub);

CREATE TABLE IF NOT EXISTS auth_flows (
    state_hash TEXT PRIMARY KEY,
    nonce TEXT NOT NULL,
    code_verifier TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL
);
