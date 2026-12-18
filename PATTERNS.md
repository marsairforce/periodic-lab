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
