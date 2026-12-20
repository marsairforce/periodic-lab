mod abundance;
mod api;
mod auth;
mod backend;
mod datacli;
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
use std::path::PathBuf;

const HELP: &str = "\
Periodic Lab — data lifecycle (see docs/seed-cli-design.md)
  periodic-lab                         serve (seeds only on first run / empty DB)
  periodic-lab seed [--only <unit>]... [--check] [--prune] [--data-dir <dir>]
  periodic-lab fetch <source> [args]   network -> data files (never loads DB)
      sources: molecules [--seed|name...|--3d] materials [--seed|formula...]
               crystals [--source mp|cod] <Sym|id>...|--all
               spectra <Sym>...|--all   descriptions --all|<Sym>...
               images --all|<Sym>...    isotopes   decay
  periodic-lab dump [--only <unit>]... [--out <dir>] [--overlay|--seed]
  periodic-lab export ...              alias of dump
  periodic-lab apply-overlay [--only <unit>]... [--data-dir <dir>]
  periodic-lab test-db --to <url> [--schema <name>] [--verbose]
  periodic-lab migrate-db --to <url> [--schema <name>] [--wipe] [--verbose]
      backend migration (SQLite <-> PostgreSQL), CLI twin of the
      Settings wizard; DATABASE_URL (+ PERIODIC_LAB_DB_SCHEMA) is
      the source, --to the target. Stop the server first.
  units: elements descriptions isotopes molecules materials models uses abundance glossary crystals spectra
Old import-*/fetch-* names still work as deprecated aliases (TODO remove after 2027-01).
";

fn data_dir(args: &[String]) -> PathBuf {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--data-dir" {
            if let Some(v) = it.next() { return PathBuf::from(v); }
        }
        if let Some(v) = a.strip_prefix("--data-dir=") { return PathBuf::from(v); }
    }
    PathBuf::from(env::var("DATA_DIR").unwrap_or_else(|_| "data".into()))
}
fn only_units(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--only" {
            if let Some(v) = it.next() { out.push(v.clone()); }
        } else if let Some(v) = a.strip_prefix("--only=") {
            out.push(v.to_string());
        }
    }
    out
}
fn flag(args: &[String], name: &str) -> bool { args.iter().any(|a| a == name) }
fn opt_val(args: &[String], name: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name { return it.next().cloned(); }
        if let Some(v) = a.strip_prefix(&format!("{name}=")) { return Some(v.to_string()); }
    }
    None
}
fn positional(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip { skip = false; continue; }
        if ["--only", "--data-dir", "--out", "--source", "--from"].contains(&a.as_str()) { skip = true; continue; }
        if a.starts_with("--") { continue; }
        out.push(a.clone());
    }
    out
}

async fn do_seed(pool: &sqlx::AnyPool, args: &[String]) -> anyhow::Result<()> {
    let mut opts = datacli::SeedOptions::new(data_dir(args));
    opts.only = only_units(args);
    opts.check = flag(args, "--check");
    opts.prune = flag(args, "--prune");
    if let Some(from) = opt_val(args, "--from") {
        // seed --only elements --from <pubchem.csv>
        if opts.check { println!("would import elements from {from}"); return Ok(()); }
        let n = import::import_reader(pool, std::fs::File::open(&from)?).await?;
        println!("imported {n} elements from {from}");
        return Ok(());
    }
    let reports = datacli::seed_run(pool, &opts).await?;
    datacli::print_reports(&reports, opts.check);
    if opts.check && reports.iter().any(|r| r.pending) {
        anyhow::bail!("seed --check: pending changes (run `seed` or Settings > Reload seed data)");
    }
    Ok(())
}

async fn do_dump(pool: &sqlx::AnyPool, args: &[String]) -> anyhow::Result<()> {
    let out = opt_val(args, "--out").map(PathBuf::from).unwrap_or_else(|| data_dir(args));
    let mode = if flag(args, "--overlay") { datacli::ExportMode::Overlay } else { datacli::ExportMode::Seed };
    for line in datacli::export(pool, &out, &only_units(args), mode).await? {
        println!("wrote {line}");
    }
    Ok(())
}

