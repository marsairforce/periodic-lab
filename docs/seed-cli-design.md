# Periodic Lab — unified seed / fetch / dump CLI: design

Status: adopted and implemented on branch `feat/seed-fetch-dump-cli` (from
`fix/fresh-checkout-seeding` e6cd0be). Written 2026-12-18. The lifecycle
refinement in §0.1 supersedes any contrary startup-reconciliation text below.

## 0. The idea in one paragraph

Today there are 13 one-off subcommands plus a startup sequence, and they split
into two inconsistent families: some fetch from the network into a reviewable
data file and then load it (`fetch-descriptions`, `fetch-isotopes`,
`export-molecule-snapshot`), others fetch from the network straight into the
database, leaving nothing in git (`import-mp`, `import-cod`, `import-spectra`,
`import-molecules`, `import-materials`, `fetch-3d`). The unified CLI makes the
first family the only pattern, with three verbs:

- **`fetch <source>`** — network → bundled data files under `data/`. The only
  verb that needs the internet or API keys. Output is files you can diff in
  git before committing.
- **`seed`** — data files → database, all tables, one command, idempotent.
  Exactly the code path server startup already runs; the CLI form just makes
  it explicit (and adds `--check`).
- **`dump`** — database → data files, so edits made against a live DB can
  round-trip back into git in the same formats `seed` reads.

Clone → run → fully working app, offline. That is the whole point.

## 0.1 Adopted lifecycle (Travis, 2026-12-18) — supersedes contrary text below

The **database is the working store**; files are import/export artifacts moved
deliberately. No file writes on every edit, and **no seed reload on every
startup**. On first run with an empty database the app auto-loads seed +
overlay so a fresh checkout bootstraps. After that, synchronisation is
explicit, like git: Settings **Reload seed data** is the pull (merge with a
preview diff; destructive **Reset to seed data** is separate), **Export to
seed data** is the commit (choice of gitignored overlay `-user.csv` files or
writing into the seed files), a per-collection **dirty indicator** shows DB
edits not yet exported, and CLI **`apply-overlay`** flattens user overlays
back into seed files (tombstones become deletions) so improved data can be
re-exported and pushed to GitHub for others.

Overlay model: seed file in git plus optional gitignored `*-user.csv`,
merged by stable key, user layer wins — a union filesystem with
copy-on-write. Add → user layer only. Edit a seed row → seed untouched,
full-row override in the user file. Delete a seed row → tombstone row
(`_deleted=1`) in the user file; merge excludes it. Delete your own added
row → it simply leaves the user file. Keys are never recycled; renaming is
delete-plus-add.

## 1. Inventory: what exists today, and what it becomes

### 1.1 Subcommands (src/main.rs dispatch)

