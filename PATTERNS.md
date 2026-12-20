# Patterns journal

A running record of solutions that recur across Travis's database
applications (Periodic Lab, Bandscope, and whatever comes next), and of
places where implementations diverge and why. Purpose: if a shared framework
is ever extracted — after roughly eight apps, explicitly not now — it should
be based on this evidence, not on speculation. Add a dated entry each time a
pattern repeats or diverges. Keep entries concise and factual.

## 2026-12-18 — Overlay seed lifecycle (seed/user layers)

- **Pattern:** curated collections live as a seed file in git plus an
  optional gitignored `*-user.csv` overlay, merged by stable key, user layer
  wins (union filesystem, copy-on-write). Add → user layer only; edit a seed
  row → full-row override in the user file; delete a seed row → tombstone
  (`_deleted=1`); delete your own row → it leaves the user file.
- **Lifecycle:** database is the working store; files are import/export
  artifacts moved deliberately. No file writes per edit, no seed reload on
  startup. First run (empty DB) auto-loads seed + overlay. Then explicit
  actions only: Reload seed data (merge with preview diff), Reset to seed
  data (destructive, separate), Export to seed data (overlay vs into seed
  files), per-collection dirty indicator, CLI `apply-overlay` flattening
  overlays into seed files so improved data can be pushed to GitHub.
- **Where used:** Periodic Lab (`feat/seed-fetch-dump-cli`): molecules,
  materials, glossary overlays; Settings page; `collection_state` dirty
  tracking. Bandscope: notable stations designed CRUD-ready (stable slug,
  `source` seed/user, `locked`) in anticipation; Settings/CRUD not yet built.
- **Divergence:** Bandscope's logbook is pure user data (no seed beneath it)
  and exports as CSV/ADIF, never dumped into git. Periodic Lab is all
  reference data, so dump-to-seed is safe there. Same verbs, opposite
  default for user data.

## 2026-12-18 — fetch / seed / dump verbs

- **Pattern:** three verbs for the whole data lifecycle. `fetch <source>`
  network → data files only (diffable in git, only step needing internet/API
  keys); `seed` files → DB, all tables, idempotent, `--check` dry-run diff,
  `--prune` opt-in; `dump`/`export` DB → files (overlay or seed flavour).
  Old one-off importer names become dated deprecated aliases: pure renames
  run the new verb, semantic changes run fetch+seed to reproduce the old end
  state.
- **Where used:** Periodic Lab (16 dispatch arms collapsed). Bandscope:
  not yet — allocations/receivers/notable are seeded JSON, logbook has
  CSV/ADIF export; adopting the same verbs is the planned convergence.
- **Divergence:** Periodic Lab fetch for materials/crystals/3D conformers
  still goes through legacy DB importers then dumps snapshot files
  (announced in CLI output); spectra/descriptions/isotopes/molecule
  snapshot fetch purely to files. Seed side is file-based everywhere.

## 2026-12-18 — Stack boilerplate

- **Pattern:** Rust backend (axum, tokio, sqlx AnyPool, SQLite now /
  PostgreSQL later, embedded sqlx migrations, dotenvy), SvelteKit frontend
  as static SPA (adapter-static fallback, Svelte 5 runes, hand-written CSS,
  dark theme), Dockerfile with `api` + `web` (nginx proxying `/api`)
  targets, docker-compose with DB volume and `WEB_PORT`, vite dev proxy
  `/api` → :3000. Bootstrap-from-git-checkout is a hard requirement;
  walled-garden app builders are rejected.
- **Where used:** Periodic Lab (origin, vibe-coded with Claude Code on a
  Focus Friday), Bandscope (deliberately copied stack/feel).
- **Divergence:** Bandscope embeds seed JSON in the binary (`include_str!`);
  Periodic Lab reads `data/` from disk at seed/reload time, which the
  overlay lifecycle requires. Disk-read is the converging choice.

## 2026-12-18 — Snapshot bundling for offline bootstrap

- **Pattern:** network-derived reference data is fetched once into a
  bundled snapshot file with provenance (source, retrieved date, regenerate
  command), so a fresh checkout is fully populated offline with no API key.
  Regeneration is a subcommand of the app itself, reusing its API client and
  retry/pacing logic.
