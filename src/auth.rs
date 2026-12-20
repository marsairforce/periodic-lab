//! Janus indoctrination: AUTH_MODE=standalone|janus.
//!
//! Standalone is a feature, not a dev escape hatch: a fresh clone is
//! a working single-user app with an implicit local admin and no
//! identity server required — exactly today's behaviour. Janus mode
//! makes the whole reference public-read (elements, molecules,
//! materials, glossary, calculator) and gates Settings — reload,
//! reset, export, glossary CRUD, and the backend wizard, all under
//! `/api/settings/` — behind the `admin` role. That prefix is
//! nearly the entire authorization policy (Travis, 2026-12-19:
//! admin-only Settings, glossary included; the boilerplate `edit`
//! role grants nothing here, and there is no personal layer, so no
//! Personal/Editor tiers, clubs, or notifications — the deliberate
//! divergence from Bandscope, see PATTERNS.md). The one exception
//! is the per-user theme preference (`PUT /api/me/theme`,
//! migration 021): any authenticated Janus user may store their
//! own dark/light choice so it follows them across devices —
//! classified `Authenticated`, deliberately not admin/Settings.
//! Standalone keeps the theme in the browser's localStorage and
//! the endpoint does not exist there. A signed-in Janus
//! user without the `login` grant is authenticated but not granted
//! Periodic Lab: `/api/me` reports `has_access: false` and the UI
//! shows the dedicated no-access state while public read keeps
//! working (see `CurrentUser::has_access`).
//!
//! Central logout propagates back here: the ID token's `sid`
//! claim is stored on the local session row (`sessions.janus_sid`,
//! migration 020), and Janus POSTs a signed logout token to
//! `/auth/backchannel-logout` when its central session ends. That
//! endpoint is authenticated by the token's signature, not by a
//! cookie, so it is CSRF-exempt by construction (see the CSRF
//! rule in `auth_middleware`); the frontend re-checks `/api/me`
//! when a tab regains focus so a tab left open across a central
//! logout drops its signed-in UI instead of looking logged in.
//!
//! Third copy of the fleet auth pattern (Janus itself, Bandscope,
//! now Periodic Lab): OIDC authorization-code + PKCE, Ed25519
//! ID-token verification against Janus JWKS, local hashed sessions,
//! double-submit CSRF. Copied from Bandscope's `src/auth.rs` shape
//! and trimmed to Public/Admin; PATTERNS.md records what is
//! identical and what diverged, as the spec for any future shared
//! crate (not yet — extraction waits for ~8 apps).
//!
//! Rust note for Travis: authorization lives in ONE middleware that
//! classifies (method, path) -> Requirement and inserts a
//! `CurrentUser` extension. Handlers keep taking `State<AnyPool>`
//! as before; none of them need the extension today.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Query, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post, put},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use crate::db::Pool;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

pub const SESSION_COOKIE: &str = "periodic_lab_session";
pub const CSRF_COOKIE: &str = "periodic_lab_csrf";
const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
const FLOW_TTL_SECS: i64 = 600;
/// Server-to-server Janus calls (discovery, JWKS, token exchange)
/// must fail, not hang, when the internal URL blackholes.
const JANUS_HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

fn janus_http_client(timeout: std::time::Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .expect("build Janus HTTP client")
}

#[derive(Debug, Clone, PartialEq)]
pub enum AuthMode {
    Standalone,
    Janus,
}

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub mode: AuthMode,
    /// Public issuer: what browsers see, what `iss` must equal, and
    /// where chip deep-links point. Must match Janus `ISSUER_URL`.
    pub issuer_url: String,
    /// Server-to-server base for discovery/token/JWKS. Defaults to
    /// the issuer; set `JANUS_INTERNAL_URL` when the public issuer
    /// is not reachable from inside this container (the classic
    /// case: issuer `http://localhost:8085` is the browser's host,
    /// but `localhost` inside the api container is itself — use
    /// `http://host.docker.internal:8085` there instead).
    pub internal_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub public_url: String,
    pub cookie_secure: bool,
}

impl AuthConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let mode = match std::env::var("AUTH_MODE")
            .unwrap_or_else(|_| "standalone".into())
            .to_ascii_lowercase()
            .as_str()
        {
            "standalone" => AuthMode::Standalone,
            "janus" => AuthMode::Janus,
            other => anyhow::bail!("AUTH_MODE must be standalone or janus, got '{other}'"),
        };
        let issuer_url = env_trim("JANUS_ISSUER_URL");
        let internal_url = {
            let v = env_trim("JANUS_INTERNAL_URL");
            if v.is_empty() { issuer_url.clone() } else { v }
        };
        let cfg = Self {
            mode,
            issuer_url,
            internal_url,
            client_id: std::env::var("JANUS_CLIENT_ID")
                .unwrap_or_else(|_| "periodic-lab".into()),
            client_secret: std::env::var("JANUS_CLIENT_SECRET").unwrap_or_default(),
            public_url: env_trim("PUBLIC_URL"),
            cookie_secure: std::env::var("COOKIE_SECURE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
        };
        if cfg.mode == AuthMode::Janus {
            anyhow::ensure!(!cfg.issuer_url.is_empty(), "AUTH_MODE=janus needs JANUS_ISSUER_URL");
            anyhow::ensure!(!cfg.client_secret.is_empty(), "AUTH_MODE=janus needs JANUS_CLIENT_SECRET");
            anyhow::ensure!(!cfg.public_url.is_empty(), "AUTH_MODE=janus needs PUBLIC_URL");
        }
        Ok(cfg)
    }
    fn redirect_uri(&self) -> String {
        format!("{}/auth/callback", self.public_url)
    }
}

