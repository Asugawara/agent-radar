use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{Lang, Platform, Pricing, RawLang, Taxonomy, Tool};
use crate::stars::{GainWindow, StarHistory};

/// Metadata fetched from GitHub (`radar enrich`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoMeta {
    pub stars: u64,
    /// Last commit on the default branch (GitHub's pushedAt when there is none): pushedAt also moves when a branch is deleted.
    pub pushed_at: String,
    pub archived: bool,
    #[serde(default)]
    pub license: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteTag {
    pub id: String,
    pub label: Lang,
    /// Short text for the table's tiles; equals `label` when the tag has no `short`.
    pub short: Lang,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteFacet {
    pub id: String,
    pub label: Lang,
    pub min: usize,
    pub max: Option<usize>,
    pub tags: Vec<SiteTag>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteTool {
    pub id: String,
    pub name: String,
    pub url: String,
    pub repo: Option<String>,
    pub summary: Lang,
    pub pricing: Pricing,
    pub open_source: bool,
    pub platforms: Vec<Platform>,
    pub tags: Vec<String>,
    /// `YYYY-MM-DD`
    pub added: String,
    pub links: BTreeMap<String, String>,
    pub stars: Option<u64>,
    pub pushed_at: Option<String>,
    pub archived: bool,
    /// Path of the favicon below the site root (`/favicons/x.png`), if one was fetched.
    #[serde(default)]
    pub favicon: Option<String>,
    /// Stars gained in `SiteData::gain_window` (a difference of two daily records; can be
    /// negative). `None` when the tool has no record on one of the two days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stars_gain: Option<i64>,
    /// Star counts of the last 30 days, oldest first (see `StarHistory::trend`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stars_trend: Vec<u64>,
}

/// A tool is Outdated when its last push is this many days or more before the build.
pub const OUTDATED_DAYS: i64 = 90;

impl SiteTool {
    /// Outdated: archived on GitHub, or `pushed_at` is `OUTDATED_DAYS` or more before `now`.
    /// Without a known `pushed_at` only an archived tool is Outdated.
    pub fn is_outdated(&self, now: &str) -> bool {
        self.archived
            || self
                .pushed_at
                .as_deref()
                .and_then(|p| crate::icons::days_between(p, now))
                .is_some_and(|d| d >= OUTDATED_DAYS)
    }

    /// The note shown with the "Outdated" badge: `template` (`ui.outdated_title`) with
    /// `{days}` and `{date}` (`YYYY-MM-DD` of `pushed_at`, `—` when unknown) filled in.
    /// Empty when the tool is not Outdated.
    pub fn outdated_title(&self, template: &str, now: &str) -> String {
        if !self.is_outdated(now) {
            return String::new();
        }
        let date = self
            .pushed_at
            .as_deref()
            .map(|p| p.chars().take(10).collect::<String>())
            .unwrap_or_else(|| "—".into());
        template
            .replace("{days}", &OUTDATED_DAYS.to_string())
            .replace("{date}", &date)
    }
}

/// What is embedded in the page (`#site-data`) and written to `tools.json`.
/// Hidden tools are not part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteData {
    /// RFC 3339, UTC.
    pub generated_at: String,
    pub facets: Vec<SiteFacet>,
    pub tools: Vec<SiteTool>,
    /// The two days the weekly gain is measured between; `None` without star history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_window: Option<GainWindow>,
}

/// A tag's `short` text per language; a missing or empty language falls back to its `label`.
fn short_or_label(short: &RawLang, label: &Lang) -> Lang {
    let pick = |s: &Option<String>, fallback: &String| {
        s.as_deref()
            .filter(|s| !s.trim().is_empty())
            .map_or_else(|| fallback.clone(), str::to_string)
    };
    Lang {
        en: pick(&short.en, &label.en),
        ja: pick(&short.ja, &label.ja),
    }
}

/// Case-insensitive lookup of `owner/name` in the enrich map.
fn lookup<'a>(enrich: &'a BTreeMap<String, RepoMeta>, repo: &str) -> Option<&'a RepoMeta> {
    enrich.get(repo).or_else(|| {
        enrich
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(repo))
            .map(|(_, v)| v)
    })
}