- **Where used:** Periodic Lab molecules snapshot (194/194 PubChem
  CID/formula/SMILES, 56 KB); materials snapshot + CIFs and
  spectral-lines CSV added by dump/fetch. Bandscope: curated allocations /
  receivers / notable JSON are the hand-written equivalent.
- **Update (2026-12-18, later):** snapshot-without-3D left ordinary
  molecules (water, ethanol) showing 'no 3d model' on a fresh checkout —
  bootstrap completeness is per-feature, not per-table. PubChem conformers
  are now bundled too (`fetch molecules --3d`, pure fetch-to-file, never
  overwriting existing files), sharing `data/molecules_3d/` with the
  RDKit-computed models; `index.csv` there records per-file provenance
  (`pubchem`/`rdkit` + retrieval date), and seed import respects it
  (PubChem replaces RDKit, never the reverse).
- **Divergence:** none yet; Bandscope has no network source to snapshot.

## 2026-12-18 — Source-tier column

- **Pattern:** rows carry a `source` tier recording how much enrichment they
  have (`seed` name-only → `snapshot` bundled data → `pubchem`/`Materials
  Project` importer-enriched; `user` for overlay-added). Seed/reload may
  refresh lower tiers and must never downgrade higher ones; absorb helpers
  carry labels/description from a seed row into its enriched replacement
  and delete the seed row, so enrichment replaces rather than duplicates.
- **Where used:** Periodic Lab molecules (migration 017) and materials;
  Bandscope notable stations (`source` seed/user + `locked`).
- **Divergence:** Bandscope's tier is about ownership (seed vs user edits);
  Periodic Lab's is about enrichment depth. The overlay lifecycle unifies
  them: user layer wins over seed, enriched fields never downgrade.

## 2026-12-19 — Backend migration wizard (SQLite <-> PostgreSQL)

- **Pattern:** Janus Phase 1.5 shape, via Bandscope (1264d16):
  `DATABASE_URL` selects the backend through sqlx's `Any` pool;
  `<APP>_DB_SCHEMA` (`PERIODIC_LAB_DB_SCHEMA` here, after
  `JANUS_DB_SCHEMA`/`BANDSCOPE_DB_SCHEMA`) pins `search_path` to a
  dedicated schema in a shared database (`app_dev`/`periodic_lab`).
  Settings wizard + `test-db`/`migrate-db` CLI twins share
  `src/backend.rs`: test-connect with categorized errors, typed
  `WIPE` for a non-empty target (schema-scoped inspect/wipe —
  never touches other schemas), maintenance 503 on writes during
  the copy (reads + status poll stay up), FK-order copy with
  explicit columns, ids preserved, PG identity sequences reset,
  row counts verified in one target transaction. The app never
  writes `.env`; it shows the masked `DATABASE_URL` (+ schema) to
  set before restart. Password exists only for one request —
  never logged, persisted, or echoed unmasked except the
  reveal/copy completion block. Compose passes the env through
  and deliberately has NO Postgres service.
- **Portable subset:** `$n` placeholders, BIGINT / DOUBLE
  PRECISION / TEXT columns only (REAL is float4 on Postgres),
  `lower()` for case-insensitive matching (never `COLLATE
  NOCASE`; never bare `LIKE` — SQLite's is ASCII
  case-insensitive, Postgres's is not, so `LOWER(...) LIKE`),
  `CAST(... AS BIGINT)` around CASE/length() integer results,
  `NULLS LAST` where ordering matters, catalog `name` columns
  cast `::text` / booleans `::int` (the Any driver cannot decode
  them), and schema existence probed in `pg_namespace` BEFORE
  any `CREATE SCHEMA` (`IF NOT EXISTS` checks database CREATE
  privilege first and breaks the least-privilege pre-created
  schema shape). Migrations split `migrations/sqlite/` (original
  files moved, checksums unchanged) + `migrations/postgres/`,
  same versions, lockstep.
- **Where used:** Janus (origin), Bandscope, Periodic Lab (this
  entry). Periodic Lab divergences: schema was portable from
  migration 001, so the two migration directories currently hold
  identical SQL; no identity PKs (natural keys everywhere), so
  the sequence-reset machinery is present but has nothing to
  reset; no auth/session tables, so no ephemeral exclusions —
  everything durable copies, `collection_state` included.
- **Audit fixes (2026-12-19, mirrored from Bandscope):** source
  read fully into memory BEFORE target connect/inspect/wipe
  (regression-tested: a source-read failure never wipes);
  target-is-current guard on normalized identity (default port,
  host case/localhost spellings, blank schema = public,
  canonicalized SQLite path), never display strings;
  `search_path` always pinned (blank = `public`, no `, public`
  fallthrough, so `"$user"` cannot capture tables); non-empty row
  count schema-qualified with its error propagated, not read as 0.
- **Gating divergence:** Bandscope's wizard is app-admin via the
  `/api/settings/` classification (standalone local user allowed).
  Periodic Lab has no auth yet: standalone single local user runs
  it, gated exactly like the rest of Settings. Routes already sit
  under `/api/settings/backend*` so Janus indoctrination's admin
  classification covers them with no route changes; attempt rate
  limiting is per peer IP (no user identity yet). When auth
  lands: add session tables as known-but-uncopied, block
  `/auth/` in maintenance mode, key rate limiting by user+IP.
  (Superseded same day: Janus onboarding landed — see the
  Janus entry below; all three follow-ups are done there.)
- **Seed/overlay:** rows copy as-is (source tiers included),
  overlay files untouched, Reload seed data works after the
  switch. Real-Postgres verification is the operator's (no PG on
  the dev VM); SQLite->SQLite copy is test-covered.