fn env_trim(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_default()
        .trim()
        .trim_end_matches('/')
        .to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct CurrentUser {
    pub sub: String,
    pub username: String,
    pub display_name: String,
    pub picture: Option<String>,
    pub colour: String,
    pub roles: Vec<String>,
}

impl CurrentUser {
    pub fn local() -> Self {
        Self {
            sub: "local".into(),
            username: "local".into(),
            display_name: "Local user".into(),
            picture: None,
            colour: "#58a6ff".into(),
            roles: vec!["admin".into(), "edit".into(), "read".into(), "login".into()],
        }
    }
    pub fn is_admin(&self) -> bool {
        self.roles.iter().any(|r| r == "admin")
    }
    /// "Has access to this application" for /api/me: the Janus
    /// `login` role is the grant ("May log in to this
    /// application"). `admin` also counts — never tell someone
    /// who can open Settings they have no access — but
    /// `read`/`edit`/`api` alone do not: they grant nothing in
    /// Periodic Lab (Travis, 2026-12-19), so a signed-in user
    /// holding only those (or no roles at all) has authenticated
    /// but not been granted Periodic Lab yet, and the UI shows
    /// the dedicated no-access state instead of a bare 403.
    /// Public read is unaffected either way.
    pub fn has_access(&self) -> bool {
        self.roles.iter().any(|r| r == "login") || self.is_admin()
    }
}

#[derive(Clone)]
pub struct AuthState {
    pub pool: Pool,
    pub config: Arc<AuthConfig>,
    discovery: Arc<RwLock<Option<Discovery>>>,
    /// Shared Janus HTTP client (connection reuse + timeout above);
    /// reqwest::Client is an Arc inside, so cloning state is cheap.
    http: reqwest::Client,
}

impl AuthState {
    pub fn new(pool: Pool, config: AuthConfig) -> Self {
        Self {
            pool,
            config: Arc::new(config),
            discovery: Arc::new(RwLock::new(None)),
            http: janus_http_client(JANUS_HTTP_TIMEOUT),
        }
    }

    pub fn is_janus(&self) -> bool {
        self.config.mode == AuthMode::Janus
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    #[serde(default)]
    end_session_endpoint: Option<String>,
    #[serde(skip)]
    jwks: serde_json::Value,
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn random_token() -> String {
    let mut buf = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub(crate) fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

fn set_cookie(name: &str, value: &str, http_only: bool, secure: bool, max_age: i64) -> String {
    let mut c = format!("{name}={value}; Path=/; SameSite=Lax; Max-Age={max_age}");
    if http_only {
        c.push_str("; HttpOnly");
    }
    if secure {
        c.push_str("; Secure");
    }
    c
}

// ---------- route classification ----------

/// Three tiers. Bandscope needs Public / Personal / Editor /
/// Admin; Periodic Lab has no reference-data editor role and
/// (theme preference aside) no personal data, so everything is
/// public read, Settings, or the one authenticated preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    Public,
    /// `PUT /api/me/theme` only: any authenticated Janus user
    /// storing their own theme preference. Not admin, not
    /// Settings — a reader (or even a signed-in user without the
    /// `login` grant yet) may still pick dark or light.
    Authenticated,
    /// Everything under `/api/settings/`: collections, reload,
    /// reset, export, glossary CRUD, backend wizard.
    Admin,
}

pub fn classify(method: &Method, path: &str) -> Requirement {
    // The whole policy. Note `/api/settings` without the trailing
    // slash is not a route; if one ever appears it must be added
    // here deliberately, not inherit admin by accident of prefix.
    // The theme preference is method+path exact: it is the only
    // write outside Settings, and only for a signed-in user.
    if *method == Method::PUT && path == "/api/me/theme" {
        Requirement::Authenticated
    } else if path.starts_with("/api/settings/") {
        Requirement::Admin
    } else {
        Requirement::Public
    }
}

pub fn authorize(req: Requirement, user: Option<&CurrentUser>) -> Result<(), StatusCode> {
    match req {
        Requirement::Public => Ok(()),
        Requirement::Authenticated => match user {
            None => Err(StatusCode::UNAUTHORIZED),
            Some(_) => Ok(()),
        },
        Requirement::Admin => match user {
            None => Err(StatusCode::UNAUTHORIZED),
            Some(u) if u.is_admin() => Ok(()),
            Some(_) => Err(StatusCode::FORBIDDEN),
        },
    }
}

// ---------- sessions ----------

async fn resolve_session(state: &AuthState, headers: &HeaderMap) -> Option<(CurrentUser, String)> {
    let token = cookie_value(headers, SESSION_COOKIE)?;
    let row: Option<(String, String, String, Option<String>, String, String, String, i64)> =
        sqlx::query_as(
            "SELECT s.sub, u.username, u.display_name, u.picture, u.colour, u.roles_json, \
             s.csrf_hash, s.expires_at FROM sessions s JOIN app_users u ON u.sub = s.sub \
             WHERE s.token_hash = $1",
        )
        .bind(hash_token(&token))
        .fetch_optional(&state.pool)
        .await
        .ok()?;
    let (sub, username, display_name, picture, colour, roles_json, csrf_hash, expires_at) = row?;
    if expires_at <= now() {
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(hash_token(&token))
            .execute(&state.pool)
            .await;
        return None;
    }
    let _ = sqlx::query("UPDATE sessions SET last_seen_at = $1 WHERE token_hash = $2")
        .bind(now())
        .bind(hash_token(&token))
        .execute(&state.pool)
        .await;
    Some((
        CurrentUser {
            sub,
            username,
            display_name,
            picture,
            colour,
            roles: serde_json::from_str(&roles_json).unwrap_or_default(),
        },
        csrf_hash,
    ))
}

pub async fn auth_middleware(
    State(state): State<AuthState>,
    mut req: Request,
    next: Next,
) -> Response {
    if state.config.mode == AuthMode::Standalone {
        req.extensions_mut().insert(CurrentUser::local());
        return next.run(req).await;
    }
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let resolved = resolve_session(&state, req.headers()).await;
    let user = resolved.as_ref().map(|(u, _)| u.clone());

    let requirement = classify(&method, &path);
    if let Err(status) = authorize(requirement, user.as_ref()) {
        let msg = if status == StatusCode::UNAUTHORIZED {
            "login required"
        } else if user.as_ref().is_some_and(|u| !u.has_access()) {
            // Signed in, but no Periodic Lab grant yet: say so
            // plainly instead of a bare "insufficient role".
            "You have not been granted access to this application yet"
        } else {
            "insufficient role"
        };
        return (status, Json(serde_json::json!({ "error": msg }))).into_response();
    }
    // CSRF: cookie sessions are ambient authority, so mutating API
    // calls must echo the csrf cookie in a header (double-submit),
    // bound to the session row's hash. Periodic Lab has no
    // bearer-key API surface (Bandscope's /api/v1/ rule).
    // /auth/logout is in scope too — it deletes the session row,
    // and the frontend already sends the header; SameSite=Lax is
    // the second wall, not the only one. The one deliberate
    // exemption is POST /auth/backchannel-logout: Janus calls it
    // server-to-server with no cookie, and the signed logout
    // token is the credential — there is no ambient authority
    // for a cross-site form to ride, and requiring a CSRF header
    // would make central logout impossible. It is simply absent
    // from the path list below; do not "fix" that.
    let write = !matches!(method, Method::GET | Method::HEAD);
    if write && (path.starts_with("/api/") || path == "/auth/logout") {
        if let Some((_, csrf_hash)) = &resolved {
            let header_token = req
                .headers()
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let cookie_token = cookie_value(req.headers(), CSRF_COOKIE).unwrap_or_default();
            if header_token.is_empty()
                || header_token != cookie_token
                || hash_token(header_token) != *csrf_hash
            {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "error": "csrf check failed" })),
                )
                    .into_response();
            }
        }
    }
    if let Some(u) = user {
        req.extensions_mut().insert(u);
    }
    next.run(req).await
}

// ---------- OIDC ----------

/// Rewrite a discovery endpoint from the public issuer origin to
/// the internal base, for endpoints this server calls itself
/// (token, JWKS). Browser-facing endpoints (authorize, end-session)
/// keep the public origin. Endpoints not under the issuer are left
/// untouched.
fn rewrite_to_internal(endpoint: &str, issuer: &str, internal: &str) -> String {
    if internal == issuer {
        return endpoint.to_string();
    }
    match endpoint.strip_prefix(issuer) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            format!("{internal}{rest}")
        }
        _ => endpoint.to_string(),
    }
}

async fn discovery(state: &AuthState, force: bool) -> anyhow::Result<Discovery> {
    if !force {
        if let Some(d) = state.discovery.read().await.clone() {
            return Ok(d);
        }
    }
    // Fetch via the internal base (reachable from this container),
    // but the document must still name the public issuer — that is
    // the identity tokens are checked against.
    let url = format!(
        "{}/.well-known/openid-configuration",
        state.config.internal_url
    );
    let text = state
        .http
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let mut disc: Discovery = serde_json::from_str(&text)?;
    anyhow::ensure!(
        disc.issuer.trim_end_matches('/') == state.config.issuer_url,
        "discovery issuer mismatch: Janus says '{}', JANUS_ISSUER_URL is '{}'",
        disc.issuer,
        state.config.issuer_url
    );
    disc.token_endpoint = rewrite_to_internal(
        &disc.token_endpoint,
        &state.config.issuer_url,
        &state.config.internal_url,
    );
    disc.jwks_uri = rewrite_to_internal(
        &disc.jwks_uri,
        &state.config.issuer_url,
        &state.config.internal_url,
    );
    let jwks_text = state
        .http
        .get(&disc.jwks_uri)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    disc.jwks = serde_json::from_str(&jwks_text)?;
    *state.discovery.write().await = Some(disc.clone());
    Ok(disc)
}

// iss/aud/exp/nonce already verified in verify_id_token; kept in
// the struct so the claim shape is documented in one place.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Claims {
    iss: String,
    sub: String,
    aud: String,
    exp: i64,
    #[serde(default)]
    nonce: Option<String>,
    /// Janus central-session id. Stored on the local session row
    /// so back-channel logout can find it; absent from older
    /// Janus versions, hence optional and tolerated.
    #[serde(default)]
    sid: Option<String>,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    colour: Option<String>,
    #[serde(default)]
    roles: Vec<String>,
}