| Current command | Reads | Writes | Network? | Key? | Becomes |
|---|---|---|---|---|---|
| `import <file.csv>` | a PubChem periodic-table CSV path | `elements` (upsert, one tx) | no | no | `seed --only elements --from <file>` (rare; see §2.4) |
| `import-cod <Sym\|id>…\|--all` | COD (crystallography.net) | `crystal_structures` directly | yes | no | `fetch crystals --source cod …` → CIF files + index; then `seed` |
| `import-mp <Sym>…\|--all` | Materials Project | `crystal_structures` directly | yes | `MP_API_KEY` | `fetch crystals --source mp …` → CIF files + index |
| `import-spectra <Sym>…\|--all` | NIST ASD | `spectral_lines` (delete+insert per element, tx) | yes | no | `fetch spectra …` → `data/spectral_lines.csv` |
| `import-molecules --seed\|<name\|CID>…` | PubChem + `data/molecules.txt` labels | `molecules` directly (incl. 3D SDF) | yes | no | `fetch molecules …` → snapshot JSON + `data/molecules_3d/<cid>.sdf` |
| `export-molecule-snapshot [path]` | PubChem + `data/molecules.txt` | `data/molecules_snapshot.json` | yes | no | `fetch molecules` (this *is* the new pattern already) |
| `fetch-3d` | PubChem, for DB rows lacking a conformer | `molecules.sdf_3d` directly | yes | no | `fetch molecules --3d-only` → SDF files; needs DB read to know what's missing (see §2.3) |
| `import-materials --seed\|<formula>…` | Materials Project + `data/materials.txt` labels | `materials` directly (incl. CIF) | yes | `MP_API_KEY` | `fetch materials …` → `data/materials_snapshot.json` + CIF files |
| `fetch-descriptions --all\|<Sym>…` | Wikipedia | `data/element_descriptions.json` (locked entries kept) | yes | no | `fetch descriptions …` (unchanged behaviour) |
| `download-images --all\|<Sym>…` | Wikimedia | `web/static/elements/<Sym>.<ext>` + `image_file` in descriptions JSON | yes | no | `fetch images …` |
| `fetch-isotopes` | NIST compositions | `data/isotopes.csv`, then loads DB | yes | no | `fetch isotopes` (file only; drop the auto-load, or keep `--seed` flag — §2.3) |
| `fetch-decay` | PubChem (per element in DB) | decay columns in `data/isotopes.csv`, then loads DB | yes | no | `fetch decay` (file only) |
| `import-isotopes` | `data/isotopes.csv` | `isotopes` upsert | no | no | `seed --only isotopes` |
| `import-descriptions` | `data/element_descriptions.json` | `elements` summary/image columns | no | no | `seed --only descriptions` |
| `import-uses` | `data/{molecule,material}_uses.json` | `uses` column on both tables | no | no | `seed --only uses` |
| `import-models` | `data/molecules_3d/<cid>.sdf` | `molecules.sdf_3d` (never overwrites PubChem) | no | no | `seed --only models` |

(That's the 13 from the conversation plus `import`, `fetch-3d`, and the new
`export-molecule-snapshot` — 16 dispatch arms in total.)

### 1.2 Startup loaders (the `_ =>` arm in main.rs, i.e. plain `cargo run`)

In order: migrations (`db::connect`) → `import::seed_if_empty` (elements from
the compile-time-embedded PubChem CSV, only if table empty) →
descriptions → isotopes → `seed::seed_molecules` (seed list + snapshot) →
`seed::seed_materials` → models (SDF dir) → uses → abundance → glossary
(delete-all + insert) → crystals (`data/crystals/*.cif`, `CRYSTAL_DIR`).

This sequence *is* `seed`. The CLI work is mostly: extract it into one
function with a report, call it from both startup and the `seed` verb, and
close the gaps where network data currently bypasses files entirely
(spectra, MP/COD crystals, material CIFs, PubChem 3D conformers — none of
those exist as bundled files today, so a fresh checkout has no spectra and
only the 17 generated prototype crystals).

### 1.3 Tables (migrations 001–017)

`elements` (PK atomic_number; enriched in place by descriptions + abundance),
`crystal_structures` (PK symbol+label; `source`, `space_group`),
`spectral_lines` (PK symbol+wavelength_nm), `molecules` (PK cid; family/tags/
uses/model_source/source), `materials` (PK id; family/tags/uses, magnetism),
`isotopes` (PK atomic_number+mass_number), `glossary` (PK slug).
No foreign keys anywhere — relationships are by symbol/name convention. That
simplifies seed ordering (§4.5) but means referential sanity is the loaders'
job, as it is today.

## 2. Proposed CLI surface

```
periodic-lab                      # serve (migrations; seed only on first run/empty DB; HTTP)
periodic-lab seed [--only <table>]... [--check] [--prune]
periodic-lab fetch <source> [source args...]
periodic-lab dump [--only <table>]... [--out <dir>] [--overlay|--seed]
periodic-lab apply-overlay [--only <table>]... [--data-dir <dir>]
periodic-lab help [seed|fetch|dump]
```

### 2.1 `seed`

- `--only <table>` repeatable; table names are the seed units, which are
  mostly tables but not exactly: `elements`, `descriptions`, `isotopes`,
  `abundance`, `glossary`, `molecules`, `materials`, `models`, `uses`,
  `crystals`, `spectra`. (Descriptions/abundance/uses write columns on
  `elements`/`molecules`/`materials`, so they are separate units with an
  ordering dependency, §4.5.)
