-- PostgreSQL dialect of ../sqlite/020_backchannel_logout.sql
-- (same version, same column/index; TEXT in both dialects).
-- Keep in lockstep with the SQLite file; see src/db.rs.
-- OIDC back-channel logout: remember which Janus central session
-- (the ID token's `sid` claim) each local session was minted
-- under, so a signed logout_token from Janus can delete exactly
-- those local sessions. Nullable: sessions minted before this
-- migration, and ID tokens from a Janus that does not send `sid`
-- yet, simply have no central-session link — a sub-only logout
-- token still reaches them. Sessions remain ephemeral and
-- deliberately uncopied by the backend wizard (src/backend.rs).

ALTER TABLE sessions ADD COLUMN janus_sid TEXT;
CREATE INDEX IF NOT EXISTS idx_sessions_janus_sid ON sessions (janus_sid);