/// Verify an EdDSA JWT's signature against a JWKS document and
/// return its claims. Shared by ID tokens and back-channel
/// logout tokens — same Janus signing key, same alg/kid/key-type
/// pinning; the claim rules on top differ and live in the two
/// callers below.
fn verify_signed_jwt(token: &str, jwks: &serde_json::Value) -> anyhow::Result<serde_json::Value> {
    let parts: Vec<&str> = token.split('.').collect();
    anyhow::ensure!(parts.len() == 3, "malformed JWT");
    let header: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0])?)?;
    anyhow::ensure!(header["alg"] == "EdDSA", "unexpected alg");
    let kid = header["kid"].as_str().unwrap_or("");
    let key = jwks["keys"]
        .as_array()
        .and_then(|keys| keys.iter().find(|k| k["kid"].as_str() == Some(kid)))
        .ok_or_else(|| anyhow::anyhow!("unknown kid"))?;
    anyhow::ensure!(key["kty"] == "OKP" && key["crv"] == "Ed25519", "unexpected key type");
    let x = key["x"].as_str().ok_or_else(|| anyhow::anyhow!("key has no x"))?;
    let key_bytes: [u8; 32] = URL_SAFE_NO_PAD
        .decode(x)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("bad key length"))?;
    let verifying = VerifyingKey::from_bytes(&key_bytes)?;
    let sig_bytes: [u8; 64] = URL_SAFE_NO_PAD
        .decode(parts[2])?
        .try_into()
        .map_err(|_| anyhow::anyhow!("bad signature length"))?;
    verifying.verify_strict(
        format!("{}.{}", parts[0], parts[1]).as_bytes(),
        &Signature::from_bytes(&sig_bytes),
    )?;
    let claims: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1])?)?;
    anyhow::ensure!(claims.is_object(), "claims are not an object");
    Ok(claims)
}

fn check_iss_aud_exp(
    claims: &serde_json::Value,
    issuer: &str,
    audience: &str,
    at: i64,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        claims["iss"].as_str().map(|s| s.trim_end_matches('/')) == Some(issuer),
        "issuer mismatch"
    );
    // `aud` is a string in Janus tokens; the array form is legal
    // JWT too, so accept either as long as this client is named.
    let aud_ok = match &claims["aud"] {
        serde_json::Value::String(a) => a == audience,
        serde_json::Value::Array(list) => list.iter().any(|a| a.as_str() == Some(audience)),
        _ => false,
    };
    anyhow::ensure!(aud_ok, "audience mismatch");
    anyhow::ensure!(claims["exp"].as_i64().unwrap_or(0) > at, "token expired");
    Ok(())
}

/// Verify an EdDSA ID token against a JWKS document. Pure function:
/// the test suite signs with a throwaway keypair and checks every
/// rejection path (bad signature, aud, exp, nonce, alg confusion).
pub fn verify_id_token(
    token: &str,
    jwks: &serde_json::Value,
    issuer: &str,
    audience: &str,
    nonce: &str,
    at: i64,
) -> anyhow::Result<serde_json::Value> {
    let claims = verify_signed_jwt(token, jwks)?;
    check_iss_aud_exp(&claims, issuer, audience, at)?;
    anyhow::ensure!(claims["nonce"].as_str() == Some(nonce), "nonce mismatch");
    anyhow::ensure!(claims["sub"].as_str().is_some_and(|s| !s.is_empty()), "no subject");
    Ok(claims)
}

/// The one event a back-channel logout token must carry
/// (OpenID Connect Back-Channel Logout 1.0).
pub const BACKCHANNEL_LOGOUT_EVENT: &str =
    "http://schemas.openid.net/event/backchannel-logout";

/// Who a verified logout token says to log out: a central
/// session (`sid`), a subject (`sub`), or both. At least one is
/// always present — `verify_logout_token` rejects neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoutClaims {
    pub sub: Option<String>,
    pub sid: Option<String>,
}

/// An optional string claim: absent/null is fine, but a present
/// value must be a non-empty string — a numeric or empty `sid`
/// must not silently degrade into "no sid" and widen the delete
/// to every session the subject has.
fn optional_string_claim(
    claims: &serde_json::Value,
    name: &str,
) -> anyhow::Result<Option<String>> {
    match claims.get(name) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(v)) if !v.is_empty() => Ok(Some(v.clone())),
        Some(_) => anyhow::bail!("{name} claim is not a non-empty string"),
    }
}

/// Verify a back-channel logout token against a JWKS document.
/// Pure function, throwaway-key tested like `verify_id_token`.
/// Rules (Back-Channel Logout 1.0 §2.4, as Janus issues them):
/// EdDSA signature, `iss`/`aud`/`exp` as for ID tokens, `iat`
/// and `jti` present, `events` carrying the back-channel-logout
/// event, `sid` and/or `sub` present — and NO `nonce`: a nonce
/// would mean this is an ID token being replayed at the logout
/// endpoint, which is exactly the confusion the rule exists to
/// stop.
pub fn verify_logout_token(
    token: &str,
    jwks: &serde_json::Value,
    issuer: &str,
    audience: &str,
    at: i64,
) -> anyhow::Result<LogoutClaims> {
    let claims = verify_signed_jwt(token, jwks)?;
    check_iss_aud_exp(&claims, issuer, audience, at)?;
    anyhow::ensure!(claims["iat"].as_i64().is_some(), "no iat");
    anyhow::ensure!(
        claims["jti"].as_str().is_some_and(|s| !s.is_empty()),
        "no jti"
    );
    anyhow::ensure!(
        !claims.as_object().is_some_and(|o| o.contains_key("nonce")),
        "logout token must not contain a nonce"
    );
    let event_ok = claims["events"]
        .as_object()
        .and_then(|events| events.get(BACKCHANNEL_LOGOUT_EVENT))
        .is_some_and(|v| v.is_object());
    anyhow::ensure!(event_ok, "missing backchannel-logout event");
    let sub = optional_string_claim(&claims, "sub")?;
    let sid = optional_string_claim(&claims, "sid")?;
    anyhow::ensure!(sub.is_some() || sid.is_some(), "logout token has neither sid nor sub");
    Ok(LogoutClaims { sub, sid })
}

fn html_error(message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        axum::response::Html(format!(
            "<!doctype html><html><head><meta charset=utf-8><title>Login failed</title></head>\
             <body style=\"font-family:system-ui;background:#0b0f16;color:#e2e8f0;padding:3rem\">\
             <h1>Login failed</h1><p>{message}</p><p><a href=\"/\" style=\"color:#58a6ff\">Back to Periodic Lab</a></p></body></html>"
        )),
    )
        .into_response()
}

async fn login(State(state): State<AuthState>) -> Response {
    if state.config.mode == AuthMode::Standalone {
        return Redirect::to("/").into_response();
    }
    let disc = match discovery(&state, false).await {
        Ok(d) => d,
        Err(e) => return html_error(&format!("Cannot reach Janus: {e}")),
    };
    let flow_state = random_token();
    let nonce = random_token();
    let verifier = random_token();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let t = now();
    let _ = sqlx::query("DELETE FROM auth_flows WHERE expires_at <= $1")
        .bind(t)
        .execute(&state.pool)
        .await;
    if let Err(e) = sqlx::query(
        "INSERT INTO auth_flows (state_hash, nonce, code_verifier, created_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(hash_token(&flow_state))
    .bind(&nonce)
    .bind(&verifier)
    .bind(t)
    .bind(t + FLOW_TTL_SECS)
    .execute(&state.pool)
    .await
    {
        return html_error(&format!("Could not start login: {e}"));
    }
    let url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}\
         &code_challenge={}&code_challenge_method=S256",
        disc.authorization_endpoint,
        pct(&state.config.client_id),
        pct(&state.config.redirect_uri()),
        pct("openid profile email"),
        pct(&flow_state),
        pct(&nonce),
        pct(&challenge),
    );
    Redirect::to(&url).into_response()
}

