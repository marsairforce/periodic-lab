# Periodic Lab

Periodic table explorer: Rust (axum, tokio, sqlx) backend and a SvelteKit frontend with Bohr models,
orbital diagrams, emission spectra, molecules (2D/3D) and solid-state materials with 3D crystal structures (3Dmol.js). Dark theme by default.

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
| `BIND_ADDR` | API address, default `127.0.0.1:3000` |
| `MP_API_KEY` | Materials Project key, needed for `import-mp` |
| `COD_BASE_URL` | Optional COD mirror, default `https://www.crystallography.net/cod` |
| `CRYSTAL_DIR` | Directory of bundled `<Symbol>_<label>.cif` files, default `data/crystals` |

### 2. Start the API (runs migrations and seeds on first start)
    cargo run

On startup this migrates the database, seeds all 118 elements from the bundled PubChem CSV
(`data/pubchem_periodic_table.csv`) if the table is empty, and loads the bundled CIFs in `data/crystals/`
(simple prototype structures for 17 common metals and semiconductors). It also seeds the molecules and
materials pages from the bundled seed lists (`data/molecules.txt`, `data/materials.txt`), so a fresh
checkout is fully browsable offline. Molecules also load the bundled PubChem snapshot
(`data/molecules_snapshot.json`: real CID, formula, SMILES, IUPAC name, molecular weight, InChIKey for
every seed entry), so 2D structures, formula search and the element pages' "molecules containing X"
lists work with no network; only 3D conformers are left for the importers below. Material entries carry
name, family, tags, formula and the "what it's for" text, and are marked as seed entries until
`import-materials` enriches them with crystal structures. Seeding is idempotent, upgrades a
pre-snapshot database in place, and never overwrites enriched data.

### 3. Import richer data (one-time, each is re-runnable)
Run these in a separate terminal while the API is stopped or running (SQLite handles both for these short writes;
for a big `--all` run, stop the API first to avoid lock contention).

    # Emission spectra from NIST ASD: no key needed. 118 requests, a few minutes.
    cargo run -- import-spectra --all

    # Crystal structures from Materials Project: needs MP_API_KEY. Up to 5 polymorphs per element.
    cargo run -- import-mp --all

    # Element descriptions and photos. Already committed in data/element_descriptions.json and loaded on every
    # start (and by `cargo run -- import-descriptions`, offline). To refresh from Wikipedia (network):
    cargo run -- fetch-descriptions --all        # or: fetch-descriptions Fe Au
    # Hand-edit an entry in the JSON and add "locked": true to keep a refresh from overwriting it.
    # Element photos are bundled in web/static/elements (committed). To re-download or add missing ones
    # (network), then reload so the site uses the local copies:
    cargo run -- download-images --all           # or: download-images Fe Au
    cargo run -- import-descriptions             # falls back to the remote URL for any missing local file
    # Natural isotopes (NIST) are bundled in data/isotopes.csv and loaded at startup. To refresh (network):
    cargo run -- fetch-isotopes                  # rewrites data/isotopes.csv and loads it
    cargo run -- fetch-decay                     # PubChem: stable / half-life / decay modes into the same CSV
    cargo run -- import-uses                     # one-line "what it's for" text: data/molecule_uses.json, data/material_uses.json
    cargo run -- import-isotopes                 # offline: reload from the CSV
    # data/isotopes.csv is the curated layer: edit a row and set locked=true so fetch-decay won't overwrite it.

    # Molecules from PubChem (name, SMILES, 3D conformer): no key needed. The bundled snapshot already
    # provides CID/formula/SMILES offline; this enriches the seed entries with 3D conformers
    # (common molecules plus semiconductor-manufacturing and superconductor compounds).
    # Each line of data/molecules.txt is `name | family | tag, tag`; edit the file to add your own,
    # then regenerate the snapshot so new entries seed with structures too:
    cargo run -- export-molecule-snapshot   # PubChem -> data/molecules_snapshot.json (network, ~1 min)
    # Re-running is safe and also refreshes the labels.
    cargo run -- import-molecules --seed

    # Solid-state materials (GaAs, YBCO, Nb3Sn, ...) from Materials Project: needs MP_API_KEY.
    # Enriches the seed entries already loaded from data/materials.txt
    # (`formula | name | family | tags | optional mp-id`). Cells are standardized
    # to the conventional cell (moyo), e.g. GaAs becomes the familiar 8-atom cubic cell.
    cargo run -- import-materials --seed

    # Optional, second crystal source. COD's server is often slow or down; retries are built in.
    cargo run -- import-cod --all

Molecules can also be added one at a time by name or PubChem CID: `cargo run -- import-molecules "acetic acid" 2244`.
Ad-hoc imports have no family or tags and never erase existing labels; add a line to `data/molecules.txt` to classify them.

**Molecule taxonomy:** `family` is one chemical class per molecule (alkane, alcohol, amino acid, ...); `tags` are uses or roles (drug, solvent, fuel, ...). Both come from the seed file, lowercase, and drive the filter chips on `/molecules`.

You can also import specific elements: `cargo run -- import-spectra H Fe`, `cargo run -- import-mp Si C`,
or COD entries by id: `cargo run -- import-cod 9008536`. Materials: `cargo run -- import-materials GaAs Fe2O3` (the most stable polymorph of each formula).

Notes:
- Imports upsert, so re-running is safe; failures on one element are reported and skipped.
- Elements a source has no data for (e.g. superheavy elements) simply import 0 rows.
- To refresh the base element data from another PubChem CSV: `cargo run -- import path/to/file.csv`.

