//! `radar stars record`: one star count per repository per UTC day in the
//! star history file (`stars.json` on the `bot-state` branch).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};
use radar_core::RepoMeta;
use radar_core::stars::StarHistory;
use time::OffsetDateTime;

/// Record the counts in `enrich` for `date` (`YYYY-MM-DD`, default: today in UTC)
/// into `history`. A later run on the same day overwrites that day's counts.
pub fn record_cli(enrich: &Path, history: &Path, date: Option<&str>) -> Result<()> {
    // Strict YYYY-MM-DD both ways, so every key in the file has the same form
    // (ISO 8601 parsing would also take week and ordinal dates).
    let ymd = time::format_description::parse_borrowed::<2>("[year]-[month]-[day]")?;
    let date = match date {
        Some(d) => time::Date::parse(d, &ymd)
            .with_context(|| format!("invalid --date \"{d}\" (expected YYYY-MM-DD)"))?,
        None => OffsetDateTime::now_utc().date(),
    }
    .format(&ymd)?;

    let enrich_text =
        fs::read_to_string(enrich).with_context(|| format!("cannot read {}", enrich.display()))?;
    let meta: BTreeMap<String, RepoMeta> = serde_json::from_str(&enrich_text)
        .with_context(|| format!("invalid enrich JSON in {}", enrich.display()))?;

    let mut stars = match fs::read_to_string(history) {
        Ok(text) => serde_json::from_str::<StarHistory>(&text)
            .with_context(|| format!("invalid star history in {}", history.display()))?,
        Err(e) if e.kind() == ErrorKind::NotFound => StarHistory::default(),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", history.display())),
    };
    stars.record(&date, &meta);

    if let Some(parent) = history.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let mut json = serde_json::to_string_pretty(&stars)?;
    json.push('\n');
    fs::write(history, json).with_context(|| format!("cannot write {}", history.display()))?;
    println!(
        "recorded {} repo(s) for {date} in {}",
        meta.len(),
        history.display()
    );
    Ok(())
}