async fn callback(
    State(state): State<AuthState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if state.config.mode == AuthMode::Standalone {
        return Redirect::to("/").into_response();
    }
    if let Some(err) = params.get("error") {
        return html_error(&format!("Janus refused the login ({err})."));
    }
    let (Some(code), Some(flow_state)) = (params.get("code"), params.get("state")) else {
        return html_error("Missing code or state.");
    };
    // Single-use flow row: delete as we read it.
    let flow: Option<(String, String, i64)> = sqlx::query_as(
        "DELETE FROM auth_flows WHERE state_hash = $1 RETURNING nonce, code_verifier, expires_at",
    )
    .bind(hash_token(flow_state))
    .fetch_optional(&state.pool)
    .await
    .ok()
    .flatten();
    let Some((nonce, verifier, expires_at)) = flow else {
        return html_error("Login session expired or already used. Try again.");
    };
    if expires_at <= now() {
        return html_error("Login session expired. Try again.");
    }
    let disc = match discovery(&state, false).await {
        Ok(d) => d,
        Err(e) => return html_error(&format!("Cannot reach Janus: {e}")),
    };
    // Code exchange, server to server, client secret as Basic auth —
    // the pre-shared app key proving this really is Periodic Lab.
    let body = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&code_verifier={}",
        pct(code),
        pct(&state.config.redirect_uri()),
        pct(&verifier),
    );
    let basic = base64::engine::general_purpose::STANDARD.encode(format!(
        "{}:{}",
        state.config.client_id, state.config.client_secret
    ));
    let token_resp = state
        .http
        .post(&disc.token_endpoint)
        .header(header::AUTHORIZATION, format!("Basic {basic}"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await;
    let token_json: serde_json::Value = match token_resp {
        Ok(r) if r.status().is_success() => match r.text().await {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => return html_error(&format!("Bad token response: {e}")),
            },
            Err(e) => return html_error(&format!("Bad token response: {e}")),
        },
        Ok(r) => {
            let status = r.status();
            let text = r.text().await.unwrap_or_default();
            return html_error(&format!("Token exchange failed ({status}): {text}"));
        }
        Err(e) => return html_error(&format!("Cannot reach Janus token endpoint: {e}")),
    };
    let Some(id_token) = token_json["id_token"].as_str() else {
        return html_error("Token response had no id_token.");
    };
    // Verify; on unknown kid refetch JWKS once (key rotation).
    let claims = match verify_id_token(
        id_token,
        &disc.jwks,
        &state.config.issuer_url,
        &state.config.client_id,
        &nonce,
        now(),
    ) {
        Ok(c) => c,
        Err(first) => match discovery(&state, true).await {
            Ok(fresh) => match verify_id_token(
                id_token,
                &fresh.jwks,
                &state.config.issuer_url,
                &state.config.client_id,
                &nonce,
                now(),
            ) {
                Ok(c) => c,
                Err(_) => return html_error(&format!("ID token rejected: {first}")),
            },
            Err(_) => return html_error(&format!("ID token rejected: {first}")),
        },
    };
    let claims: Claims = match serde_json::from_value(claims) {
        Ok(c) => c,
        Err(e) => return html_error(&format!("Unusable claims: {e}")),
    };
    let username = claims.preferred_username.clone().unwrap_or_default();
    let display_name = claims
        .name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| username.clone());
    let colour = claims.colour.clone().unwrap_or_else(|| "#58a6ff".into());
    let t = now();
    // Roles are snapshotted at login (app_users.roles_json): a
    // grant change in Janus takes effect at next login, same as
    // Bandscope. No pre-Janus data to claim — Periodic Lab's data
    // is reference data, not per-user.
    let upsert = sqlx::query(
        "INSERT INTO app_users (sub, username, display_name, picture, colour, roles_json, \
         first_seen_at, last_login_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT(sub) DO UPDATE SET username = excluded.username, \
           display_name = excluded.display_name, picture = excluded.picture, \
           colour = excluded.colour, roles_json = excluded.roles_json, \
           last_login_at = excluded.last_login_at",
    )
    .bind(&claims.sub)
    .bind(&username)
    .bind(&display_name)
    .bind(&claims.picture)
    .bind(&colour)
    .bind(serde_json::json!(claims.roles).to_string())
    .bind(t)
    .bind(t)
    .execute(&state.pool)
    .await;
    if let Err(e) = upsert {
        return html_error(&format!("Could not record user: {e}"));
    }
    let session_token = random_token();
    let csrf_token = random_token();
    // Link this local session to the Janus central session it was
    // minted under, so back-channel logout can delete exactly it.
    // Missing/blank sid (older Janus) is tolerated: the row just
    // has no link, and only a sub-only logout token reaches it.
    let janus_sid = claims
        .sid
        .clone()
        .filter(|sid| !sid.trim().is_empty());
    if let Err(e) = sqlx::query(
        "INSERT INTO sessions (token_hash, sub, csrf_hash, created_at, expires_at, last_seen_at, \
         janus_sid) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(hash_token(&session_token))
    .bind(&claims.sub)
    .bind(hash_token(&csrf_token))
    .bind(t)
    .bind(t + SESSION_TTL_SECS)
    .bind(t)
    .bind(&janus_sid)
    .execute(&state.pool)
    .await
    {
        return html_error(&format!("Could not create session: {e}"));
    }
    let mut resp = Redirect::to("/").into_response();
    let h = resp.headers_mut();
    h.append(
        header::SET_COOKIE,
        set_cookie(SESSION_COOKIE, &session_token, true, state.config.cookie_secure, SESSION_TTL_SECS)
            .parse()
            .unwrap(),
    );
    h.append(
        header::SET_COOKIE,
        set_cookie(CSRF_COOKIE, &csrf_token, false, state.config.cookie_secure, SESSION_TTL_SECS)
            .parse()
            .unwrap(),
    );
    resp
}


/// RP-initiated logout URL: Janus end-session with our home as
/// the post-logout redirect. Janus only honours the redirect if
/// `{PUBLIC_URL}/` is registered verbatim as a post-logout
/// redirect URI on this application (Admin -> Applications);
/// otherwise it lands on the Janus login page. `client_id`
/// names the requesting app per OIDC RP-Initiated Logout.
fn end_session_url(end: &str, config: &AuthConfig) -> String {
    format!(
        "{}?post_logout_redirect_uri={}&client_id={}",
        end,
        pct(&format!("{}/", config.public_url)),
        pct(&config.client_id)
    )
}

async fn logout(State(state): State<AuthState>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(hash_token(&token))
            .execute(&state.pool)
            .await;
    }
    // End the Janus central session too, landing back here via the
    // registered post-logout redirect.
    let target = if state.config.mode == AuthMode::Janus {
        match discovery(&state, false).await {
            Ok(disc) => {
                let end = disc
                    .end_session_endpoint
                    .unwrap_or_else(|| format!("{}/logout", state.config.issuer_url));
                end_session_url(&end, &state.config)
            }
            Err(_) => "/".to_string(),
        }
    } else {
        "/".to_string()
    };
    let mut resp = Json(serde_json::json!({ "ok": true, "redirect": target })).into_response();
    let h = resp.headers_mut();
    h.append(
        header::SET_COOKIE,
        set_cookie(SESSION_COOKIE, "", true, state.config.cookie_secure, 0)
            .parse()
            .unwrap(),
    );
    h.append(
        header::SET_COOKIE,
        set_cookie(CSRF_COOKIE, "", false, state.config.cookie_secure, 0)
            .parse()
            .unwrap(),
    );
    resp
}

// ---------- back-channel logout ----------

fn no_store_json(status: StatusCode, body: serde_json::Value) -> Response {
    let mut resp = (status, Json(body)).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    resp
}

/// Percent-decode one `application/x-www-form-urlencoded` piece
/// (`+` is a space in this encoding, unlike in a URL path).
fn form_decode(s: &str) -> anyhow::Result<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                let hex = s
                    .get(i + 1..i + 3)
                    .ok_or_else(|| anyhow::anyhow!("truncated percent escape"))?;
                out.push(
                    u8::from_str_radix(hex, 16)
                        .map_err(|_| anyhow::anyhow!("bad percent escape"))?,
                );
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    Ok(String::from_utf8(out)?)
}

/// Extract the single `logout_token` field from a form body.
/// Hand-parsed (rather than axum's `Form`) so every malformed
/// shape — missing field, duplicate field, bad escapes — is the
/// same 400 the spec asks for, never an extractor 422.
fn logout_token_from_form(body: &[u8]) -> anyhow::Result<String> {
    let text = std::str::from_utf8(body)?;
    let mut found: Option<String> = None;
    for pair in text.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if form_decode(key)? == "logout_token" {
            anyhow::ensure!(found.is_none(), "duplicate logout_token field");
            found = Some(form_decode(value)?);
        }
    }
    found
        .filter(|t| !t.is_empty())
        .ok_or_else(|| anyhow::anyhow!("missing logout_token field"))
}

