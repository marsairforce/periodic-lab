mod abundance;
mod api;
mod db;
mod descriptions;
mod glossary;
mod import;
mod isotopes;
mod models;
mod seed;
mod sources;
mod uses;

use std::env;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let url = env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://periodic-lab.db?mode=rwc".into());
    let pool = db::connect(&url).await?;

    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        // periodic-lab import <path.csv>  — upsert a PubChem periodic-table CSV
        Some("import") => {
            let path = args.get(1).ok_or_else(|| anyhow::anyhow!("usage: import <file.csv>"))?;
            let n = import::import_reader(&pool, std::fs::File::open(path)?).await?;
            println!("imported {n} elements");
        }
        // periodic-lab import-cod <Symbol|COD id>... | --all   e.g. `import-cod Fe Cu 9008536`
        Some("import-cod") => {
            let n = run_sources(&pool, &args[1..], |p, a| Box::pin(sources::import_cod(p, a, 5))).await?;
            println!("imported {n} structures from COD");
        }
        // periodic-lab import-mp <Symbol>... | --all           needs MP_API_KEY in .env
        Some("import-mp") => {
            let n = run_sources(&pool, &args[1..], |p, a| Box::pin(sources::import_mp(p, a, 5))).await?;
            println!("imported {n} structures from Materials Project");
        }
        // periodic-lab import-spectra <Symbol>... | --all   NIST ASD emission lines (visible range)
        Some("import-spectra") => {
            let n = run_sources(&pool, &args[1..], |p, a| Box::pin(sources::import_spectra(p, a))).await?;
            println!("imported {n} spectral lines from NIST ASD");
        }
        // periodic-lab import-molecules --seed | <name or CID>...   e.g. `import-molecules "acetic acid" 2244`
        Some("import-molecules") => {
            let n = sources::import_molecules(&pool, &args[1..], "data/molecules.txt").await?;
            println!("imported {n} molecules from PubChem");
        }
        // periodic-lab export-molecule-snapshot [path]   PubChem properties for the seed list -> bundled snapshot JSON (network)
        Some("export-molecule-snapshot") => {
            let out = args.get(1).map(String::as_str).unwrap_or(seed::SNAPSHOT_FILE);
            let n = sources::export_molecule_snapshot(seed::MOLECULES_FILE, std::path::Path::new(out)).await?;
            println!("wrote {n} molecules to {out}");
        }
        // periodic-lab import-uses   data/{molecule,material}_uses.json -> database (offline)
        Some("import-uses") => uses::import_all(&pool).await?,
        // periodic-lab fetch-3d   retry PubChem 3D conformers for molecules that have none
        Some("fetch-3d") => {
            let n = sources::fetch_missing_3d(&pool).await?;
            println!("found {n} conformers; for the rest, run `tools` gen-models (see README) then `import-models`");
        }
        // periodic-lab import-models   data/molecules_3d/<cid>.sdf (staged by tools/) -> database (offline)
        Some("import-models") => {
            let n = models::import_dir(&pool, std::path::Path::new(models::DEFAULT_DIR)).await?;
            println!("loaded {n} generated 3D models");
        }
        // periodic-lab import-materials --seed | <formula>...   needs MP_API_KEY. e.g. `import-materials GaAs Fe2O3`
        Some("import-materials") => {
            let n = sources::import_materials(&pool, &args[1..], "data/materials.txt").await?;
            println!("imported {n} materials from Materials Project");
        }
        // periodic-lab fetch-descriptions --all | <Symbol>...   Wikipedia -> data/element_descriptions.json (network)
        Some("fetch-descriptions") => {
            let n = descriptions::fetch(&pool, &args[1..], std::path::Path::new(descriptions::DEFAULT_FILE)).await?;
            println!("fetched {n} descriptions into {}", descriptions::DEFAULT_FILE);
        }
        // periodic-lab download-images --all | <Symbol>...   save element photos to web/static/elements (network)
        Some("download-images") => {
            let n = descriptions::download_images(&args[1..], std::path::Path::new(descriptions::DEFAULT_FILE), std::path::Path::new(descriptions::STATIC_DIR)).await?;
            println!("downloaded {n} images; run `import-descriptions` (or restart) to use them");
        }
        // periodic-lab fetch-isotopes   NIST natural isotopes -> data/isotopes.csv, then load into the DB
        Some("fetch-isotopes") => {
            let path = std::path::Path::new(isotopes::DEFAULT_FILE);
            let n = isotopes::fetch(path).await?;
            println!("wrote {n} natural isotopes to {}", isotopes::DEFAULT_FILE);
            let n = isotopes::import_file(&pool, path).await?;
            println!("loaded {n} isotopes");
        }
        // periodic-lab fetch-decay   stable/half-life/decay from PubChem into data/isotopes.csv (skips locked rows)
        Some("fetch-decay") => {
            let path = std::path::Path::new(isotopes::DEFAULT_FILE);
            let n = isotopes::fetch_decay(&pool, path).await?;
            println!("filled {n} isotopes in {}", isotopes::DEFAULT_FILE);
            let n = isotopes::import_file(&pool, path).await?;
            println!("loaded {n} isotopes");
        }
        // periodic-lab import-isotopes   data/isotopes.csv -> database (offline)
        Some("import-isotopes") => {
            let n = isotopes::import_file(&pool, std::path::Path::new(isotopes::DEFAULT_FILE)).await?;
            println!("loaded {n} isotopes");
        }
        // periodic-lab import-descriptions   data/element_descriptions.json -> database (offline)
        Some("import-descriptions") => {
            let n = descriptions::import_file(&pool, std::path::Path::new(descriptions::DEFAULT_FILE)).await?;
            println!("loaded {n} element descriptions");
        }
        _ => {
            if import::seed_if_empty(&pool).await? {
                println!("seeded database from bundled PubChem CSV");
            }
            let n = descriptions::import_file(&pool, std::path::Path::new(descriptions::DEFAULT_FILE)).await?;
            println!("loaded {n} element descriptions");
            let n = isotopes::import_file(&pool, std::path::Path::new(isotopes::DEFAULT_FILE)).await?;
            println!("loaded {n} isotopes");
            // offline seed rows so molecules/materials pages are populated before any network import;
            // before models/uses so descriptions attach to the seed rows too
            let n = seed::seed_molecules(&pool, std::path::Path::new(seed::MOLECULES_FILE), std::path::Path::new(seed::SNAPSHOT_FILE)).await?;
            if n > 0 {
                println!("seeded {n} molecules from {} + {} (run `import-molecules --seed` for 3D conformers)", seed::MOLECULES_FILE, seed::SNAPSHOT_FILE);
            }
            let n = seed::seed_materials(&pool, std::path::Path::new(seed::MATERIALS_FILE)).await?;
            if n > 0 {
                println!("seeded {n} materials from {} (run `import-materials --seed` for structures)", seed::MATERIALS_FILE);
            }
            let n = models::import_dir(&pool, std::path::Path::new(models::DEFAULT_DIR)).await?;
            println!("loaded {n} generated 3D models");
            uses::import_all(&pool).await?;
            let n = abundance::import_file(&pool, std::path::Path::new(abundance::DEFAULT_FILE)).await?;
            println!("loaded abundance for {n} elements");
            let n = glossary::import_file(&pool, std::path::Path::new(glossary::DEFAULT_FILE)).await?;
            println!("loaded {n} glossary terms");
            let dir = env::var("CRYSTAL_DIR").unwrap_or_else(|_| "data/crystals".into());
            let n = import::import_crystals(&pool, std::path::Path::new(&dir)).await?;
            println!("loaded {n} crystal structures from {dir}");
            let addr = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            println!("listening on http://{addr}");
            axum::serve(listener, api::router(pool)).await?;
        }
    }
    Ok(())
}