### 4. Start the frontend
    cd web
    npm install
    npm run dev          # http://localhost:5173, proxies /api to :3000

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
| `GET /api/glossary` | glossary terms (slug, term, category, definition, see_also), loaded from `data/glossary.json` at startup |

## Pages
- `/` periodic table with search (type a name, symbol, number, group or state such as `iron`, `fe`, `26`, `halogen`, `gas`; Enter opens the best match, `/` focuses the box, Esc clears). A "Color by" picker recolours the table by family or any numeric property (default: CPK element colors), a temperature slider shows solid/liquid/gas at any temperature, and a year slider greys out elements not yet discovered. Abundance modes (Earth's crust, seawater, Solar System) colour it on a log scale, and each element page ranks its abundance in crust, ocean, Solar System and human body. `/element/{symbol}` element card (overview with description and photo, orbitals (Bohr model, filling diagram and draggable 3D orbital shapes built from the electron configuration), spectrum, crystal, and the materials and molecules containing the element; ←/→ keys step through elements)
- `/molecules` searchable molecule gallery with family/tag filter chips and grouping by family, `/molecules/{CID|name}` with 2D (SmilesDrawer), 3D (3Dmol.js) and details tabs
- `/materials` filterable crystal gallery, `/materials/{id}` with a 3D unit cell (1x1x1 or 2x2x2 supercell, per-element colors), properties, and links to each element
- `/molecules/draw` type a SMILES string and see its 2D structure live
- `/calculator` molar mass calculator: type a formula such as `H2SO4`, `Ca(OH)2` or `CuSO4·5H2O` for the molar mass, per-element percent by mass and a grams / moles / particles converter. The same breakdown is on each element (Overview, plus the weighted-average isotope sum on Isotopes), molecule and material page
- `/compare?a=Fe&b=Cu` two elements side by side: properties with scaled bars, plain-language takeaways and Bohr models; linked from the periodic table and each element page
- `/glossary` searchable glossary (category chips, A–Z jump bar, `/glossary#band-gap` anchors). Edit `data/glossary.json` and restart; dotted-underlined terms around the site link to it

## Data sources
- PubChem periodic table (element properties)
- Wikipedia (element descriptions, CC BY-SA 4.0) and Wikimedia Commons (element photos, each with its own credit and license); both are stored with attribution in `data/element_descriptions.json` and shown on the element page. Photos are served from local copies in `web/static/elements` (each file keeps its own license; see the credit under the photo)
- NIST Atomic Spectra Database (emission lines)
- Element abundance (crust, seawater, Solar System, human body): CRC Handbook, Kaye & Laby, Greenwood, Ahrens and Emsley values via Wikipedia's data pages. Regenerate `data/abundance.json` with `python3 scripts/gen_abundance.py`
- PubChem compounds (molecules, SMILES, 3D conformers). `data/molecules_snapshot.json` is a bundled snapshot of the seed molecules' properties (CID, formula, SMILES, IUPAC name, molecular weight, InChIKey; no 3D SDFs) retrieved from PubChem PUG REST — the file records its source and retrieval date, and `cargo run -- export-molecule-snapshot` regenerates it. What still needs network: 3D conformers (`import-molecules --seed` / `fetch-3d`), emission spectra, and Materials Project crystal structures
- Materials Project (element polymorphs and solid-state materials; band gaps are DFT values, which underestimate real gaps)
- Crystallography Open Database (crystal structures)
- `scripts/gen_crystals.py` regenerates the bundled prototype CIFs

## PostgreSQL
Set `DATABASE_URL=postgres://...` in `.env`. The sqlx `Any` driver and portable migrations mean no code change.
(Only SQLite has been tested so far.)

## Tests
    cargo test                 # importer parsers (CIF, Materials Project, NIST)
    cd web && npm run check    # Svelte / TypeScript

## Roadmap
More spectrum views (absorption, ions), draw-a-molecule editor (JSME/Ketcher).

## 3D model tools (optional Python)

`tools/` is a separate [uv](https://docs.astral.sh/uv/) project; the app itself never needs Python.

- `cd tools && uv run smiles-to-3d "CCO" -o ethanol.sdf` converts any SMILES to an SDF/MOL/XYZ/PDB file, handy on its own.
- `uv run gen-models` stages computed 3D models in `data/molecules_3d/` for molecules PubChem has no conformer for;
  `cargo run -- import-models` loads them (also done at startup). `cargo run -- fetch-3d` first retries PubChem.

See [tools/README.md](tools/README.md).

## Docker

Two containers: `api` (the Rust service) and `web` (nginx serving the built SvelteKit app and proxying `/api` to `api`).
The frontend is a static single-page app, so there is no Node process at runtime.

```sh
docker compose up --build            # http://localhost:8080  (WEB_PORT=9000 to change)
./scripts/docker-seed.sh             # enrich seed entries: molecules, spectra, materials (needs MP_API_KEY in .env), missing 3D models
```

- The first start seeds elements, descriptions, isotopes, crystals, computed 3D models, and the molecules/materials
  seed entries (molecules with formula/SMILES from the bundled PubChem snapshot) from the bundled `data/`, so the app
  is fully browsable offline. `docker-seed.sh` then enriches those entries with 3D conformers from PubChem and
  crystal structures from Materials Project (and fetches spectra). It is safe to repeat.
- The SQLite database lives in the `db` volume, so it survives rebuilds. For PostgreSQL (untested) set `DATABASE_URL` for `api`.
- Any importer works the same way: `docker compose run --rm api import-spectra Fe Cu`.
