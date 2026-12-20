# Periodic Lab

Periodic table explorer: Rust (axum, tokio, sqlx) backend and a SvelteKit frontend with Bohr models,
orbital diagrams, emission spectra, molecules (2D/3D) and solid-state materials with 3D crystal structures (3Dmol.js). Dark theme by default.

![Periodic Lab periodic table view: all 118 elements with CPK colours, search, colour-by picker and discovery-year slider](docs/screenshot.png)

![Periodic Lab element detail page for silicon: property cards, molar-mass converter and abundance bars](docs/screenshot-element.png)

## Prerequisites
- Rust (edition 2024 toolchain) and Node.js 20+
- Optional: a [Materials Project API key](https://next-gen.materialsproject.org/api) for crystal-structure imports

## Setup

### 1. Configure
    cp .env.example .env

Edit `.env` (gitignored; credentials live here):

| Variable | Purpose |
|---|---|
| `DATABASE_URL` | `sqlite://periodic-lab.db?mode=rwc` (default), or `postgres://USER:PASSWORD@host:5432/db` |
| `PERIODIC_LAB_DB_SCHEMA` | Postgres only: dedicated schema inside a shared database (e.g. `periodic_lab` in `app_dev`); unset = `public` |
| `BIND_ADDR` | API address, default `127.0.0.1:3000` |
| `MP_API_KEY` | Materials Project key, needed for `fetch crystals --source mp` / `fetch materials` |
| `COD_BASE_URL` | Optional COD mirror, default `https://www.crystallography.net/cod` |
| `CRYSTAL_DIR` | Directory of bundled `<Symbol>_<label>.cif` files, default `data/crystals` |
| `AUTH_MODE` | `standalone` (default) or `janus` — see [Authentication](#authentication) |

### 2. Start the API (seeds only on first run)
    cargo run

The database is the working store; files under `data/` are import/export
artifacts moved deliberately (design: [docs/seed-cli-design.md](docs/seed-cli-design.md);
recurring patterns across apps: [PATTERNS.md](PATTERNS.md)). On **first run**
(empty database) the app auto-loads seed + overlay files, so a fresh checkout
is fully browsable offline: 118 elements, descriptions, isotopes, glossary,
abundance, crystals, 194 molecules with formula/SMILES from the bundled
PubChem snapshot, 166 materials, and bundled 3D models for the seed
molecules (PubChem conformers + RDKit geometries, provenance in
`data/molecules_3d/index.csv`). **Later boots do not
reload files.** Synchronisation after that is explicit, like git:

- **Settings page** (`/settings`): collections with row counts and a dirty
  indicator (unexported edits), **Preview reload diff**, **Reload seed
  data** (merge), **Reset to seed data** (destructive), **Export** to
  overlay or seed files, glossary add, and the **Database backend**
  migration wizard (below).
- **Overlay files**: curated collections (molecules, materials, glossary)
  may have a gitignored `data/<collection>-user.csv` merged over the seed
  file by stable key, user wins. Add = user layer only; edit a seed row =
  full-row override in the user file; delete a seed row = tombstone row
  (`_deleted=1`). Export-to-overlay writes that layer; export-to-seed writes
  the seed files themselves.

### 3. Data lifecycle: fetch / seed / dump
Three verbs replace the old one-off importers (old names still work as
deprecated aliases and print the new spelling):

    # fetch: network -> data files only (diffable in git; the only step needing
    # internet or API keys). Then review `git diff data/` and seed/reload.
    cargo run -- fetch spectra --all          # NIST ASD -> data/spectral_lines.csv
    cargo run -- fetch molecules --seed       # PubChem -> data/molecules_snapshot.json
    cargo run -- fetch molecules "acetic acid"  # also appends a stub to data/molecules.txt
    cargo run -- fetch molecules --3d         # PubChem conformers -> data/molecules_3d/*.sdf (+ index.csv)
    cargo run -- fetch materials --seed       # Materials Project (MP_API_KEY) -> snapshot + CIFs
    cargo run -- fetch crystals --source mp --all   # or --source cod
    cargo run -- fetch descriptions --all     # Wikipedia -> data/element_descriptions.json
    cargo run -- fetch images --all           # Wikimedia -> web/static/elements
    cargo run -- fetch isotopes               # NIST -> data/isotopes.csv
    cargo run -- fetch decay                  # PubChem decay data into data/isotopes.csv

    # seed: data files (+ overlays) -> database, all units, idempotent.
    cargo run -- seed                         # everything
    cargo run -- seed --only molecules --only glossary
    cargo run -- seed --check                 # dry-run diff; non-zero exit if pending
    cargo run -- seed --prune                 # also delete seed-owned rows absent from files

    # dump/export: database -> files.
    cargo run -- dump --overlay               # curated edits -> data/*-user.csv (gitignored)
    cargo run -- dump --seed                  # curated + snapshot/index files into data/
    cargo run -- dump --seed --out /tmp/dump  # dump elsewhere to diff first

    # apply-overlay: flatten user overlays into the seed files (tombstones
    # become deletions), so improved data can be committed and pushed.
    cargo run -- apply-overlay

Units: `elements descriptions isotopes molecules materials models uses
abundance glossary crystals spectra`. Note: materials/crystals fetch
still passes through the legacy DB importers and then dumps snapshot files
(the CLI says so); molecule snapshot and 3D conformers fetch purely to
files, and the seed side is file-based for everything. Hand-editing a
seed file takes effect on the next explicit `seed`/Reload — not on restart.
`locked` entries in descriptions/isotopes survive fetch refreshes.

### 4. Start the frontend
    cd web
    npm install
    npm run dev          # http://localhost:5173, proxies /api to :3000

## Authentication

Two modes, chosen by `AUTH_MODE`:

- **`standalone`** (default): exactly the single-user app. Settings
  open, no identity server required. A fresh clone just works —
  this is a feature, not a dev escape hatch.
- **`janus`**: Periodic Lab becomes a client of
  [Janus](https://github.com/marsairforce/janus), the fleet login
  page. Everything readable stays **public read** with no login:
  the table, elements, molecules, materials, glossary, molar-mass
  calculator and SMILES sketch. **Settings is admin-only** — every
  `/api/settings/*` route (collections, reload preview/apply,
  reset, export, glossary create/update/delete, and the Database
  backend wizard) requires the `admin` role. Anonymous callers get
  401, logged-in non-admins 403. The boilerplate `edit` role
  grants nothing extra here (glossary editing lives in Settings);
  there is no personal layer beyond one preference: a signed-in
  user's dark/light theme is stored server-side
  (`PUT /api/me/theme`, any authenticated user — not admin, not
  Settings) and reported by `/api/me` on login, so it follows
  them across devices; standalone and signed-out visitors keep
  the theme in the browser's `localStorage`. No clubs or
  notifications. The Settings nav link hides for non-admins, but
  the API rule is the real gate, not the hidden link. Roles are
  snapshotted at login, so a grant change in Janus takes effect at
  next login; logging out ends the central Janus session too, and
  a central Janus logout ends the local session here (back-channel
  logout, below). A signed-in user who has not been granted Periodic Lab yet (no
  `login` role) gets a dedicated no-access state — "You have not
  been granted access to this application yet", who they are
  signed in as, and that an administrator must grant them access
  in Janus — while the public reference keeps working.

Register Periodic Lab in Janus (Admin → Applications):

1. Create application **`periodic-lab`**, confidential client.
2. Redirect URI **`{PUBLIC_URL}/auth/callback`** — exact match,
   including scheme, host, and port. Post-logout redirect
   **`{PUBLIC_URL}/`** — verbatim, trailing slash included
   (e.g. `http://localhost:8081/`). Janus only honours a
   post-logout redirect registered exactly; without it, Log out
   ends the central session but lands on the Janus login page
   instead of Periodic Lab home.
3. Tick the five boilerplate roles **`login/read/edit/admin/api`**
   and **verify `admin` is actually on the application** before
   debugging Settings visibility — a missing `admin` role on the
   application was the Bandscope missing-hat lesson; don't relearn
   it. `login` is the access grant and `admin` opens Settings;
   `read`/`edit`/`api` grant nothing here today.
4. Grant yourself `login` + `admin` in the Access matrix, put the client
   secret in `.env` (`JANUS_CLIENT_SECRET`, never in git), set
   `AUTH_MODE=janus`, `JANUS_ISSUER_URL`, and `PUBLIC_URL`, and
   restart.
5. Back-channel logout URI
   **`http://host.docker.internal:8081/auth/backchannel-logout`**
   (on the fleet host, where Periodic Lab's web port is 8081;
   use your own `WEB_PORT` if it differs). This one is
   server-to-server — Janus POSTs a signed logout token there
   when its central session ends — so it must be an address
   Janus's container can reach, **not** `{PUBLIC_URL}` with its
   browser-facing `localhost`. `host.docker.internal` from
   inside the Janus container reaches the host's published web
   port, and nginx proxies `/auth/` to the api like the login
   callback.

Back-channel logout, in detail: the ID token's `sid` claim (the
Janus central-session id) is stored on the local session row at
login (`sessions.janus_sid`, migration 020). When the central
session ends, Janus POSTs `logout_token=<signed JWT>` to the URI
above; Periodic Lab verifies the Ed25519 signature against
Janus's JWKS (same cached discovery/JWKS as login, fetched via
`JANUS_INTERNAL_URL` when set, refetched once on an unknown
`kid`), checks issuer, audience (this client), expiry, and the
`http://schemas.openid.net/event/backchannel-logout` event, and
rejects any token carrying a `nonce` (that would be an ID token
being replayed). It then deletes the local sessions minted
under that `sid` — for that `sub` too, when both are present —
or, for a `sub`-only token, every local session that user has
here. Success is `200` with `Cache-Control: no-store` (also
when nothing matched); an invalid token is `400` and deletes
nothing; in standalone mode the endpoint is `404`. The endpoint
is CSRF-exempt by design: Janus calls it with no cookie, and the
token signature is the credential. Sessions minted before
migration 020 (or by a Janus that sends no `sid`) have no
central-session link, so only a `sub`-only token reaches them —
they age out within the 7-day session TTL either way. A tab
left open across a central logout re-checks `/api/me` when it
regains focus (throttled), so the user chip drops to Log in and
Settings hides instead of the tab looking signed in forever.

Port: compose defaults to `WEB_PORT 8080`, which is free alongside
Bandscope (8082) and Janus (8085) on the fleet host, but the real
number is the operator's pick — `PUBLIC_URL` and the Janus
redirect URI must match it exactly.

`JANUS_ISSUER_URL` is the public issuer — exactly Janus's
`ISSUER_URL`, as browsers see it. Periodic Lab's api also calls
Janus server-to-server (discovery, token exchange, JWKS). If the
public issuer is not reachable from inside the api container —
the usual local case, where the issuer is
`http://localhost:8085` but `localhost` inside the container is
the container itself — set `JANUS_INTERNAL_URL` to a base that is
reachable, e.g. `http://host.docker.internal:8085` when Janus is
published on the host (compose pins its network to
`172.22.0.0/24` and maps that name to the gateway `172.22.0.1`,
the same shape Janus and Bandscope use — `host-gateway` is the
docker0 address and unreachable from a compose bridge). Discovery
is fetched via the internal base and must still name the public
issuer; token/JWKS endpoints are rewritten onto the internal
base, while authorize, logout, and user-chip links stay public.
If login says "Cannot reach Janus", the detail beside it names
the failing call — check the internal URL from inside the
container and any host firewall rules for the docker bridge (the
pinned subnet exists so a rule can accept tcp 8085 from
`172.22.0.0/24` specifically, rather than opening Janus to every
bridge).

Identity items in the user chip (Profile, API keys, Sessions)
deep-link to Janus — Janus owns identity, Periodic Lab never
duplicates the profile screen.

## API
| Endpoint | Returns |
|---|---|
| `GET /api/elements[?category=&block=]` | all elements |
| `GET /api/elements/{Z\|symbol}` | one element |
| `GET /api/elements/{Z\|symbol}/crystals` | CIF structures (source, space group) |
| `GET /api/elements/{Z\|symbol}/spectrum` | emission lines (wavelength nm, intensity) |
| `GET /api/elements/{Z\|symbol}/isotopes` | natural isotopes (mass number, atomic mass, abundance, stability, half-life, decay) |
| `GET /api/molecules[?q=&family=&tag=&element=]` | molecules; `q` matches name, formula or SMILES; `element` is a symbol such as `Ga`; filters combine; `source` is `seed` (name only), `snapshot` (bundled snapshot) or `pubchem` (importer-enriched), and `seed_only: 1` marks name-only entries |
| `GET /api/molecules/facets` | family and tag counts for the filter chips |
| `GET /api/materials[?q=&family=&tag=&element=&ordering=]` | solid-state materials (no CIF in list); `seed_only: 1` marks entries not yet enriched by the importer |
| `GET /api/materials/facets` | family, tag and magnetic-ordering counts |
| `GET /api/materials/{id\|formula\|name}` | one material with its CIF, space group, density, DFT band gap, magnetic ordering and magnetization |
| `GET /api/molecules/{CID\|name}` | one molecule, including its 3D SDF |
| `GET /api/glossary` | glossary terms (slug, term, category, definition, see_also), seeded from `data/glossary.json` (+ overlay) |

## Pages
- `/` periodic table with search (type a name, symbol, number, group or state such as `iron`, `fe`, `26`, `halogen`, `gas`; Enter opens the best match, `/` focuses the box, Esc clears). A "Color by" picker recolours the table by family or any numeric property (default: CPK element colors), a temperature slider shows solid/liquid/gas at any temperature, and a year slider greys out elements not yet discovered. Abundance modes (Earth's crust, seawater, Solar System) colour it on a log scale, and each element page ranks its abundance in crust, ocean, Solar System and human body. `/element/{symbol}` element card (overview with description and photo, orbitals (Bohr model, filling diagram and draggable 3D orbital shapes built from the electron configuration), spectrum, crystal, and the materials and molecules containing the element; ←/→ keys step through elements)
- `/molecules` searchable molecule gallery with family/tag filter chips and grouping by family, `/molecules/{CID|name}` with 2D (SmilesDrawer), 3D (3Dmol.js) and details tabs
- `/materials` filterable crystal gallery, `/materials/{id}` with a 3D unit cell (1x1x1 or 2x2x2 supercell, per-element colors), properties, and links to each element
- `/molecules/draw` type a SMILES string and see its 2D structure live
- `/calculator` molar mass calculator: type a formula such as `H2SO4`, `Ca(OH)2` or `CuSO4·5H2O` for the molar mass, per-element percent by mass and a grams / moles / particles converter. The same breakdown is on each element (Overview, plus the weighted-average isotope sum on Isotopes), molecule and material page
- `/compare?a=Fe&b=Cu` two elements side by side: properties with scaled bars, plain-language takeaways and Bohr models; linked from the periodic table and each element page
- `/settings` data import/export: collections, dirty state, reload preview/apply, reset, export overlay/seed, glossary add, Database backend migration wizard (SQLite <-> PostgreSQL). Admin-only in Janus mode (see Authentication)
- `/glossary` searchable glossary (category chips, A–Z jump bar, `/glossary#band-gap` anchors). Edit `data/glossary.json` then Reload seed data in Settings (or `cargo run -- seed --only glossary`); dotted-underlined terms around the site link to it

## Data sources
- PubChem periodic table (element properties)
- Wikipedia (element descriptions, CC BY-SA 4.0) and Wikimedia Commons (element photos, each with its own credit and license); both are stored with attribution in `data/element_descriptions.json` and shown on the element page. Photos are served from local copies in `web/static/elements` (each file keeps its own license; see the credit under the photo)
- NIST Atomic Spectra Database (emission lines)
- Element abundance (crust, seawater, Solar System, human body): CRC Handbook, Kaye & Laby, Greenwood, Ahrens and Emsley values via Wikipedia's data pages. Regenerate `data/abundance.json` with `python3 scripts/gen_abundance.py`
- PubChem compounds (molecules, SMILES, 3D conformers). `data/molecules_snapshot.json` is a bundled snapshot of the seed molecules' properties (CID, formula, SMILES, IUPAC name, molecular weight, InChIKey) retrieved from PubChem PUG REST — the file records its source and retrieval date, and `cargo run -- fetch molecules --seed` regenerates it. 3D models are bundled in `data/molecules_3d/<cid>.sdf`: PubChem conformers fetched by `cargo run -- fetch molecules --3d`, plus RDKit-computed geometries (from `tools/`) for compounds PubChem has no conformer for; `data/molecules_3d/index.csv` records per-file source (`pubchem`/`rdkit`) and retrieval date. What still needs network to refresh: emission spectra and Materials Project crystal structures (via `fetch`, above)
- Materials Project (element polymorphs and solid-state materials; band gaps are DFT values, which underestimate real gaps)
- Crystallography Open Database (crystal structures)
- `scripts/gen_crystals.py` regenerates the bundled prototype CIFs

## PostgreSQL / changing backend

SQLite is the starting point; PostgreSQL is the operator's own server
(there is deliberately no Postgres service in compose). To move:

1. Create the database/user on your Postgres, e.g. database `app_dev`,
   user `periodic_lab`. Least privilege: have a Postgres admin
   pre-create the dedicated schema owned by the app user
   (`CREATE SCHEMA periodic_lab AUTHORIZATION periodic_lab;`) — then
   the app user needs only CONNECT on the database plus ownership of
   its schema, nothing more. (If the schema is missing, the wizard
   can create it only when the app user also has CREATE on the
   database.)
2. Settings > **Database backend**: the form is prefilled for that shape
   (`host.docker.internal` reaches Postgres on the Docker host). **Test
   connect** first — errors are categorized (unreachable / auth /
   pg_hba / missing database…). Then **Migrate**: writes pause
   (maintenance 503, reads stay up), every durable table copies with
   ids preserved, row counts are verified, and a non-empty target is
   refused unless you tick wipe and type `WIPE`. The old database is
   untouched and remains the fallback.
3. The wizard shows the environment to set — it never writes `.env`
   itself (in Kubernetes that value is a Helm secret):

       DATABASE_URL=postgres://periodic_lab:…@host.docker.internal:5432/app_dev
       PERIODIC_LAB_DB_SCHEMA=periodic_lab

   Update `.env` / compose environment / Helm secret and restart.
   Seed and `*-user.csv` overlay files are untouched; **Reload seed
   data keeps working** on the new backend exactly as before.

CLI twin (stop the server first; the CLI cannot pause a running one):

    periodic-lab test-db    --to postgres://periodic_lab:…@host:5432/app_dev --schema periodic_lab
    periodic-lab migrate-db --to postgres://periodic_lab:…@host:5432/app_dev --schema periodic_lab [--wipe]

Migrations live in `migrations/sqlite/` (original files, checksums
unchanged) and `migrations/postgres/`, same versions, kept in
lockstep. Queries are written in the portable subset both engines
accept (`$n` placeholders, BIGINT/DOUBLE PRECISION/TEXT, `lower()`
matching, no bare `LIKE`). The SQLite→SQLite copy is covered by
tests; a real Postgres run is the operator's to verify.

## Tests
    cargo test                 # importer parsers (CIF, Materials Project, NIST)
    cd web && npm run check    # Svelte / TypeScript

## Roadmap
More spectrum views (absorption, ions), draw-a-molecule editor (JSME/Ketcher).

## 3D model tools (optional Python)

`tools/` is a separate [uv](https://docs.astral.sh/uv/) project; the app itself never needs Python.

- `cd tools && uv run smiles-to-3d "CCO" -o ethanol.sdf` converts any SMILES to an SDF/MOL/XYZ/PDB file, handy on its own.
- `uv run gen-models` stages computed 3D models in `data/molecules_3d/` for molecules PubChem has no conformer for;
  `cargo run -- seed --only models` loads them. `cargo run -- fetch molecules --3d` fetches PubChem
  conformers to the same directory (never overwriting existing files) and updates `index.csv`.

See [tools/README.md](tools/README.md).

## Docker

Two containers: `api` (the Rust service) and `web` (nginx serving the built SvelteKit app and proxying `/api` to `api`).
The frontend is a static single-page app, so there is no Node process at runtime.

```sh
docker compose up --build            # http://localhost:8080  (WEB_PORT=9000 to change)
./scripts/docker-seed.sh             # optional enrichment: fetch + seed (needs MP_API_KEY for materials)
```

- First start (empty DB volume) seeds everything from the bundled `data/` baked into the api image,
  so the app is fully browsable offline. Later boots do not reload files; use Settings > Reload
  seed data or `docker compose run --rm api seed`.
- The SQLite database lives in the `db` volume, so it survives rebuilds. For PostgreSQL set `DATABASE_URL` (+ `PERIODIC_LAB_DB_SCHEMA`) for `api` — compose passes both through from `.env`; see *PostgreSQL / changing backend* above. Keep the `db` volume either way: it is the fallback until you delete it.
- Data files are baked into the image, so edited seed/overlay files need a rebuild — or mount them
  live for the edit-reload workflow with a compose override: `volumes: ["./data:/app/data"]` on `api`
  (writable if you want Settings export / fetch to write files from inside the container; the
  overlay `-user.csv` files then persist on the host and stay gitignored).
- Any CLI verb works the same way: `docker compose run --rm api seed --check`.