/// POST /auth/backchannel-logout — Janus ends its central
/// session and tells every client, server-to-server, with a
/// signed logout token (form field `logout_token`). Registered
/// in Janus as this app's backchannel_logout_uri; see README
/// "Authentication" for the exact URI shape (it must be an
/// address Janus's container can reach, not the browser's
/// localhost). CSRF-exempt: no cookie is involved, the token
/// signature is the credential (see auth_middleware).
///
/// Deletion scope, narrowest first: `sid`+`sub` deletes local
/// sessions minted under that central session *for that
/// subject* (a sid naming someone else's session deletes
/// nothing); `sid` alone deletes that central session's local
/// sessions; `sub` alone — Janus could not name a session —
/// deletes every local session the subject has here. Sessions
/// minted before migration 020 have no `janus_sid`, so only the
/// sub-only form reaches them; they age out within the 7-day
/// session TTL regardless.
async fn backchannel_logout(
    State(state): State<AuthState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if state.config.mode == AuthMode::Standalone {
        // No Janus, no central session, nothing to log out of:
        // the endpoint does not exist in standalone mode.
        return no_store_json(
            StatusCode::NOT_FOUND,
            serde_json::json!({ "error": "not found" }),
        );
    }
    let invalid = |msg: &str| {
        no_store_json(
            StatusCode::BAD_REQUEST,
            serde_json::json!({ "error": msg }),
        )
    };
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !content_type
        .to_ascii_lowercase()
        .starts_with("application/x-www-form-urlencoded")
    {
        return invalid("expected application/x-www-form-urlencoded");
    }
    let token = match logout_token_from_form(&body) {
        Ok(t) => t,
        Err(_) => return invalid("missing or malformed logout_token"),
    };
    // Same discovery/JWKS cache as login, fetched via
    // JANUS_INTERNAL_URL when set. Refetch once on unknown kid
    // (key rotation) — only then, so a flood of forged tokens
    // cannot turn this endpoint into a JWKS-fetch amplifier.
    let disc = match discovery(&state, false).await {
        Ok(d) => d,
        Err(e) => {
            eprintln!("backchannel logout: cannot reach Janus discovery: {e}");
            return no_store_json(
                StatusCode::SERVICE_UNAVAILABLE,
                serde_json::json!({ "error": "cannot verify logout token right now" }),
            );
        }
    };
    let verified = verify_logout_token(
        &token,
        &disc.jwks,
        &state.config.issuer_url,
        &state.config.client_id,
        now(),
    );
    let claims = match verified {
        Ok(c) => c,
        Err(first) if first.to_string().contains("unknown kid") => {
            match discovery(&state, true).await {
                Ok(fresh) => match verify_logout_token(
                    &token,
                    &fresh.jwks,
                    &state.config.issuer_url,
                    &state.config.client_id,
                    now(),
                ) {
                    Ok(c) => c,
                    Err(_) => return invalid("invalid logout_token"),
                },
                Err(e) => {
                    eprintln!("backchannel logout: JWKS refetch failed: {e}");
                    return no_store_json(
                        StatusCode::SERVICE_UNAVAILABLE,
                        serde_json::json!({ "error": "cannot verify logout token right now" }),
                    );
                }
            }
        }
        Err(_) => return invalid("invalid logout_token"),
    };
    let deleted = match (&claims.sid, &claims.sub) {
        (Some(sid), Some(sub)) => {
            sqlx::query("DELETE FROM sessions WHERE janus_sid = $1 AND sub = $2")
                .bind(sid)
                .bind(sub)
                .execute(&state.pool)
                .await
        }
        (Some(sid), None) => {
            sqlx::query("DELETE FROM sessions WHERE janus_sid = $1")
                .bind(sid)
                .execute(&state.pool)
                .await
        }
        (None, Some(sub)) => {
            sqlx::query("DELETE FROM sessions WHERE sub = $1")
                .bind(sub)
                .execute(&state.pool)
                .await
        }
        // verify_logout_token rejects neither-present.
        (None, None) => return invalid("invalid logout_token"),
    };
    match deleted {
        // 200 even when nothing matched: the central session is
        // gone either way, and "no such local session" is not
        // information Janus needs (or should get) per subject.
        Ok(_) => no_store_json(StatusCode::OK, serde_json::json!({ "ok": true })),
        Err(e) => {
            eprintln!("backchannel logout: session delete failed: {e}");
            no_store_json(
                StatusCode::SERVICE_UNAVAILABLE,
                serde_json::json!({ "error": "could not delete sessions right now" }),
            )
        }
    }
}

async fn me(
    State(state): State<AuthState>,
    req: Request,
) -> Json<serde_json::Value> {
    let user = req.extensions().get::<CurrentUser>().cloned();
    // app_name/has_access/roles are spelled out at the top level
    // so the UI never has to re-derive "signed in but not granted
    // yet" from the role vocabulary: standalone's implicit local
    // user always has access, anonymous Janus visitors never do,
    // and a Janus user needs the `login` grant (see
    // CurrentUser::has_access). Roles also stay on `user`.
    let has_access = user.as_ref().is_some_and(|u| u.has_access());
    let roles = user.as_ref().map(|u| u.roles.clone()).unwrap_or_default();
    // The signed-in Janus user's stored theme preference
    // (migration 021), so the frontend can apply it on login and
    // the choice follows them across devices. Null when there is
    // no stored preference, no user, or standalone mode (there
    // localStorage is the store; see put_theme). A lookup failure
    // also reads as null: the theme is cosmetic and must never
    // take /api/me — and with it the whole auth UI — down.
    let theme = match (&user, state.config.mode == AuthMode::Janus) {
        (Some(u), true) => sqlx::query_scalar::<_, String>(
            "SELECT theme FROM user_preferences WHERE user_sub = $1",
        )
        .bind(&u.sub)
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten()
        .filter(|t| t == "dark" || t == "light"),
        _ => None,
    };
    Json(serde_json::json!({
        "app_name": "Periodic Lab",
        "mode": if state.config.mode == AuthMode::Janus { "janus" } else { "standalone" },
        "issuer_url": if state.config.mode == AuthMode::Janus {
            serde_json::Value::String(state.config.issuer_url.clone())
        } else {
            serde_json::Value::Null
        },
        "has_access": has_access,
        "roles": roles,
        "theme": theme,
        "user": user,
    }))
}

/// `PUT /api/me/theme` with `{"theme": "dark"|"light"}`: store
/// the signed-in Janus user's theme preference (migration 021).
/// Classified `Authenticated` — any signed-in user, no admin or
/// `login` grant needed; it is their own preference, not
/// Settings. CSRF applies via the middleware's `/api/` write
/// rule, like every cookie-authenticated mutation. Standalone
/// has no server-side preference (localStorage is the store and
/// the frontend never PUTs there), so the endpoint does not
/// exist in that mode, same shape as back-channel logout.
async fn put_theme(
    State(state): State<AuthState>,
    req: Request,
) -> Response {
    if state.config.mode == AuthMode::Standalone {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "theme preference is stored locally in standalone mode"
            })),
        )
            .into_response();
    }
    // Classify already refused anonymous callers with 401; this
    // is belt-and-braces so the handler can never write a
    // preference for nobody if the classification ever changes.
    let Some(user) = req.extensions().get::<CurrentUser>().cloned() else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "login required" })),
        )
            .into_response();
    };
    let body = match axum::body::to_bytes(req.into_body(), 4096).await {
        Ok(b) => b,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "could not read request body" })),
            )
                .into_response();
        }
    };
    let theme = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["theme"].as_str().map(str::to_string))
        .filter(|t| t == "dark" || t == "light");
    let Some(theme) = theme else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "theme must be \"dark\" or \"light\"" })),
        )
            .into_response();
    };
    // Upsert in the portable subset: ON CONFLICT works in both
    // SQLite (3.24+) and PostgreSQL with the same spelling.
    match sqlx::query(
        "INSERT INTO user_preferences (user_sub, theme) VALUES ($1, $2) \
         ON CONFLICT (user_sub) DO UPDATE SET theme = EXCLUDED.theme",
    )
    .bind(&user.sub)
    .bind(&theme)
    .execute(&state.pool)
    .await
    {
        Ok(_) => Json(serde_json::json!({ "theme": theme })).into_response(),
        Err(e) => {
            eprintln!("put_theme: storing preference failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "could not store theme preference" })),
            )
                .into_response()
        }
    }
}