/// Build the data for the site from validated input. Visible tools are
/// sorted by name; stars etc. come from `enrich` (empty map: all `None`); the weekly gain
/// and the 30-day trend come from `history` (empty: no gains, no window).
pub fn build_site_data(
    taxonomy: &Taxonomy,
    tools: &[Tool],
    enrich: &BTreeMap<String, RepoMeta>,
    history: &StarHistory,
    generated_at: String,
) -> SiteData {
    let facets = taxonomy
        .facets
        .iter()
        .map(|f| SiteFacet {
            id: f.id.clone(),
            label: f.label.to_lang(),
            min: f.min,
            max: f.max,
            tags: f
                .tags
                .iter()
                .map(|t| {
                    let label = t.label.to_lang();
                    SiteTag {
                        id: t.id.clone(),
                        short: short_or_label(&t.short, &label),
                        label,
                        icon: t.icon.clone(),
                    }
                })
                .collect(),
        })
        .collect();

    let window = history.window();
    let mut out: Vec<SiteTool> = tools
        .iter()
        .filter(|t| !t.file.is_hidden())
        .map(|t| {
            let f = &t.file;
            let meta = f.repo.as_deref().and_then(|r| lookup(enrich, r));
            SiteTool {
                id: t.id.clone(),
                name: f.name.clone(),
                url: f.url.clone(),
                repo: f.repo.clone(),
                summary: f.summary.to_lang(),
                pricing: f.pricing,
                open_source: f.open_source,
                platforms: f.platforms.clone(),
                tags: f.tags.clone(),
                added: date_string(&f.added),
                links: f.links.clone(),
                stars: meta.map(|m| m.stars),
                pushed_at: meta.map(|m| m.pushed_at.clone()),
                archived: meta.is_some_and(|m| m.archived),
                favicon: None,
                stars_gain: f
                    .repo
                    .as_deref()
                    .zip(window.as_ref())
                    .and_then(|(r, w)| history.gain(r, w)),
                stars_trend: f
                    .repo
                    .as_deref()
                    .zip(window.as_ref())
                    .map(|(r, w)| history.trend(r, &w.to))
                    .unwrap_or_default(),
            }
        })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());

    SiteData {
        generated_at,
        facets,
        tools: out,
        gain_window: window,
    }
}

/// `YYYY-MM-DD` of a TOML date (time part, if any, is dropped).
pub fn date_string(d: &toml::value::Datetime) -> String {
    match d.date {
        Some(date) => format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
        None => d.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_short_text_falls_back_to_label() {
        let tax = Taxonomy::parse(
            "[[facet]]\n\
             id = \"works-with\"\n\
             [[facet.tag]]\n\
             id = \"a\"\n\
             label = { en = \"Claude Code\", ja = \"Claude Code\" }\n\
             short = { en = \"Claude\", ja = \"Claude\" }\n\
             [[facet.tag]]\n\
             id = \"b\"\n\
             label = { en = \"Codex\", ja = \"Codex 日本\" }\n",
        )
        .unwrap();
        let data = build_site_data(
            &tax,
            &[],
            &BTreeMap::new(),
            &StarHistory::default(),
            "t".into(),
        );
        let tags = &data.facets[0].tags;
        assert_eq!(tags[0].short.en, "Claude");
        assert_eq!(tags[0].short.ja, "Claude");
        assert_eq!(tags[0].label.en, "Claude Code");
        assert_eq!(tags[1].short, tags[1].label);
    }

    fn tool_pushed(pushed_at: Option<&str>, archived: bool) -> SiteTool {
        SiteTool {
            id: "t".into(),
            name: "T".into(),
            url: "https://example.com".into(),
            repo: None,
            summary: Lang {
                en: String::new(),
                ja: String::new(),
            },
            pricing: Pricing::Free,
            open_source: false,
            platforms: vec![],
            tags: vec![],
            added: "2026-01-01".into(),
            links: BTreeMap::new(),
            stars: None,
            pushed_at: pushed_at.map(String::from),
            archived,
            favicon: None,
            stars_gain: None,
            stars_trend: vec![],
        }
    }

    #[test]
    fn outdated_after_ninety_days_without_push() {
        let now = "2026-12-25T00:00:00Z";
        // 89 days before
        assert!(!tool_pushed(Some("2026-09-27T00:00:00Z"), false).is_outdated(now));
        // exactly 90 days before
        assert!(tool_pushed(Some("2026-09-26T00:00:00Z"), false).is_outdated(now));
        // no known push date
        assert!(!tool_pushed(None, false).is_outdated(now));
        // archived wins, even when pushed yesterday
        assert!(tool_pushed(Some("2026-12-24T00:00:00Z"), true).is_outdated(now));
    }

    #[test]
    fn outdated_title_fills_days_and_date() {
        let now = "2026-12-25T00:00:00Z";
        let tpl = "{days} days, last update {date}";
        let old = tool_pushed(Some("2026-05-22T09:30:00Z"), false);
        assert_eq!(
            old.outdated_title(tpl, now),
            "90 days, last update 2026-05-22"
        );
        assert_eq!(
            tool_pushed(Some("2026-12-24T00:00:00Z"), false).outdated_title(tpl, now),
            ""
        );
        assert_eq!(
            tool_pushed(None, true).outdated_title(tpl, now),
            "90 days, last update —"
        );
    }
}