## 2026-12-19 — Janus indoctrination, third copy (Periodic Lab): extraction candidates

- **Pattern:** `AUTH_MODE=standalone|janus`, standalone default =
  exactly the single-user app (implicit local admin, Settings
  open, permissive CORS for vite dev). Janus mode: public read,
  role-gated writes, one auth middleware classifying
  (method, path) -> requirement and inserting a `CurrentUser`
  extension; handlers keep their `State<Pool>` shape. OIDC
  authorization-code + PKCE with state/nonce, Ed25519 ID-token
  verification against Janus JWKS (cached discovery+JWKS,
  refetch once on unknown kid), local hashed sessions (7 d,
  `*_session` HttpOnly + `*_csrf` cookies), double-submit CSRF
  on cookie-authenticated mutations bound to the session row,
  same-origin-only in Janus mode (no permissive CORS).
  `JANUS_ISSUER_URL` public (iss validation, authorize/logout,
  chip deep-links) vs `JANUS_INTERNAL_URL` server-to-server
  (discovery fetched internally but must name the public issuer;
  token/JWKS endpoints rewritten onto the internal base).
  Compose: pinned subnet/gateway per app (Janus 172.20.0.0/24,
  Bandscope 172.21.0.0/24, Periodic Lab 172.22.0.0/24),
  `extra_hosts` mapping `host.docker.internal` to that gateway
  (never `host-gateway`), env passthrough, no Postgres service.
  nginx proxies `^/(api|auth)/` with a route-prefix regression
  test scanning the route tables. Fleet user chip top-right
  (avatar/name/chevron, Escape/outside-click/navigation close),
  identity items deep-linking to Janus
  (`{issuer}/profile`, `#api-keys`, `{issuer}/sessions`), Log
  out ends the central Janus session; Log in button when
  anonymous. Anonymous frontend makes no personal fetches (no
  401 banners). Backend wizard: `app_users` copies, `sessions`/
  `auth_flows` known-but-uncopied, maintenance blocks `/auth/`,
  attempt rate limiting keyed user+IP.
- **Where used:** Janus (origin), Bandscope (first consumer,
  Phase A tested as admin + regular user), Periodic Lab
  `feat/janus-auth` (this entry, third copy). Per the standing
  rule this diff is the extraction spec if a shared crate ever
  earns its place; no shared crate yet (framework waits for
  ~8 apps).
- **Identical (extraction candidates):** `AuthConfig::from_env`
  shape and validation; discovery fetch/cache + issuer check +
  `rewrite_to_internal`; `verify_id_token` (pure, throwaway-key
  tested); login/callback/logout/me handlers; session resolve +
  expiry + `last_seen_at`; CSRF double-submit check;
  `app_users`/`sessions`/`auth_flows` table shapes (migration
  twins sqlite/postgres); `auth.svelte.ts` loadMe/isAdmin/
  csrf/logout; UserChip mechanics and styles; compose
  subnet/extra_hosts/env block; nginx location + prefix test;
  `.env.example` auth block; HTTP authz-matrix test harness
  (seeded sessions, oneshot calls).