async fn symbols_or_all(pool: &sqlx::AnyPool, args: &[String]) -> anyhow::Result<Vec<String>> {
    if flag(args, "--all") {
        // file/DB may be empty on a fresh checkout: fall back to the symbol table
        let syms: Vec<String> = sqlx::query_scalar("SELECT symbol FROM elements ORDER BY atomic_number")
            .fetch_all(pool).await.unwrap_or_default();
        if syms.is_empty() {
            return Ok(sources::SYMBOLS.iter().map(|s| s.to_string()).collect());
        }
        return Ok(syms);
    }
    Ok(positional(args))
}

/// fetch: network -> data files. Spectra/descriptions/images/isotopes/decay/
/// molecule snapshot and 3D conformers are pure file writes. Materials/crystals
/// still fetch through the legacy DB importers and then dump snapshot files
/// (seed side is file-based; pure fetch-to-file for those is deferred and
/// announced, not faked).
async fn do_fetch(pool: &sqlx::AnyPool, args: &[String]) -> anyhow::Result<()> {
    let dir = data_dir(args);
    let source = args.first().map(String::as_str).unwrap_or("");
    let rest = &args[1.min(args.len())..];
    match source {
        "molecules" => {
            if flag(rest, "--3d") || flag(rest, "--3d-only") {
                // Pure fetch-to-file: snapshot CIDs -> data/molecules_3d/<cid>.sdf
                // (+ index.csv provenance). Existing files (RDKit models) are
                // never overwritten; the DB is not touched.
                let report = sources::fetch_3d_files(
                    &dir.join("molecules_snapshot.json"),
                    &dir.join("molecules_3d"),
                ).await?;
                println!(
                    "3D models: {} fetched from PubChem, {} already present, {} still missing",
                    report.fetched, report.already_present, report.missing.len()
                );
                if !report.missing.is_empty() {
                    println!("no PubChem conformer and no bundled model: {}",
                        report.missing.iter().map(|(n, c)| format!("{n} (CID {c})")).collect::<Vec<_>>().join(", "));
                }
                if !report.failed.is_empty() {
                    anyhow::bail!("{} fetches failed (re-run to retry): {}", report.failed.len(), report.failed.join(", "));
                }
            } else {
                // ad-hoc names: append stub to curated list so the add sticks (design Q4)
                if !flag(rest, "--seed") {
                    let names = positional(rest);
                    if !names.is_empty() {
                        let list = dir.join("molecules.txt");
                        let existing = std::fs::read_to_string(&list).unwrap_or_default();
                        let mut add = String::new();
                        for name in &names {
                            if !existing.lines().any(|l| l.split('|').next().is_some_and(|q| q.trim().eq_ignore_ascii_case(name))) {
                                add.push_str(&format!("{name}\n"));
                                println!("appended stub '{name}' to {} (add family/tags there)", list.display());
                            }
                        }
                        if !add.is_empty() {
                            std::fs::write(&list, format!("{existing}{add}"))?;
                        }
                    }
                }
                let n = sources::export_molecule_snapshot(
                    dir.join("molecules.txt").to_str().unwrap_or(seed::MOLECULES_FILE),
                    &dir.join("molecules_snapshot.json")).await?;
                println!("wrote {n} molecules to {}/molecules_snapshot.json", dir.display());
            }
        }
        "materials" => {
            println!("note: materials fetch still uses the legacy DB importer, then dumps materials_snapshot.json + CIFs (pure fetch-to-file deferred)");
            let n = sources::import_materials(pool, rest, dir.join("materials.txt").to_str().unwrap_or(seed::MATERIALS_FILE)).await?;
            for line in datacli::export(pool, &dir, &["materials".into()], datacli::ExportMode::Seed).await? {
                println!("wrote {line}");
            }
            println!("fetched {n} materials");
        }
        "crystals" => {
            println!("note: crystals fetch still uses the legacy DB importer, then dumps CIFs + index.csv (pure fetch-to-file deferred)");
            let src = opt_val(rest, "--source").unwrap_or_else(|| "mp".into());
            let targets = symbols_or_all(pool, rest).await?;
            let n = if src == "cod" {
                run_sources(pool, &targets, |p, a| Box::pin(sources::import_cod(p, a, 5))).await?
            } else {
                run_sources(pool, &targets, |p, a| Box::pin(sources::import_mp(p, a, 5))).await?
            };
            for line in datacli::export(pool, &dir, &["crystals".into()], datacli::ExportMode::Seed).await? {
                println!("wrote {line}");
            }
            println!("fetched {n} crystal structures");
        }
        "spectra" => {
            let syms = symbols_or_all(pool, rest).await?;
            let n = datacli::fetch_spectra(&syms, &dir).await?;
            println!("wrote {n} spectral lines to {}/spectral_lines.csv", dir.display());
        }
        "descriptions" => {
            let n = descriptions::fetch(pool, rest, &dir.join("element_descriptions.json")).await?;
            println!("fetched {n} descriptions into {}/element_descriptions.json", dir.display());
        }
        "images" => {
            let n = descriptions::download_images(rest, &dir.join("element_descriptions.json"),
                std::path::Path::new(descriptions::STATIC_DIR)).await?;
            println!("downloaded {n} images");
        }
        "isotopes" => {
            let n = isotopes::fetch(&dir.join("isotopes.csv")).await?;
            println!("wrote {n} natural isotopes to {}/isotopes.csv", dir.display());
        }
        "decay" => {
            let n = isotopes::fetch_decay(pool, &dir.join("isotopes.csv")).await?;
            println!("filled {n} isotopes in {}/isotopes.csv", dir.display());
        }
        _ => anyhow::bail!("usage: fetch <molecules|materials|crystals|spectra|descriptions|images|isotopes|decay> [args]"),
    }
    println!("next: review with `git diff data/`, then `periodic-lab seed` (or Settings > Reload seed data) to load");
    Ok(())
}