type ImportFut<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<usize>> + 'a>>;

/// Run an importer over the given symbols, or over every element in the DB with `--all`.
/// Elements are processed one at a time; a failure on one is reported and skipped, not fatal.
async fn run_sources(
    pool: &sqlx::AnyPool,
    args: &[String],
    f: impl for<'a> Fn(&'a sqlx::AnyPool, &'a [String]) -> ImportFut<'a>,
) -> anyhow::Result<usize> {
    if args.first().map(String::as_str) != Some("--all") {
        return f(pool, args).await;
    }
    let symbols: Vec<String> = sqlx::query_scalar("SELECT symbol FROM elements ORDER BY atomic_number")
        .fetch_all(pool)
        .await?;
    let (mut total, mut failed) = (0, Vec::new());
    for (i, sym) in symbols.iter().enumerate() {
        match f(pool, std::slice::from_ref(sym)).await {
            Ok(n) => {
                println!("[{}/{}] {sym}: {n}", i + 1, symbols.len());
                total += n;
            }
            Err(e) => {
                eprintln!("[{}/{}] {sym}: FAILED: {e:#}", i + 1, symbols.len());
                failed.push(sym.clone());
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await; // stay polite to the API
    }
    if !failed.is_empty() {
        eprintln!("failed: {}", failed.join(" "));
    }
    Ok(total)
}
