# Periodic Lab

Rust (axum + tokio + sqlx) backend, SvelteKit frontend.

## Run
    cp .env.example .env        # DATABASE_URL, BIND_ADDR, credentials
    cargo run                   # migrates + seeds from data/pubchem_periodic_table.csv, serves :3000
    cargo run -- import f.csv   # upsert another PubChem periodic-table CSV
    cd web && npm install && npm run dev   # :5173, proxies /api to :3000

API: `GET /api/elements[?category=&block=]`, `GET /api/elements/{Z|symbol}`.

## Postgres
Set `DATABASE_URL=postgres://...` in `.env`; the sqlx `Any` driver and portable migrations are used, no code change.

## Roadmap
Bohr SVG (done, basic) → orbital diagrams → element photos/spectra → 3D crystal structures (three.js / 3Dmol.js).