/// `test-db` / `migrate-db --to <url> [--schema <name>] [--wipe]
/// [--verbose]`: CLI twin of the Settings backend wizard, sharing
/// src/backend.rs. The URL carries credentials (shell history is
/// the operator's call, same as psql); nothing here logs it.
fn parse_to_url(args: &[String]) -> anyhow::Result<String> {
    let mut url = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--to" => {
                url = args.get(i + 1).cloned();
                i += 2;
            }
            "--schema" => i += 2,
            "--wipe" | "--verbose" => i += 1,
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }
    url.ok_or_else(|| {
        anyhow::anyhow!("usage: periodic-lab test-db|migrate-db --to <url> [--schema <name>] [--wipe] [--verbose]")
    })
}

fn parse_schema(args: &[String]) -> String {
    args.windows(2)
        .find(|w| w[0] == "--schema")
        .map(|w| w[1].clone())
        .unwrap_or_default()
}

async fn test_db_cli(args: &[String]) -> anyhow::Result<()> {
    let verbose = args.iter().any(|a| a == "--verbose");
    let target = backend::target_from_url_schema(&parse_to_url(args)?, &parse_schema(args))?;
    match backend::test_connect(&target).await {
        Ok(()) => println!("connection OK: {}", target.display),
        Err(e) => {
            eprintln!("connection FAILED: {} ({})", target.display, e.message);
            if verbose {
                // Sanitized when categorized: no password, no
                // credential-bearing URL.
                eprintln!("detail: {}", e.detail);
            }
            std::process::exit(1);
        }
    }
    Ok(())
}