- `--check`: dry run. Parse every file, compute what would change, print a
  per-table report (`inserted / updated / unchanged / would-prune / errors`),
  write nothing, exit non-zero if any file is malformed or any change is
  pending. This is the CI-friendly form: "is the committed data valid and
  does the DB match it?"
- `--prune`: opt-in deletion of DB rows that seed owns but the files no
  longer contain (§4.3). Off by default; startup never prunes.
- Output: one line per unit, same spirit as today's startup prints, e.g.
  `molecules: 194 rows (3 inserted, 0 updated, 191 unchanged)`.
- Exit code non-zero on any unit error; units are independent — one bad file
  doesn't block the rest, but the failure is loud (today a missing file is
  silently OK; keep that for missing, not for malformed).

### 2.2 `fetch <source>`

Sources: `molecules`, `materials`, `crystals`, `spectra`, `descriptions`,
`images`, `isotopes`, `decay`. Each keeps its current argument shape
(`--all`, symbols, formulas, `--seed` where meaningful) — only the
destination changes: files, never the DB. Common rules:

- Writes are **merge-into-existing-file**, never blind overwrite: locked
  entries survive (descriptions, isotopes today; generalize, §4.4), entries
  not in the fetch scope survive, provenance header (source, retrieved date,
  regenerate command) is updated — the snapshot JSON already does this.
- Partial failure is reported per item and the file is still written with
  what succeeded (today's importer behaviour; PubChem 429/503 retry and
  250 ms pacing stay).
- `fetch` never touches the database except reading it where the source
  genuinely needs current state (`fetch molecules --3d-only` = old `fetch-3d`
  needs to know which CIDs lack conformers; `fetch decay` iterates elements
  present). Reading is fine; writing is not.
- After a fetch, print the next step: `run 'periodic-lab seed' (or restart)
  to load; review with 'git diff data/'`.

### 2.3 Two judgement calls inside `fetch`

- `fetch-isotopes`/`fetch-decay` currently load the DB after writing the
  CSV. Under the new model they shouldn't — but it's convenient. Recommend:
  drop the auto-load, print the hint. One verb, one direction, no magic.
  (Open question Q3 if Travis disagrees.)
- Ad-hoc molecule/material adds (`import-molecules "acetic acid"`,
  `import-materials GaAs`) become `fetch molecules "acetic acid"` — which
  appends to the snapshot but, without a line in `molecules.txt`, the entry
  won't seed (seed list is the curated layer). Recommend: fetch with explicit
  names also appends a stub line to the seed list (name only, no family/tags)
  and says so, so the add actually sticks. (Q4.)

### 2.4 Backwards compatibility

Recommend **aliases with a deprecation note for one release cycle, then
removal** — not a hard break, not permanent aliases.