pub fn auth_routes() -> Router<AuthState> {
    Router::new()
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
        .route("/auth/backchannel-logout", post(backchannel_logout))
        .route("/api/me", get(me))
        .route("/api/me/theme", put(put_theme))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn user(roles: &[&str]) -> CurrentUser {
        CurrentUser {
            sub: "sub-1".into(),
            username: "u".into(),
            display_name: "U".into(),
            picture: None,
            colour: "#fff".into(),
            roles: roles.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn classify_public_admin_split() {
        let g = Method::GET;
        let p = Method::POST;
        // The 12 public read routes (plan, 2026-12-19).
        for path in [
            "/api/health",
            "/api/elements",
            "/api/elements/14",
            "/api/elements/14/crystals",
            "/api/elements/14/spectrum",
            "/api/elements/14/isotopes",
            "/api/glossary",
            "/api/molecules",
            "/api/molecules/facets",
            "/api/molecules/962",
            "/api/materials",
            "/api/materials/facets",
            "/api/materials/mp-149",
            "/api/me",
            "/auth/login",
            "/auth/callback",
            "/auth/backchannel-logout",
        ] {
            assert_eq!(classify(&g, path), Requirement::Public, "GET {path}");
        }
        // Every Settings route is admin, glossary CRUD and the
        // backend wizard included — the prefix is the policy.
        for (method, path) in [
            (Method::GET, "/api/settings/collections"),
            (Method::POST, "/api/settings/reload/preview"),
            (Method::POST, "/api/settings/reload"),
            (Method::POST, "/api/settings/reset"),
            (Method::POST, "/api/settings/export"),
            (Method::POST, "/api/settings/glossary"),
            (Method::PUT, "/api/settings/glossary/band-gap"),
            (Method::DELETE, "/api/settings/glossary/band-gap"),
            (Method::GET, "/api/settings/backend"),
            (Method::POST, "/api/settings/backend/test"),
            (Method::POST, "/api/settings/backend/migrate"),
        ] {
            assert_eq!(classify(&method, path), Requirement::Admin, "{method} {path}");
        }
        // The one write outside Settings: storing your own
        // theme preference needs a signed-in Janus user, nothing
        // more — not admin, not Settings. Method+path exact, so
        // no other verb or sub-path inherits it.
        assert_eq!(
            classify(&Method::PUT, "/api/me/theme"),
            Requirement::Authenticated
        );
        assert_eq!(classify(&g, "/api/me/theme"), Requirement::Public);
        assert_eq!(classify(&p, "/api/me/theme"), Requirement::Public);
        assert_eq!(
            classify(&Method::PUT, "/api/me/theme/extra"),
            Requirement::Public
        );
        // Otherwise method does not matter: a hypothetical write
        // outside Settings is public-classified, so adding one is
        // a deliberate classification change, not an accident.
        assert_eq!(classify(&p, "/api/glossary"), Requirement::Public);
    }

    #[test]
    fn authorize_matrix() {
        let anon: Option<&CurrentUser> = None;
        let read = user(&["login", "read"]);
        let edit = user(&["login", "read", "edit"]);
        let admin = user(&["login", "read", "edit", "admin"]);
        let api_only = user(&["api"]);
        assert!(authorize(Requirement::Public, anon).is_ok());
        assert_eq!(authorize(Requirement::Admin, anon), Err(StatusCode::UNAUTHORIZED));
        // Authenticated (theme preference): anonymous is 401,
        // every signed-in user passes — reader, editor, admin,
        // and even a user with no Periodic Lab grant yet.
        assert_eq!(
            authorize(Requirement::Authenticated, anon),
            Err(StatusCode::UNAUTHORIZED)
        );
        for u in [&read, &edit, &admin, &api_only, &user(&[])] {
            assert!(authorize(Requirement::Authenticated, Some(u)).is_ok());
        }
        // `edit` grants nothing in Periodic Lab (Travis, 2026-12-19).
        for u in [&read, &edit, &api_only] {
            assert_eq!(authorize(Requirement::Admin, Some(u)), Err(StatusCode::FORBIDDEN));
        }
        assert!(authorize(Requirement::Admin, Some(&admin)).is_ok());
        assert!(authorize(Requirement::Admin, Some(&CurrentUser::local())).is_ok());
    }

    #[test]
    fn has_access_is_the_login_grant() {
        // `login` is the Janus grant; `admin` implies access so
        // the no-access state never contradicts Settings access.
        assert!(user(&["login"]).has_access());
        assert!(user(&["login", "read"]).has_access());
        assert!(user(&["admin"]).has_access());
        assert!(CurrentUser::local().has_access());
        // Signed in but not granted Periodic Lab yet: no roles,
        // or only roles that grant nothing here.
        for roles in [
            &[][..],
            &["read"][..],
            &["edit"][..],
            &["api"][..],
            &["read", "edit", "api"][..],
        ] {
            assert!(!user(roles).has_access(), "{roles:?}");
            // Public read still works for them; Settings does not.
            assert!(authorize(Requirement::Public, Some(&user(roles))).is_ok());
            assert_eq!(
                authorize(Requirement::Admin, Some(&user(roles))),
                Err(StatusCode::FORBIDDEN)
            );
        }
    }

    fn sign(key: &SigningKey, kid: &str, claims: serde_json::Value) -> String {
        let header = URL_SAFE_NO_PAD
            .encode(serde_json::json!({"alg":"EdDSA","typ":"JWT","kid":kid}).to_string());
        let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
        let signing = format!("{header}.{payload}");
        let sig = key.sign(signing.as_bytes());
        format!("{signing}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes()))
    }

    #[test]
    fn internal_endpoint_rewrite() {
        // Public issuer is the browser's localhost; server-to-server
        // calls go via the host gateway instead.
        assert_eq!(
            rewrite_to_internal(
                "http://localhost:8085/token",
                "http://localhost:8085",
                "http://host.docker.internal:8085"
            ),
            "http://host.docker.internal:8085/token"
        );
        // No internal override: untouched.
        assert_eq!(
            rewrite_to_internal(
                "http://localhost:8085/jwks",
                "http://localhost:8085",
                "http://localhost:8085"
            ),
            "http://localhost:8085/jwks"
        );
        // Endpoint under a different origin: untouched, and a mere
        // string prefix (localhost:80855) must not match.
        assert_eq!(
            rewrite_to_internal(
                "http://localhost:80855/token",
                "http://localhost:8085",
                "http://host.docker.internal:8085"
            ),
            "http://localhost:80855/token"
        );
    }

    #[test]
    fn id_token_verification() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let jwks = serde_json::json!({"keys": [{
            "kty": "OKP", "crv": "Ed25519", "kid": "k1", "alg": "EdDSA",
            "x": URL_SAFE_NO_PAD.encode(key.verifying_key().to_bytes()),
        }]});
        let claims = serde_json::json!({
            "iss": "https://janus.example", "sub": "abc", "aud": "periodic-lab",
            "exp": 2000, "nonce": "n1", "roles": ["admin"],
        });
        let token = sign(&key, "k1", claims.clone());
        assert!(verify_id_token(&token, &jwks, "https://janus.example", "periodic-lab", "n1", 1000).is_ok());
        // Wrong audience / nonce / expired.
        assert!(verify_id_token(&token, &jwks, "https://janus.example", "other", "n1", 1000).is_err());
        assert!(verify_id_token(&token, &jwks, "https://janus.example", "periodic-lab", "nope", 1000).is_err());
        assert!(verify_id_token(&token, &jwks, "https://janus.example", "periodic-lab", "n1", 3000).is_err());
        // Tampered payload.
        let mut parts: Vec<&str> = token.split('.').collect();
        let forged = URL_SAFE_NO_PAD.encode(
            serde_json::json!({"iss":"https://janus.example","sub":"abc","aud":"periodic-lab","exp":2000,"nonce":"n1","roles":["admin","super"]}).to_string(),
        );
        parts[1] = &forged;
        assert!(verify_id_token(&parts.join("."), &jwks, "https://janus.example", "periodic-lab", "n1", 1000).is_err());
        // Unknown kid.
        let token2 = sign(&key, "k2", claims);
        assert!(verify_id_token(&token2, &jwks, "https://janus.example", "periodic-lab", "n1", 1000).is_err());
    }

    // ----- back-channel logout -----

    fn jwks_for(key: &SigningKey) -> serde_json::Value {
        serde_json::json!({"keys": [{
            "kty": "OKP", "crv": "Ed25519", "kid": "k1", "alg": "EdDSA",
            "x": URL_SAFE_NO_PAD.encode(key.verifying_key().to_bytes()),
        }]})
    }

    fn logout_claims() -> serde_json::Value {
        serde_json::json!({
            "iss": "http://janus.test", "aud": "periodic-lab",
            "iat": 1000, "exp": 2000, "jti": "jti-1",
            "events": { BACKCHANNEL_LOGOUT_EVENT: {} },
            "sid": "sid-1", "sub": "sub-a",
        })
    }

    #[test]
    fn logout_token_verification() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let jwks = jwks_for(&key);
        let verify = |claims: serde_json::Value| {
            verify_logout_token(
                &sign(&key, "k1", claims),
                &jwks,
                "http://janus.test",
                "periodic-lab",
                1500,
            )
        };
        // sid+sub, sid-only, and sub-only are all legal shapes.
        let both = verify(logout_claims()).unwrap();
        assert_eq!(both.sid.as_deref(), Some("sid-1"));
        assert_eq!(both.sub.as_deref(), Some("sub-a"));
        let mut sid_only = logout_claims();
        sid_only.as_object_mut().unwrap().remove("sub");
        assert_eq!(verify(sid_only).unwrap().sub, None);
        let mut sub_only = logout_claims();
        sub_only.as_object_mut().unwrap().remove("sid");
        assert_eq!(verify(sub_only).unwrap().sid, None);

        // Every rejection path: wrong aud/iss, expired, missing
        // or wrong events, a nonce (ID-token replay), neither
        // sid nor sub, and sid/sub present but unusable (which
        // must not degrade into a wider delete).
        let mut bad = logout_claims();
        bad["aud"] = "bandscope".into();
        assert!(verify(bad).is_err(), "wrong audience");
        let mut bad = logout_claims();
        bad["iss"] = "http://evil.test".into();
        assert!(verify(bad).is_err(), "wrong issuer");
        let mut bad = logout_claims();
        bad["exp"] = 1200.into();
        assert!(verify(bad).is_err(), "expired");
        let mut bad = logout_claims();
        bad.as_object_mut().unwrap().remove("events");
        assert!(verify(bad).is_err(), "no events");
        let mut bad = logout_claims();
        bad["events"] = serde_json::json!({"http://example.test/other-event": {}});
        assert!(verify(bad).is_err(), "wrong event");
        let mut bad = logout_claims();
        bad["events"] = serde_json::json!({BACKCHANNEL_LOGOUT_EVENT: "yes"});
        assert!(verify(bad).is_err(), "event value not an object");
        let mut bad = logout_claims();
        bad["nonce"] = "n1".into();
        assert!(verify(bad).is_err(), "nonce present");
        let mut bad = logout_claims();
        bad.as_object_mut().unwrap().remove("sid");
        bad.as_object_mut().unwrap().remove("sub");
        assert!(verify(bad).is_err(), "neither sid nor sub");
        let mut bad = logout_claims();
        bad["sid"] = "".into();
        assert!(verify(bad).is_err(), "empty sid");
        let mut bad = logout_claims();
        bad["sid"] = 42.into();
        assert!(verify(bad).is_err(), "numeric sid");
        let mut bad = logout_claims();
        bad.as_object_mut().unwrap().remove("jti");
        assert!(verify(bad).is_err(), "no jti");

        // Bad signature: a different key under the same kid.
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let forged = sign(&other, "k1", logout_claims());
        assert!(
            verify_logout_token(&forged, &jwks, "http://janus.test", "periodic-lab", 1500)
                .is_err(),
            "bad signature"
        );
        // An ID token is not a logout token (nonce + no events).
        let id_token = sign(
            &key,
            "k1",
            serde_json::json!({
                "iss": "http://janus.test", "aud": "periodic-lab",
                "exp": 2000, "nonce": "n1", "sub": "sub-a", "sid": "sid-1",
            }),
        );
        assert!(
            verify_logout_token(&id_token, &jwks, "http://janus.test", "periodic-lab", 1500)
                .is_err(),
            "ID token replayed as logout token"
        );
    }

    #[test]
    fn end_session_url_lands_home() {
        let config = AuthConfig {
            mode: AuthMode::Janus,
            issuer_url: "http://localhost:8085".into(),
            internal_url: "http://localhost:8085".into(),
            client_id: "periodic-lab".into(),
            client_secret: "test".into(),
            public_url: "http://localhost:8081".into(),
            cookie_secure: false,
        };
        assert_eq!(
            end_session_url("http://localhost:8085/oauth/logout", &config),
            "http://localhost:8085/oauth/logout?post_logout_redirect_uri=http%3A%2F%2Flocalhost%3A8081%2F&client_id=periodic-lab"
        );
    }

    #[test]
    fn logout_token_form_parsing() {
        assert_eq!(logout_token_from_form(b"logout_token=abc.def.ghi").unwrap(), "abc.def.ghi");
        assert_eq!(
            logout_token_from_form(b"other=1&logout_token=a%2Bb+c").unwrap(),
            "a+b c"
        );
        assert!(logout_token_from_form(b"").is_err());
        assert!(logout_token_from_form(b"logout_token=").is_err());
        assert!(logout_token_from_form(b"logout_token=a&logout_token=b").is_err());
        assert!(logout_token_from_form(b"logout_token=%zz").is_err());
    }

    async fn backchannel_app(mode: AuthMode) -> (Router, Pool, SigningKey) {
        let pool = crate::db::test_pool().await;
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let config = AuthConfig {
            mode,
            issuer_url: "http://janus.test".into(),
            internal_url: "http://janus.test".into(),
            client_id: "periodic-lab".into(),
            client_secret: "test-secret".into(),
            public_url: "http://localhost:8081".into(),
            cookie_secure: false,
        };
        let state = AuthState::new(pool.clone(), config);
        // Seed the discovery/JWKS cache the way a completed login
        // would have, so no network is involved.
        *state.discovery.write().await = Some(Discovery {
            issuer: "http://janus.test".into(),
            authorization_endpoint: "http://janus.test/authorize".into(),
            token_endpoint: "http://janus.test/token".into(),
            jwks_uri: "http://janus.test/jwks".into(),
            end_session_endpoint: None,
            jwks: jwks_for(&key),
        });
        let app = auth_routes()
            .with_state(state.clone())
            .layer(axum::middleware::from_fn_with_state(state, auth_middleware));
        (app, pool, key)
    }

    async fn add_local_session(pool: &Pool, sub: &str, token: &str, janus_sid: Option<&str>) {
        sqlx::query(
            "INSERT INTO app_users (sub, username, display_name, roles_json, \
             first_seen_at, last_login_at) VALUES ($1, $1, $1, '[\"login\"]', 1, 1) \
             ON CONFLICT(sub) DO NOTHING",
        )
        .bind(sub)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO sessions (token_hash, sub, csrf_hash, created_at, expires_at, \
             last_seen_at, janus_sid) VALUES ($1, $2, $3, 1, 4102444800, 1, $4)",
        )
        .bind(hash_token(token))
        .bind(sub)
        .bind(hash_token(&format!("csrf-{token}")))
        .bind(janus_sid)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn session_alive(pool: &Pool, token: &str) -> bool {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE token_hash = $1")
            .bind(hash_token(token))
            .fetch_one(pool)
            .await
            .unwrap();
        n == 1
    }

    fn live_logout_token(key: &SigningKey, sid: Option<&str>, sub: Option<&str>) -> String {
        let mut claims = serde_json::json!({
            "iss": "http://janus.test", "aud": "periodic-lab",
            "iat": now(), "exp": now() + 3600, "jti": "jti-live",
            "events": { BACKCHANNEL_LOGOUT_EVENT: {} },
        });
        if let Some(sid) = sid {
            claims["sid"] = sid.into();
        }
        if let Some(sub) = sub {
            claims["sub"] = sub.into();
        }
        sign(key, "k1", claims)
    }

    async fn post_backchannel(
        app: &Router,
        body: String,
        content_type: &str,
        cookie: Option<&str>,
    ) -> (StatusCode, Option<String>, String) {
        use tower::ServiceExt;
        let mut builder = axum::http::Request::builder()
            .method("POST")
            .uri("/auth/backchannel-logout")
            .header(header::CONTENT_TYPE, content_type);
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        let req = builder.body(axum::body::Body::from(body)).unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let cache = resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, cache, String::from_utf8_lossy(&bytes).to_string())
    }

    #[tokio::test]
    async fn backchannel_logout_deletes_only_the_named_central_session() {
        let (app, pool, key) = backchannel_app(AuthMode::Janus).await;
        // A under two central sessions plus a pre-migration
        // session with no sid link; B under its own session, and
        // (pathological collision) a B row carrying A's sid.
        add_local_session(&pool, "sub-a", "a-sid1", Some("sid-1")).await;
        add_local_session(&pool, "sub-a", "a-sid2", Some("sid-2")).await;
        add_local_session(&pool, "sub-a", "a-legacy", None).await;
        add_local_session(&pool, "sub-b", "b-sid9", Some("sid-9")).await;
        add_local_session(&pool, "sub-b", "b-sid1", Some("sid-1")).await;

        // sid+sub: only A's sid-1 session goes. B's cookie rides
        // along with no CSRF header — the endpoint is CSRF-exempt
        // (signature-authenticated), so this must still succeed
        // and must not touch B.
        let token = live_logout_token(&key, Some("sid-1"), Some("sub-a"));
        let (status, cache, body) = post_backchannel(
            &app,
            format!("logout_token={}", pct(&token)),
            "application/x-www-form-urlencoded",
            Some("periodic_lab_session=b-sid9; periodic_lab_csrf=csrf-b-sid9"),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        assert!(!session_alive(&pool, "a-sid1").await, "named session deleted");
        for alive in ["a-sid2", "a-legacy", "b-sid9", "b-sid1"] {
            assert!(session_alive(&pool, alive).await, "{alive} must survive sid+sub logout");
        }

        // sid-only: that central session's local sessions go,
        // whoever they belong to; the legacy row still survives.
        let token = live_logout_token(&key, Some("sid-2"), None);
        let (status, _, body) = post_backchannel(
            &app,
            format!("logout_token={}", pct(&token)),
            "application/x-www-form-urlencoded",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(!session_alive(&pool, "a-sid2").await);
        assert!(session_alive(&pool, "a-legacy").await);
        assert!(session_alive(&pool, "b-sid9").await);

        // Unknown sid is still 200 (nothing to delete is not an
        // error Janus should retry or learn from).
        let token = live_logout_token(&key, Some("sid-never-seen"), Some("sub-a"));
        let (status, cache, _) = post_backchannel(
            &app,
            format!("logout_token={}", pct(&token)),
            "application/x-www-form-urlencoded",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cache.as_deref(), Some("no-store"));
    }

    #[tokio::test]
    async fn backchannel_logout_sub_only_deletes_all_that_users_sessions() {
        let (app, pool, key) = backchannel_app(AuthMode::Janus).await;
        add_local_session(&pool, "sub-a", "a-sid1", Some("sid-1")).await;
        add_local_session(&pool, "sub-a", "a-legacy", None).await;
        add_local_session(&pool, "sub-b", "b-sid9", Some("sid-9")).await;

        let token = live_logout_token(&key, None, Some("sub-a"));
        let (status, cache, body) = post_backchannel(
            &app,
            format!("logout_token={}", pct(&token)),
            "application/x-www-form-urlencoded",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        assert!(!session_alive(&pool, "a-sid1").await);
        assert!(!session_alive(&pool, "a-legacy").await, "sub-only reaches pre-migration rows");
        assert!(session_alive(&pool, "b-sid9").await, "other user untouched");
    }

    #[tokio::test]
    async fn backchannel_logout_rejects_invalid_tokens() {
        let (app, pool, key) = backchannel_app(AuthMode::Janus).await;
        add_local_session(&pool, "sub-a", "a-sid1", Some("sid-1")).await;
        let form = "application/x-www-form-urlencoded";

        // Bad signature (different key, same kid).
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let forged = live_logout_token(&other, Some("sid-1"), Some("sub-a"));
        // Wrong audience (a logout token minted for Bandscope).
        let mut claims = serde_json::json!({
            "iss": "http://janus.test", "aud": "bandscope",
            "iat": now(), "exp": now() + 3600, "jti": "j",
            "events": { BACKCHANNEL_LOGOUT_EVENT: {} },
            "sid": "sid-1", "sub": "sub-a",
        });
        let wrong_aud = sign(&key, "k1", claims.clone());
        // Wrong events.
        claims["aud"] = "periodic-lab".into();
        claims["events"] = serde_json::json!({"http://example.test/nope": {}});
        let wrong_events = sign(&key, "k1", claims);

        for (label, body, ct) in [
            ("bad signature", format!("logout_token={}", pct(&forged)), form),
            ("wrong audience", format!("logout_token={}", pct(&wrong_aud)), form),
            ("wrong events", format!("logout_token={}", pct(&wrong_events)), form),
            ("missing field", "something_else=1".to_string(), form),
            ("not a form", format!("logout_token={}", pct(&forged)), "application/json"),
            ("garbage token", "logout_token=not-a-jwt".to_string(), form),
        ] {
            let (status, cache, _) = post_backchannel(&app, body, ct, None).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{label}");
            assert_eq!(cache.as_deref(), Some("no-store"), "{label}");
            assert!(session_alive(&pool, "a-sid1").await, "{label} must delete nothing");
        }
    }

    #[tokio::test]
    async fn backchannel_logout_is_404_in_standalone() {
        let (app, pool, key) = backchannel_app(AuthMode::Standalone).await;
        add_local_session(&pool, "sub-a", "a-sid1", Some("sid-1")).await;
        let token = live_logout_token(&key, Some("sid-1"), Some("sub-a"));
        let (status, _, _) = post_backchannel(
            &app,
            format!("logout_token={}", pct(&token)),
            "application/x-www-form-urlencoded",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(session_alive(&pool, "a-sid1").await);
    }

    #[test]
    fn frontend_rechecks_me_on_focus_and_visibility() {
        // No JS test runner in this repo, so pin the wiring the
        // way the nginx prefix test pins proxying: the layout
        // must listen for both events, gate visibility on
        // 'visible', and route through the throttled refreshMe
        // (which itself must re-fetch /api/me and only in Janus
        // mode with a signed-in user).
        let layout = include_str!("../web/src/routes/+layout.svelte");
        assert!(layout.contains("addEventListener('focus'"), "layout focus listener");
        assert!(
            layout.contains("addEventListener('visibilitychange'"),
            "layout visibilitychange listener"
        );
        assert!(
            layout.contains("document.visibilityState === 'visible'"),
            "only re-check when becoming visible"
        );
        assert!(layout.contains("refreshMe"), "layout calls refreshMe");
        assert!(layout.contains("removeEventListener('focus'"), "listeners cleaned up");
        let auth_ts = include_str!("../web/src/lib/auth.svelte.ts");
        assert!(auth_ts.contains("export function refreshMe"), "refreshMe exists");
        assert!(auth_ts.contains("ME_RECHECK_THROTTLE_MS"), "re-check is throttled");
        assert!(auth_ts.contains("fetch('/api/me')"), "refreshMe re-fetches /api/me");
        assert!(
            auth_ts.contains("auth.me?.mode !== 'janus'"),
            "standalone/anonymous tabs do not poll"
        );
    }

    #[test]
    fn frontend_theme_persists_server_side_only_for_janus_users() {
        // Same no-JS-runner pinning as above, for the theme
        // preference: the toggle always caches to localStorage,
        // PUTs to the server only in Janus mode with a signed-in
        // user (standalone/anonymous never PUT — localStorage is
        // their store), and the layout applies the /api/me theme
        // on login so the choice follows the user across devices.
        let theme_ts = include_str!("../web/src/lib/theme.svelte.ts");
        assert!(
            theme_ts.contains("localStorage.setItem('theme'"),
            "toggle caches to localStorage"
        );
        assert!(
            theme_ts.contains("fetch('/api/me/theme'"),
            "toggle PUTs the preference"
        );
        assert!(
            theme_ts.contains("auth.me?.mode === 'janus' && auth.me.user"),
            "PUT only when Janus mode and logged in"
        );
        assert!(
            theme_ts.contains("csrfHeader()"),
            "PUT carries the CSRF header"
        );
        assert!(
            theme_ts.contains("export function applyServerTheme"),
            "server theme can be applied on login"
        );
        let layout = include_str!("../web/src/routes/+layout.svelte");
        assert!(
            layout.contains("applyServerTheme(auth.me.theme)"),
            "layout applies the /api/me theme"
        );
        let auth_ts = include_str!("../web/src/lib/auth.svelte.ts");
        assert!(
            auth_ts.contains("theme?: 'dark' | 'light' | null"),
            "Me carries the stored theme"
        );
        // The fleet theme values, and Travis's naming rule: it
        // is a theme, not tokens (a token is an API key).
        let css = include_str!("../web/src/app.css");
        for needle in [
            "--bg: #0b0f16", "--surface: #111826", "--surface-2: #0e1420",
            "--border: #1e293b", "--text: #e2e8f0", "--muted: #94a3b8",
            "--accent: #58a6ff", "--success: #34d399", "--warn: #fbbf24",
            "--danger: #f87171", "--accent: #0969da", "--success: #1a7f37",
            "--warn: #9a6700", "--danger: #cf222e",
        ] {
            assert!(css.contains(needle), "app.css missing fleet theme value {needle}");
        }
        assert!(!css.contains("Theme tokens"), "theme, not tokens");
    }
}