async fn migrate_db_cli(args: &[String]) -> anyhow::Result<()> {
    let wipe = args.iter().any(|a| a == "--wipe");
    let verbose = args.iter().any(|a| a == "--verbose");
    let target = backend::target_from_url_schema(&parse_to_url(args)?, &parse_schema(args))?;
    let config = db::DbConfig::from_env();
    let current = backend::target_from_url_schema(&config.database_url, &config.db_schema)?;
    eprintln!(
        "migrating {} -> {}{}",
        current.display,
        target.display,
        if wipe { " (WIPE target first)" } else { "" }
    );
    eprintln!("note: stop the Periodic Lab server first; the CLI cannot pause a running server.");
    let pool = db::connect(&config).await?;
    match backend::migrate(&pool, &current, &target, wipe).await {
        Ok(report) => {
            for count in &report.counts {
                println!("  {:<22} {} rows", count.table, count.rows);
            }
            println!("Database migration complete.");
            println!("Seed/overlay files were not touched: keep DATA_DIR as-is; Reload seed data works on the new backend.");
            println!("Please update your environment to:");
            for line in target.env_assignment().lines() {
                println!("  {line}");
            }
            println!("then restart Periodic Lab. The old database is untouched as a fallback.");
            Ok(())
        }
        Err(e) => {
            eprintln!("migration FAILED: {}", e.message);
            if verbose {
                eprintln!("detail: {}", e.detail);
            }
            std::process::exit(1);
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    if matches!(cmd, "help" | "--help" | "-h") {
        print!("{HELP}");
        return Ok(());
    }
    // Backend-migration CLI twins connect on their own terms
    // (test-db must work even when the configured source is down).
    if cmd == "test-db" {
        return test_db_cli(&args[1..]).await;
    }
    if cmd == "migrate-db" {
        return migrate_db_cli(&args[1..]).await;
    }
    let config = db::DbConfig::from_env();
    let pool = db::connect(&config).await?;
    let rest = &args[1.min(args.len())..];
    match cmd {
        "seed" => do_seed(&pool, rest).await?,
        "fetch" => do_fetch(&pool, rest).await?,
        "dump" | "export" => do_dump(&pool, rest).await?,
        "apply-overlay" => {
            for line in datacli::apply_overlays(&data_dir(rest), &only_units(rest)).await? {
                println!("{line}");
            }
            println!("review with `git diff data/`, then commit and push so others benefit");
        }
        // ---- deprecated aliases (TODO remove after 2027-01) ----
        // Pure renames run the new verb; semantic changes run fetch+seed to
        // reproduce the old end state, printing the new spelling.
        "import" => {
            eprintln!("note: 'import <file>' is now 'seed --only elements --from <file>'");
            let path = rest.first().ok_or_else(|| anyhow::anyhow!("usage: import <file.csv>"))?;
            do_seed(&pool, &["--only".into(), "elements".into(), "--from".into(), path.clone()]).await?;
        }
        "import-isotopes" => { eprintln!("note: now 'seed --only isotopes'"); do_seed(&pool, &["--only".into(), "isotopes".into()]).await?; }
        "import-descriptions" => { eprintln!("note: now 'seed --only descriptions'"); do_seed(&pool, &["--only".into(), "descriptions".into()]).await?; }
        "import-uses" => { eprintln!("note: now 'seed --only uses'"); do_seed(&pool, &["--only".into(), "uses".into()]).await?; }
        "import-models" => { eprintln!("note: now 'seed --only models'"); do_seed(&pool, &["--only".into(), "models".into()]).await?; }
        "fetch-descriptions" => { eprintln!("note: now 'fetch descriptions'"); do_fetch(&pool, &[vec!["descriptions".into()], rest.to_vec()].concat()).await?; }
        "download-images" => { eprintln!("note: now 'fetch images'"); do_fetch(&pool, &[vec!["images".into()], rest.to_vec()].concat()).await?; }
        "fetch-isotopes" => {
            eprintln!("note: now 'fetch isotopes' + 'seed --only isotopes'");
            do_fetch(&pool, &["isotopes".into()]).await?;
            do_seed(&pool, &["--only".into(), "isotopes".into()]).await?;
        }
        "fetch-decay" => {
            eprintln!("note: now 'fetch decay' + 'seed --only isotopes'");
            do_fetch(&pool, &["decay".into()]).await?;
            do_seed(&pool, &["--only".into(), "isotopes".into()]).await?;
        }
        "export-molecule-snapshot" => {
            eprintln!("note: now 'fetch molecules'");
            do_fetch(&pool, &["molecules".into(), "--seed".into()]).await?;
        }
        "import-molecules" => {
            eprintln!("note: now 'fetch molecules' + 'seed --only molecules' (plus legacy 3D conformer import)");
            let n = sources::import_molecules(&pool, rest, seed::MOLECULES_FILE).await?;
            println!("imported {n} molecules from PubChem");
            do_seed(&pool, &["--only".into(), "molecules".into()]).await?;
        }
        "import-materials" => {
            eprintln!("note: now 'fetch materials' + 'seed --only materials'");
            do_fetch(&pool, &[vec!["materials".into()], rest.to_vec()].concat()).await?;
            do_seed(&pool, &["--only".into(), "materials".into()]).await?;
        }
        "import-mp" => {
            eprintln!("note: now 'fetch crystals --source mp' + 'seed --only crystals'");
            do_fetch(&pool, &[vec!["crystals".into(), "--source".into(), "mp".into()], rest.to_vec()].concat()).await?;
            do_seed(&pool, &["--only".into(), "crystals".into()]).await?;
        }
        "import-cod" => {
            eprintln!("note: now 'fetch crystals --source cod' + 'seed --only crystals'");
            do_fetch(&pool, &[vec!["crystals".into(), "--source".into(), "cod".into()], rest.to_vec()].concat()).await?;
            do_seed(&pool, &["--only".into(), "crystals".into()]).await?;
        }
        "import-spectra" => {
            eprintln!("note: now 'fetch spectra' + 'seed --only spectra'");
            do_fetch(&pool, &[vec!["spectra".into()], rest.to_vec()].concat()).await?;
            do_seed(&pool, &["--only".into(), "spectra".into()]).await?;
        }
        "fetch-3d" => {
            eprintln!("note: now 'fetch molecules --3d' + 'seed --only models'");
            do_fetch(&pool, &["molecules".into(), "--3d".into()]).await?;
            do_seed(&pool, &["--only".into(), "models".into()]).await?;
        }
        "" => {
            // Serve. Seed ONLY on first run (empty DB): the database is the
            // working store after that; reloads are explicit (Settings/CLI).
            let dir = data_dir(&args);
            if datacli::seed_if_first_run(&pool, &dir).await? {
                println!("first run: seeded database from {} (+ overlays)", dir.display());
            }
            let addr = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            println!("listening on http://{addr}");
            let auth_config = auth::AuthConfig::from_env()?;
            println!(
                "auth mode: {}",
                match auth_config.mode {
                    auth::AuthMode::Standalone => "standalone (single user, no Janus)",
                    auth::AuthMode::Janus => "janus (public read, admin-only Settings)",
                }
            );
            let auth_state = auth::AuthState::new(pool.clone(), auth_config);
            let backend_state = backend::BackendState::new(pool.clone(), config);
            axum::serve(
                listener,
                api::router(pool, backend_state, auth_state)
                    .into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await?;
        }
        other => anyhow::bail!("unknown command '{other}'\n{HELP}"),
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
        // also accept --all anywhere (fetch crystals --source mp --all)
        if !args.iter().any(|a| a == "--all") {
            return f(pool, args).await;
        }
    }
    let symbols: Vec<String> = sqlx::query_scalar("SELECT symbol FROM elements ORDER BY atomic_number")
        .fetch_all(pool)
        .await?;
    let symbols = if symbols.is_empty() {
        sources::SYMBOLS.iter().map(|s| s.to_string()).collect()
    } else { symbols };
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