- Rationale: the only consumers are Travis, the README, and
  `scripts/docker-seed.sh`. A hard break is honestly affordable… but the
  alias table is ~15 lines in the dispatch match, and it converts "command
  not found, go read the README" into a working command that teaches the new
  name: `note: 'import-molecules --seed' is now 'fetch molecules --seed' +
  'seed'; running the fetch half`. Wait — that changes semantics (old command
  loaded the DB; fetch doesn't). An alias that silently does less is worse
  than a break. So: aliases for the pure renames (`import-isotopes` →
  `seed --only isotopes`, `fetch-descriptions` → `fetch descriptions`, etc.)
  run the new verb and print the note; aliases for the semantic changes
  (`import-molecules`, `import-materials`, `import-mp`, `import-cod`,
  `import-spectra`, `fetch-3d`) run fetch **then** seed for that unit, i.e.
  reproduce the old end state, and print both new commands. That is honest:
  same result, new spelling shown.
- `docker-seed.sh` gets rewritten in the same commit to the new verbs
  (`fetch molecules --seed`, `fetch spectra --all`, `fetch materials --seed`
  if key, then one `seed`) — it is in-repo, no reason to leave it on aliases.
- README setup section rewritten around the three verbs; old names appear
  once in a "renamed commands" note, removed when aliases are.
- Removal trigger: next time Travis feels like it; put a `// TODO remove
  aliases after 2027-01` style comment with a date so it doesn't become
  permanent by inertia.

`import <file.csv>` (elements from an arbitrary PubChem CSV) folds into
`seed --only elements --from <file>`; without `--from`, elements seed from
the bundled CSV — and note today's `seed_if_empty` only seeds elements when
the table is empty, so editing the bundled CSV and restarting does *not*
update elements today. Under unified seed, elements upsert like everything
else (the upsert SQL already exists in `import_reader`); `--check` then also
catches element drift. That is a behaviour change worth naming (Q5).

## 3. Data file layout

Principle: **CSV where the data is flat rows a human might edit or diff;
JSON where nesting or long text is real; native formats (CIF, SDF, images)
stay native, indexed by a CSV/JSON manifest.** Travis's ReliableText
single-file idea is deliberately not adopted here: per-table files diff
better, open in a spreadsheet, and match how the repo already grew.

| Unit | File(s) | Format decision |
|---|---|---|
| elements | `data/pubchem_periodic_table.csv` | stays CSV (already is; PubChem's own format). Note it is `include_str!`-embedded at compile time — for edit-and-restart to work it should be read from disk like everything else, with the embedded copy as fallback when the file is absent (Docker). Recommend disk-first. |
| descriptions | `data/element_descriptions.json` | stays JSON: multi-paragraph text, licence/credit fields, `locked`. CSV would be miserable. |
| abundance | `data/abundance.json` | **convert to `data/abundance.csv`** (`symbol,crust_ppm,ocean_mg_l,solar_ppma,human_ppm`): flat numeric rows, generated by `scripts/gen_abundance.py` — update the script to emit CSV, keep provenance as a `#` comment header or in the manifest. |
| isotopes | `data/isotopes.csv` | stays CSV (already the model citizen, incl. `locked`). |
| glossary | `data/glossary.json` | stays JSON: definitions are prose, `see_also` is a list. Could be CSV with quoted text, but hand-editing prose in JSON is already working. |
| molecules (curated) | `data/molecules.txt` | **convert to `data/molecules.csv`** (`name,family,tags`): the pipe format is a CSV wearing a costume; real CSV is more consumable (spreadsheet, `csv` crate already a dependency) and tags stay comma-joined inside a quoted field, or semicolon-joined to avoid quoting — recommend `;` between tags in CSV to keep rows readable unquoted. Comments: CSV has no comments; keep a header row and lose the `#` notes, or support leading `#` lines in the parser (the `csv` crate has `comment()`). Recommend parser-supported `#` comments — Travis's seed files carry useful notes. |
| molecules (snapshot) | `data/molecules_snapshot.json` | stays JSON (provenance header + nested optionals; generated, not hand-edited). |
| molecule models | `data/molecules_3d/<cid>.sdf` | stays native SDF per CID. Add nothing; filename is the key. Note: PubChem conformers fetched by `fetch molecules` land here too, so the dir mixes `rdkit`-generated and `pubchem` models — provenance then needs recording: a small `data/molecules_3d/index.csv` (`cid,model_source`) written by fetch/dump, read by seed. Today `model_source` only exists in the DB. |
| materials (curated) | `data/materials.txt` | **convert to `data/materials.csv`** (`formula,name,family,tags,mp_id`), same reasoning as molecules. |
| materials (snapshot) | *new* `data/materials_snapshot.json` + `data/materials_cif/<id>.cif` | JSON for the flat properties (density, band gap, magnetism…; generated, provenance header) + native CIF per material id, mirroring molecules. This is the biggest new file set: today material CIFs exist only in the DB. |
| uses | `data/{molecule,material}_uses.json` | **convert to CSV** (`name,uses`): flat name→one-line-text; CSV diffs better and the `_comment` key hack goes away (use `#` comment support). Prose with commas will be quoted — acceptable; if Travis hates quoted CSV prose, JSON stays. (Q6, low stakes.) |
| crystals | `data/crystals/<Symbol>_<label>.cif` | stays native CIF. But MP/COD-fetched structures need labels/source/space-group recorded: add `data/crystals/index.csv` (`symbol,label,source,space_group,file`) as the manifest seed reads, instead of today's filename-parsing + hardcoded `source='generated'`. Generated prototypes get index rows too. |
| spectra | *new* `data/spectral_lines.csv` (`symbol,wavelength_nm,intensity`) | CSV, obviously: ~thousands of flat numeric rows, currently DB-only. Sorted by symbol then wavelength for stable diffs. |
| images | `web/static/elements/<Sym>.<ext>` | stays native, referenced from descriptions JSON. Not under `data/` because SvelteKit serves them; fetch writes there, seed only reads existence (already how `served_image` works). |

### 3.1 Manifest

Recommend a small `data/manifest.toml` (or a table in the README — decide by
whether code reads it). If code reads it, it becomes the single registry the
seed CLI iterates:

```toml
[[unit]]
name = "isotopes"
table = "isotopes"
file = "data/isotopes.csv"
format = "csv"
key = ["atomic_number", "mass_number"]
source = "NIST compositions + PubChem decay"
fetch = "fetch isotopes / fetch decay"
```

Honest assessment: a manifest the code interprets is one step toward the
magic Travis dislikes (Django's lego bricks are, at heart, declarative
registries). The alternative — a hardcoded ordered list of units in
`src/seed/mod.rs`, each a small explicit function — is more code but every
behaviour is greppable Rust. Recommend: **hardcoded unit list in code**,
manifest only as documentation (a table in README generated by hand). If the
unit count grows past ~15, revisit. (Q1.)

## 4. Seed semantics

### 4.1 Idempotency keys (the reconciliation identity per unit)

| Unit | Key | On conflict |
|---|---|---|
| elements | `atomic_number` | upsert all CSV columns (never touches summary/abundance columns — different units own different columns) |
| descriptions | `atomic_number` | overwrite summary/image columns from file (file is truth) |
| abundance | `symbol` | overwrite 4 columns |
| isotopes | `(atomic_number, mass_number)` | upsert |
| glossary | `slug` (derived from term) | full replace today (delete-all+insert); keep, it's a pure file-owned table |
| molecules | name (case-insensitive) for curation; `cid` for snapshot identity | the existing seed/snapshot/pubchem state machine in `seed.rs` — unchanged, it's the best-designed part |
| materials | name (case-insensitive); `id` once enriched | existing seed/absorb logic — unchanged |
| models | `cid` (filename) | fill only if empty or same-source (today's rule: PubChem conformer never overwritten by RDKit) |
| uses | name (case-insensitive) | overwrite `uses` where row exists; unmatched names reported, not fatal |
| crystals | `(symbol, label)` | upsert CIF + source + space group from index |
| spectra | `(symbol, wavelength_nm)` | per-element replace from CSV (file is truth for that element's lines) |

Column ownership is the general rule that makes this safe: **each unit owns
specific columns; seed never writes a column it doesn't own.** Elements CSV
doesn't touch `summary`; descriptions don't touch `atomic_mass`; molecule
curation (family/tags) doesn't touch `sdf_3d`. Most of today's loaders
already obey this; the design just names it.

### 4.2 Never-overwrite-enriched vs refresh-labels

Keep the existing two-tier rule, generalized:

- **Curated fields** (family, tags, uses, glossary definitions, descriptions
  text): file wins, refreshed every seed. Editing the file + restart is the
  workflow Travis asked for.
- **Enriched fields** (structures, spectra, CIFs, conformers): seed fills
  from snapshot files but never downgrades — a `pubchem`-source molecule row
  is not overwritten by the snapshot; an RDKit model doesn't replace a
  PubChem conformer. The `source` column (molecules, materials, crystals)
  is the tier marker; spectra/isotopes have no tiers, file is simply truth.

### 4.3 Additive-only vs prune

Default: **additive-only** (today's behaviour everywhere except glossary and
per-element spectra). Deleting a line from `molecules.csv` does not delete
the row — a truncated file can't wipe data. `--prune` (CLI only, never
startup) deletes rows that are seed-owned (`source='seed'`, or glossary/
spectra-style file-owned tables) and absent from the files, after printing
exactly what it will delete; enriched rows are never pruned. `--check`
reports would-prune counts so drift is visible without acting on it.

### 4.4 Locked rows, generalized

Today `locked` exists in two files with the same meaning: *fetch must not
overwrite this hand-edited entry* (descriptions JSON, isotopes CSV).
Generalize as a fetch-side rule, not a seed-side one: any fetch that merges
into an existing file preserves entries marked locked, and every fetchable
file format gets a way to say it (JSON field, CSV `locked` column).
Seed ignores `locked` — the file, locked entries included, is what loads.
New files that need it: materials snapshot (hand-pinned phase choice is
already `mp_id` in the curated CSV — that's the lock), molecule snapshot
(a hand-corrected SMILES should survive `fetch molecules`; add optional
`locked` per entry). Spectra/crystals: no lock concept needed; you re-fetch
a symbol explicitly or not at all.

### 4.5 Ordering and transactions

Order (dependencies are by convention, not FK): elements → descriptions,
abundance, isotopes, crystals, spectra (all keyed by symbol/Z) → molecules,
materials → models, uses (need molecule/material rows to exist). This is
today's startup order with spectra added; keep it, name it in one place.

Transactions: one transaction **per unit**, not one for all of seed. A bad
glossary file shouldn't roll back 118 elements; per-unit tx + loud report +
non-zero exit is the honest failure mode. (Today: elements import is
transactional, most others are statement-by-statement — unify to per-unit.)
SQLite and Postgres both handle this via sqlx `AnyPool` as today; keep SQL
in the portable subset migrations already use (`$1` placeholders,
`ON CONFLICT`, BIGINT/DOUBLE/TEXT).

### 4.6 `--check` report

Per unit: `file rows / inserts / updates / unchanged / would-prune /
unmatched / errors`, with `--check` also validating parse-ability of every
file (including CIF/SDF presence for index rows) without a DB write. Diff
detail beyond counts (which rows) behind `-v`. Exit non-zero on parse error
or pending change — usable as a pre-commit/CI gate: "committed data loads
cleanly into an empty DB" is exactly the bootstrap promise, testable.

## 5. Dump semantics

- **What dumps:** every seed unit, to its seed file format, so
  `dump → wipe DB → seed` reproduces the DB (the round-trip test, §7).
  Periodic Lab is all reference data — there is no user data to protect or
  exclude. (Contrast Bandscope: allocations/receivers are reference data and
  would dump; the logbook is user data and must never be dumped into git —
  it gets CSV/ADIF export instead. Same CLI shape, opposite default. Worth
  keeping the verb consistent across both apps with that one documented
  difference.)
- **What dump must never overwrite:** the *curated* layer. `dump` writes
  generated/snapshot files (`molecules_snapshot.json`, `spectral_lines.csv`,
  CIF dirs, indexes) and column-owned CSVs (abundance, isotopes). It does
  **not** rewrite `molecules.csv`/`materials.csv` family/tags from the DB by
  default — those files are hand-curated input, and DB labels may have been
  absorbed/merged (duplicate MgO lines) in ways that shouldn't silently
  rewrite Travis's file. `--only molecules --curated` could opt in later if
  wanted. Similarly descriptions JSON: dump may write it (it's
  fetch-generated), but must preserve `locked` entries verbatim from the
  existing file — dump reads the current file first, like fetch does.
- **Stable ordering for clean diffs:** sort every output by its key
  (Z, slug, name, symbol+wavelength); fixed float formatting (Rust `{}` on
  f64 is shortest-round-trip, which is stable); LF line endings; trailing
  newline; JSON pretty-printed with sorted keys where the struct allows.
  A dump of an unchanged DB must produce a zero git diff — that is a test.
- **`--out <dir>`** writes to an alternate tree (default `data/`) so Travis
  can dump-and-diff without touching the working files:
  `dump --out /tmp/dump && diff -r data /tmp/dump`.
- Dump never deletes files; stale CIF/SDF files absent from the DB are
  reported, removal is manual (same additive caution as seed).

## 6. Startup and Docker integration

- Server boot = migrations + `seed` (all units, no prune, no check) + serve.
  One code path: `seed::run(pool, &SeedOptions::startup())`. Startup stays
  forgiving about *missing* files (partial data dir still boots) but a
  *malformed* file should fail the boot loudly rather than serve half-seeded
  — today most loaders error-propagate already; keep that.
- Docker: `data/` is baked into the api image (`COPY data ./data`), DB in a
  volume. So in Docker, edit-file-restart does **not** apply — new data
  means rebuild image, seed reconciles into the existing volume DB on boot.
  That's fine and arguably correct for deployment. For the live-edit
  workflow in Docker, document the optional compose override:
  `volumes: ["./data:/app/data:ro"]` on the api service (read-only; fetch
  inside the container then can't write — fetch on the host, seed in the
  container). Recommend documenting, not defaulting. (Q2.)
- `docker-seed.sh` shrinks to: `fetch` the network sources into the
  container's data dir… wait, that writes into the container filesystem,
  lost on rebuild, and the DB volume keeps the seeded result — which is
  exactly today's behaviour and acceptable for "enrich my Docker instance."
  But under the new model the *better* Docker story is: fetch on the host
  (files land in git), rebuild image (files baked in), boot seeds. The
  script becomes a convenience for people who don't want to rebuild; keep
  it, rewritten to new verbs, with a comment saying so.
- Elements CSV embedded-vs-disk (§3): in Docker the file exists at
  `/app/data/...`, so disk-first works there too; embedded copy is only a
  fallback for running the bare binary elsewhere.

## 7. Implementation plan

Branch: `feat/seed-fetch-dump-cli`, off `main` after
`fix/fresh-checkout-seeding` (with snapshot) merges. Each phase is a
separate commit, independently verifiable, app working after each.

1. **Extract seed.** `src/seed/` module (see §8): move startup sequence
   into `seed::run(pool, opts) -> SeedReport`; startup calls it; add
   `seed` verb with `--only`. No behaviour change. *Verify:* fresh-DB boot
   counts identical to before; `seed` on existing DB reports all unchanged;
   cargo test green.
2. **`--check` + report.** Dry-run diff counts per unit; exit codes.
   *Verify:* `--check` on fresh DB lists pending inserts, writes nothing
   (DB file unchanged); on seeded DB exits 0.
3. **CSV conversions.** `molecules.txt`→`molecules.csv`,
   `materials.txt`→`materials.csv`, `abundance.json`→`abundance.csv`,
   uses JSON→CSV (if Q6 yes); parsers accept `#` comments; update
   `gen_abundance.py`; delete old files in same commit. *Verify:* seed
   counts unchanged; git diff of data files reviewed by Travis.
4. **Fetch writes files: spectra + crystals.** `fetch spectra` →
   `spectral_lines.csv` + seed unit; `fetch crystals --source mp|cod` →
   CIF files + `crystals/index.csv` + seed reads index. *Verify:* fetch one
   element, diff file, wipe DB, seed, API returns spectra/crystals offline.
5. **Fetch writes files: molecules + materials.** `fetch molecules` =
   snapshot + SDF conformers to `molecules_3d/` + index; `fetch materials`
   = snapshot JSON + CIF dir; seed units consume them; `fetch-3d` folds in
   as `--3d-only`. This is the phase that makes a fresh checkout contain
   *everything* — after it, `docker-seed.sh` is optional. *Verify:*
   round-trip below; fresh clone boot has 3D models + material CIFs with
   no network and no API key.
6. **Dump.** All units, `--only`, `--out`, stable ordering, curated-layer
   protection. *Verify:* dump of unchanged DB → zero git diff;
   dump → wipe → seed → dump → zero diff.
7. **Aliases + docs.** Old-name aliases with deprecation notes (§2.4),
   README rewrite around three verbs, `docker-seed.sh` rewrite.
   *Verify:* each old command still produces its old end state.

Tests to add: per-unit seed idempotency (seed twice, counts stable — extend
existing `seed.rs` tests); `--check` writes nothing; dump→seed round-trip
on in-memory DB with fixture data dir; CSV parsers (comments, quoted tags,
locked column); alias dispatch mapping; fetch merge-preserves-locked (pure
function on file contents, no network in tests).

Risks: (a) file-format churn in phase 3 touches Travis's hand-edited files —
mitigate by converting mechanically and letting him review the diff;
(b) materials/molecule snapshot file sizes (166 CIFs + 194 SDFs in git —
check total size in phase 5; SDF/CIF are text and diffable, likely fine,
but say the number out loud before committing); (c) sqlx `AnyPool`
transaction-per-unit with the existing loaders' signatures — some take
`&AnyPool`, need `&mut Transaction` threading; mechanical but touches many
functions; (d) Postgres remains untested — keep SQL portable as today, don't
claim more.

### Open questions for Travis (with recommendations)

- **Q1. Manifest file vs hardcoded unit list?** Recommend hardcoded in
  Rust (§3.1) — greppable, no declarative magic.
- **Q2. Docker live-edit volume mount: document or default?** Recommend
  document-only; baked data is the deployment story.
- **Q3. `fetch isotopes/decay` auto-load after writing?** Recommend no —
  one verb, one direction, print the hint.
- **Q4. Ad-hoc `fetch molecules "acetic acid"` also appends to curated
  CSV?** Recommend yes, stub line, announced — otherwise the add evaporates.
- **Q5. Elements upsert on every seed (vs seed-if-empty today)?**
  Recommend yes — file is truth, `--check` catches drift; but it means a
  hand-tweaked DB element row gets overwritten on restart. Column ownership
  limits the blast radius.
- **Q6. Uses JSON → CSV despite quoted prose?** Recommend yes for diff
  quality; genuinely low stakes either way.
- **Q7. Alias lifetime?** Recommend aliases until a dated TODO (e.g.
  2027-01), then delete. Or hard-break now since only Travis consumes
  this — his call, both defensible.

## 8. Rust-learning note: parsing and module layout

**Hand-rolled `match` vs clap.** The current dispatch is a hand-rolled
`match` on `args.first()` in main.rs, and it is honestly fine at 16 arms —
but the new surface has nested verbs, repeatable `--only`, flags in any
position, and `help` text. Hand-rolling that well is a few hundred lines of
fiddly parsing Travis would have to maintain; hand-rolling it badly is how
`--only` silently eats the next flag. clap (derive API) is the ecosystem
standard: you declare a struct/enum with attributes, clap generates parsing,
help, and error messages. Is that Django-style magic? It's declarative, but
it's *local* magic — the struct is right there, the generated behaviour is
documented and boring, and it doesn't reach into your data layer. The cost
is a dependency (clap + clap_derive, compile time) in a Cargo.toml that is
currently admirably short.

Recommendation: **clap derive**, because CLI parsing is exactly the kind of
solved problem where a library beats hand-rolled code, and the enum it
produces (`enum Command { Seed(SeedArgs), Fetch(FetchArgs), Dump(DumpArgs) }`)
is itself a nice Rust lesson — the compiler then forces every verb to be
handled, which the stringly-typed match does not. If Travis prefers zero
new dependencies on principle, the fallback is a small hand-rolled parser
module with tests; the design above doesn't depend on clap. (Q8, his call —
it's his learning project.)

**Module layout.** `src/seed.rs` is already 516 lines and growing; the CLI
work splits it by responsibility, not by table:

```
src/
  main.rs          -- dispatch only: parse, connect, match verb
  cli.rs           -- clap structs / hand-rolled parser + help text
  seed/
    mod.rs         -- unit registry (ordered list), run(), SeedReport, --check
    molecules.rs   -- today's seed.rs molecule logic
    materials.rs   -- today's seed.rs material logic
    units.rs       -- thin wrappers: elements/descriptions/isotopes/... loaders
  fetch.rs         -- network sources, merge-into-file helpers, locked handling
  dump.rs          -- DB -> files, stable ordering
  sources.rs       -- shrinks to: API clients + response parsers (no DB writes)
```

The load-bearing move is `sources.rs` losing its DB writes: fetch parses
network responses into the same structs seed reads from files, so there is
one representation of "a molecule row" whether it came from PubChem or from
disk. Everything else is rearrangement.
