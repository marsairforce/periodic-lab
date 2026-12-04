//! Element descriptions and photos: fetched from Wikipedia into a reviewable JSON seed file,
//! then loaded into the database from that file (offline, idempotent).
use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::AnyPool;
use std::{path::Path, time::Duration};

pub const DEFAULT_FILE: &str = "data/element_descriptions.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub atomic_number: i64,
    pub symbol: String,
    /// Wikipedia article title the text came from.
    pub title: String,
    /// Paragraphs separated by a blank line.
    pub description: String,
    pub source_url: String,
    pub license: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_credit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_page: Option<String>,
    /// Hand-edited entries: `fetch-descriptions` leaves these alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

pub fn read_file(path: &Path) -> anyhow::Result<Vec<Entry>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(serde_json::from_str(&s).with_context(|| format!("parsing {}", path.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Upsert every entry's text and image onto `elements`. Returns how many elements were updated.
pub async fn import_file(pool: &AnyPool, path: &Path) -> anyhow::Result<usize> {
    let mut n = 0;
    for e in read_file(path)? {
        let r = sqlx::query(
            "UPDATE elements SET summary=$1, summary_source=$2, summary_license=$3, image_url=$4, image_credit=$5, image_page=$6
             WHERE atomic_number=$7",
        )
        .bind(&e.description)
        .bind(&e.source_url)
        .bind(&e.license)
        .bind(&e.image_url)
        .bind(&e.image_credit)
        .bind(&e.image_page)
        .bind(e.atomic_number)
        .execute(pool)
        .await?;
        n += r.rows_affected() as usize;
    }
    Ok(n)
}

// ------------------------------------------------------------------ text cleanup

/// Remove `( ... )` groups that contain no letters or digits, or that start with a comma (`(, SILL-ih-kən)`),
/// left behind where a pronunciation was cut.
fn drop_empty_parens(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        match rest[open..].find(')') {
            Some(close_rel) => {
                let inner = &rest[open + 1..open + close_rel];
                // keep real parentheticals; drop empty ones and ones that start with a comma (pronunciation residue)
                let junk = !inner.chars().any(char::is_alphanumeric) || inner.trim_start().starts_with(',');
                if inner.contains('(') || !junk {
                    out.push_str(&rest[..open + 1]); // keep this "(" and keep scanning after it
                    rest = &rest[open + 1..];
                } else {
                    out.push_str(rest[..open].trim_end_matches(' '));
                    rest = &rest[open + close_rel + 1..];
                }
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Wikipedia's plain-text extracts leave artifacts where pronunciations/IPA were stripped.
pub fn clean_extract(raw: &str) -> String {
    raw.lines()
        .map(|l| {
            let mut s = drop_empty_parens(l.trim());
            for (from, to) in [("( ", "("), (" )", ")"), (" ,", ","), (" ;", ";"), (" .", "."), ("  ", " "), ("(;", "(")] {
                while s.contains(from) {
                    s = s.replace(from, to);
                }
            }
            s.trim().to_string()
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Strip HTML tags and decode the few entities Commons metadata uses.
pub fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").trim().to_string()
}

fn drop_query(url: &str) -> String {
    url.split('?').next().unwrap_or(url).to_string()
}

// ------------------------------------------------------------------ fetching

struct Page {
    title: String,
    extract: String,
    url: String,
    image: Option<String>,
    image_file: Option<String>,
}

/// GET JSON with retries. On 429/5xx it waits for `Retry-After` (or backs off 5s, 10s, 20s, ...) before retrying.
async fn get_json(http: &reqwest::Client, url: &str, q: &[(&str, &str)]) -> anyhow::Result<Value> {
    let mut last: Option<anyhow::Error> = None;
    for attempt in 0..6u32 {
        match http.get(url).query(q).send().await {
            Ok(r) if r.status().is_success() => return Ok(r.json().await?),
            Ok(r) if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS || r.status().is_server_error() => {
                let wait = r
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(5 << attempt)
                    .min(120);
                last = Some(anyhow::anyhow!("HTTP {} from {url}", r.status()));
                eprintln!("  rate limited / server busy (attempt {}), waiting {wait}s", attempt + 1);
                tokio::time::sleep(Duration::from_secs(wait)).await;
            }
            Ok(r) => return Err(anyhow::anyhow!("HTTP {} from {url}", r.status())),
            Err(e) => {
                last = Some(e.into());
                tokio::time::sleep(Duration::from_secs(2 << attempt.min(4))).await;
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("request failed")))
}

/// One Wikipedia lookup. Returns None for missing pages and disambiguation pages.
async fn wiki_page(http: &reqwest::Client, title: &str) -> anyhow::Result<Option<Page>> {
    let v = get_json(
        http,
        "https://en.wikipedia.org/w/api.php",
        &[
            ("action", "query"), ("format", "json"), ("formatversion", "2"), ("redirects", "1"),
            ("prop", "extracts|pageimages|pageprops|info"), ("exintro", "1"), ("explaintext", "1"),
            ("piprop", "name|thumbnail"), ("pithumbsize", "640"), ("ppprop", "disambiguation"),
            ("inprop", "url"), ("titles", title),
        ],
    )
    .await?;
    let Some(p) = v["query"]["pages"].get(0) else { return Ok(None) };
    if p.get("missing").is_some() || p["pageprops"].get("disambiguation").is_some() {
        return Ok(None);
    }
    Ok(Some(Page {
        title: p["title"].as_str().unwrap_or(title).to_string(),
        extract: p["extract"].as_str().unwrap_or_default().to_string(),
        url: p["canonicalurl"].as_str().or(p["fullurl"].as_str()).unwrap_or_default().to_string(),
        image: p["thumbnail"]["source"].as_str().map(drop_query),
        image_file: p["pageimage"].as_str().map(String::from),
    }))
}

/// Credit line and file page for a Commons file, e.g. ("Alchemist-hp, CC BY-SA 3.0 (Wikimedia Commons)", url).
async fn commons_credit(http: &reqwest::Client, file: &str) -> anyhow::Result<Option<(String, String)>> {
    let v = get_json(
        http,
        "https://commons.wikimedia.org/w/api.php",
        &[
            ("action", "query"), ("format", "json"), ("formatversion", "2"), ("prop", "imageinfo"),
            ("iiprop", "extmetadata|url"), ("iiextmetadatafilter", "LicenseShortName|Artist"),
            ("titles", &format!("File:{file}")),
        ],
    )
    .await?;
    let Some(info) = v["query"]["pages"].get(0).and_then(|p| p["imageinfo"].get(0)) else { return Ok(None) };
    let meta = &info["extmetadata"];
    let artist = meta["Artist"]["value"].as_str().map(strip_html).filter(|s| !s.is_empty());
    let license = meta["LicenseShortName"]["value"].as_str().map(strip_html).filter(|s| !s.is_empty());
    let credit = [artist, license].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let page = info["descriptionurl"].as_str().unwrap_or_default().to_string();
    Ok(Some((format!("{credit} (Wikimedia Commons)").trim().to_string(), page)))
}

async fn fetch_entry(http: &reqwest::Client, z: i64, symbol: &str, name: &str) -> anyhow::Result<Option<Entry>> {
    let mut page = None;
    for title in [name.to_string(), format!("{name} (element)")] {
        if let Some(p) = wiki_page(http, &title).await? {
            // guard against a same-named non-element article
            let lead = p.extract.to_lowercase();
            if lead.contains("element") && (lead.contains("atomic number") || lead.contains("symbol")) {
                page = Some(p);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let Some(p) = page else { return Ok(None) };
    let (image_credit, image_page) = match &p.image_file {
        Some(f) => {
            tokio::time::sleep(Duration::from_millis(200)).await;
            commons_credit(http, f).await?.map(|(c, u)| (Some(c), Some(u))).unwrap_or((None, None))
        }
        None => (None, None),
    };
    Ok(Some(Entry {
        atomic_number: z,
        symbol: symbol.to_string(),
        title: p.title,
        description: clean_extract(&p.extract),
        source_url: p.url,
        license: "CC BY-SA 4.0".into(),
        image_url: p.image.filter(|_| image_credit.is_some()), // never show an image without its credit
        image_credit,
        image_page,
        locked: false,
    }))
}

/// Fetch descriptions for `symbols` (or all elements with `--all`) and merge them into `file`.
/// Entries marked `locked` are kept as they are. A failure for one element is reported and skipped.
pub async fn fetch(pool: &AnyPool, args: &[String], file: &Path) -> anyhow::Result<usize> {
    let rows: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT atomic_number, symbol, name FROM elements ORDER BY atomic_number").fetch_all(pool).await?;
    let existing = read_file(file)?;
    let wanted: Vec<_> = if args.first().map(String::as_str) == Some("--all") {
        rows
    } else if args.first().map(String::as_str) == Some("--missing") {
        // only elements that have no entry yet: the way to resume after a rate-limited run
        rows.into_iter().filter(|(z, _, _)| !existing.iter().any(|e| e.atomic_number == *z)).collect()
    } else {
        rows.into_iter().filter(|(_, s, _)| args.iter().any(|a| a.eq_ignore_ascii_case(s))).collect()
    };
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).user_agent("periodic-lab").build()?;
    let mut entries = existing;
    let mut n = 0;
    for (i, (z, sym, name)) in wanted.iter().enumerate() {
        if entries.iter().any(|e| e.atomic_number == *z && e.locked) {
            println!("[{}/{}] {sym}: locked, skipped", i + 1, wanted.len());
            continue;
        }
        match fetch_entry(&http, *z, sym, name).await {
            Ok(Some(e)) => {
                println!("[{}/{}] {sym}: {} chars{}", i + 1, wanted.len(), e.description.len(), if e.image_url.is_some() { ", image" } else { "" });
                entries.retain(|x| x.atomic_number != *z);
                entries.push(e);
                n += 1;
            }
            Ok(None) => eprintln!("[{}/{}] {sym}: no Wikipedia article found", i + 1, wanted.len()),
            Err(e) => eprintln!("[{}/{}] {sym}: FAILED: {e:#}", i + 1, wanted.len()),
        }
        tokio::time::sleep(Duration::from_millis(600)).await; // Wikipedia asks API clients to go easy
        // checkpoint so a crash or Ctrl-C keeps progress
        if (i + 1) % 10 == 0 {
            entries.sort_by_key(|e| e.atomic_number);
            std::fs::write(file, serde_json::to_string_pretty(&entries)? + "\n")?;
        }
    }
    entries.sort_by_key(|e| e.atomic_number);
    std::fs::write(file, serde_json::to_string_pretty(&entries)? + "\n")?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_extract_artifacts() {
        let raw = "Iron is a chemical element; it has symbol Fe (from Latin  ferrum) and number 26.\nHelium (, ) is a gas .\n\n";
        let c = clean_extract(raw);
        assert!(c.starts_with("Iron is a chemical element; it has symbol Fe (from Latin ferrum) and number 26.\n\n"), "{c}");
        assert!(c.contains("Helium is a gas."), "{c}");
        assert_eq!(clean_extract("Silicon (, SILL-ih-kən) is a chemical element (symbol Si)."), "Silicon is a chemical element (symbol Si).");
        assert!(!c.contains("  "));
    }

    #[test]
    fn strips_html_credit() {
        let s = r#"<a href="//commons.wikimedia.org/wiki/User:A" title="User:A">Alchemist-hp</a> &amp; co"#;
        assert_eq!(strip_html(s), "Alchemist-hp & co");
    }

    #[test]
    fn drops_utm_query() {
        assert_eq!(drop_query("https://x/y.jpg?utm_source=en"), "https://x/y.jpg");
    }

    #[test]
    fn roundtrips_json_with_defaults() {
        let e: Entry = serde_json::from_str(
            r#"{"atomic_number":1,"symbol":"H","title":"Hydrogen","description":"x","source_url":"u","license":"l"}"#,
        )
        .unwrap();
        assert!(!e.locked && e.image_url.is_none());
        assert!(!serde_json::to_string(&e).unwrap().contains("locked"));
    }
}