- **Diverged (app policy, stays local):** Periodic Lab
  classification is two tiers — Public / Admin (`/api/settings/*`
  prefix is the whole policy, glossary CRUD + backend wizard
  included; `edit` grants nothing, Travis 2026-12-19). No
  Personal/Editor tiers, no per-user data or pre-Janus claim
  path, no clubs, no notifications/bell, no API-key
  introspection or `/api/v1/` CSRF exemption, no rate limiter
  beyond the wizard's. Bandscope keeps all of those. Cookie
  names, default client id, local-user colour, and the chip's
  app-local menu items are per-app constants. Frontend helpers
  shrink accordingly (`canUsePersonal`/`canEdit` absent here).
- **Lesson carried over:** verify the `admin` role is ticked on
  the Janus application before debugging Settings visibility
  (Bandscope missing-hat); redirect URI is
  `{PUBLIC_URL}/auth/callback` exactly, port included.
## Settings side-panel navigation (2026-12-19)

- **Pattern:** Settings is a left side-panel tab nav (Janus
  profile / Bandscope Settings style), one section visible at a
  time: Collections, Glossary, Database backend. Hash
  deep-links (`/settings#database`), roving-tabindex keyboard
  nav (arrows/Home/End, tablist/tab/tabpanel roles), sticky nav
  collapsing to a horizontal scroll row under 820px. Panels stay
  mounted (`hidden`) so in-progress form edits — glossary draft,
  backend wizard fields — survive section switches.
- **Why:** card piles are prototypes; once Settings holds
  several unrelated tools (data import/export, glossary,
  backend migration) it needs navigation, not scrolling.
  Management screens generally: sorted table list + edit screen
  (Janus), side-panel sections for settings/profile shapes.
- **Gating:** standalone single local user sees the tabs as
  before; in Janus mode (entry above, merged with this one
  2026-12-19) the whole page — tabs and panels included — is
  app-admin only (glossary included, Travis 2026-12-19:
  whoever edits the glossary should also reimport data).
  Anonymous/non-admin visitors get a plain login/admin-required
  wall, no empty panels, and no settings fetches fire.
## No-access state (2026-12-19)

- **Pattern:** an authenticated Janus user who has not been
  granted the application gets a dedicated state, not a bare
  403 or a silently reader-looking UI: "You have not been
  granted access to this application yet", with app name,
  username, "an administrator must grant you the `login` role
  in Janus", an Open Janus (issuer home) link, and Log out /
  switch user. Layout banner on public pages (they keep
  working — public read is unaffected), full `NoAccess` panel
  on Settings, identity + explanation in the user chip menu.
  Backend `/api/me` spells out `app_name`/`has_access`/`roles`
  at the top level so the UI never re-derives the verdict;
  Settings 403s for such users carry the same sentence.
- **Divergence:** `has_access` = `login` OR `admin` here.
  Bandscope counts any personal-layer role (login/read/edit/
  admin); Periodic Lab has no personal layer and `read`/`edit`
  grant nothing, so holding only those is still no-access.
  `admin` implies access so the state never contradicts
  Settings access.
- **Where used:** Bandscope (first, personal-layer flavour),
  Periodic Lab `feat/janus-auth` (this entry).

## 2026-12-19 — OIDC back-channel logout receiver (Periodic Lab)

- **Pattern:** central logout must propagate to clients, or a
  tab left open stays "logged in" after Janus logout. Janus's
  ID token carries `sid` (central-session id); the client
  stores it on its local session row at callback
  (`sessions.janus_sid`, nullable + indexed, migration twins;
  missing `sid` tolerated so an older Janus still logs people
  in). On central logout Janus POSTs a form
  `logout_token=<signed JWT>` to the registered
  `backchannel_logout_uri`. Receiver verifies Ed25519 against
  the same cached discovery/JWKS as login (server-to-server via
  `JANUS_INTERNAL_URL`, refetch once on unknown `kid` only, so
  forged tokens can't amplify JWKS fetches), `iss`, `aud` =
  client_id, `exp`, `iat`/`jti` present, `events` carrying
  `http://schemas.openid.net/event/backchannel-logout`, `sid`
  and/or `sub` present as non-empty strings, and NO `nonce`
  (ID-token replay guard). Deletion scope, narrowest first:
  `sid`+`sub` → that central session's local sessions for that
  subject; `sid` alone → that central session's; `sub` alone →
  all of that user's local sessions (also the only form that
  reaches pre-migration rows with no `janus_sid`). `200` +
  `Cache-Control: no-store` even when nothing matched, `400`
  invalid (deletes nothing), `404` standalone. CSRF-exempt by
  construction: no cookie, the signature is the credential —
  the exemption is the endpoint's absence from the CSRF path
  list, commented so nobody "fixes" it. Maintenance mode still
  blocks it (it deletes session rows; `/auth/` pauses during a
  backend migration), and sessions stay known-but-uncopied in
  the wizard copy spec, `janus_sid` included.
- **Registration shape:** the URI is server-to-server, so it is
  NOT `{PUBLIC_URL}/...` (browser-facing `localhost` is
  unreachable from Janus's container). Periodic Lab registers
  `http://host.docker.internal:8081/auth/backchannel-logout`
  (fleet `WEB_PORT` 8081; nginx already proxies `/auth/` to the
  api, pinned by an explicit regression test next to the
  generic route-prefix one).
- **Frontend half:** deleting the session row is not enough —
  an open tab keeps rendering the signed-in chip. Layout
  re-checks `/api/me` on window `focus` and on
  `visibilitychange` to `visible`, throttled (2 s, dedupes the
  focus+visibility pair) and only in Janus mode with a
  signed-in user; a failed re-check keeps the old state (a
  network blip is not a logout), a real one answers
  `user: null` and the chip/Settings react. No JS test runner
  here, so a Rust wiring test pins the listeners + throttle.
- **Where used:** Periodic Lab `feat/backchannel-logout`
  (receiver); Janus issues `sid` + logout tokens in parallel
  work. Bandscope is the next copy — same table column, same
  verifier shape (`verify_signed_jwt` shared by ID-token and
  logout-token checks), its own registration port.
- **Divergence:** none yet. Watch: if Janus ever sends `aud`
  as an array, the verifier already accepts it; `typ` is not
  enforced (Janus's choice there is unspecified).

## 2026-12-20 — Fleet theme harmonization + per-user theme preference

- **Pattern:** one shared fleet theme (Travis: "theme", never
  "tokens" — a token is an API key). Dark neutrals harmonized
  across Janus/Bandscope/Periodic Lab: bg `#0b0f16`, surface
  `#111826`, surface-2 `#0e1420`, border `#1e293b`, text
  `#e2e8f0`, muted `#94a3b8`; success/warn/danger `#34d399` /
  `#fbbf24` / `#f87171` dark, `#1a7f37` / `#9a6700` / `#cf222e`
  light. Each app keeps its own accent (Periodic Lab: blue
  `#58a6ff` dark / `#0969da` light, teal tag colour) and its
  existing light neutrals. CSS variables in `web/src/app.css`
  (`--bg`, `--surface`, …, `--success`/`--warn`/`--danger` new);
  canvas fallback hexes and the login-error page follow the same
  values.
- **Per-user preference:** the dark/light choice is stored
  server-side for signed-in Janus users so it follows them
  across devices: `user_preferences(user_sub PK, theme CHECK
  dark/light)` (migration 021 twins, no FK to `app_users` — the
  subject is the identity), `theme` in `/api/me` (null when
  unset/anonymous/standalone), `PUT /api/me/theme`
  `{"theme": "dark"|"light"}` upserting the caller's row.
  Classification gains a third tier, `Authenticated` (method+path
  exact): any signed-in user, deliberately not admin/Settings —
  even a no-access user may pick a theme. CSRF via the existing
  `/api/` write rule; maintenance mode blocks the PUT like every
  write; the table copies in the backend wizard after
  `app_users`. This is Periodic Lab's first per-user datum; the
  "no personal layer" divergence above now reads "none beyond
  the theme preference".
- **Standalone divergence:** standalone (and signed-out) keeps
  the theme in `localStorage` only — the frontend never PUTs
  there and the endpoint 404s in standalone mode (back-channel
  logout shape). Frontend: toggle always writes localStorage
  (app.html paints it pre-load, no flash) and PUTs only when
  Janus mode + logged in, waiting for `/api/me` if it has not
  answered yet; the layout applies the `/api/me` theme once per
  load on login (caching it to localStorage), and a toggle made
  before `/api/me` answered wins over the stored value. Toggle
  UI unchanged.
- **Where used:** Periodic Lab `feat/theme-harmonization` (this
  entry); Janus/Bandscope harmonize to the same neutrals in
  parallel work.
