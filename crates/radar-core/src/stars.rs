use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::site::RepoMeta;

/// Star counts per repository per UTC day (`bot-state` branch, `stars.json`).
/// Key: `owner/name` in lowercase. Value: `YYYY-MM-DD` -> stars.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StarHistory(pub BTreeMap<String, BTreeMap<String, u64>>);

impl StarHistory {
    /// Record today's counts. A second call with the same `date` overwrites that day's value;
    /// other days are kept. Repositories missing from `meta` keep their old records.
    pub fn record(&mut self, date: &str, meta: &BTreeMap<String, RepoMeta>) {
        for (repo, repo_meta) in meta {
            self.0
                .entry(repo.to_lowercase())
                .or_default()
                .insert(date.to_string(), repo_meta.stars);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(entries: &[(&str, u64)]) -> BTreeMap<String, RepoMeta> {
        entries
            .iter()
            .map(|(repo, stars)| {
                (
                    repo.to_string(),
                    RepoMeta {
                        stars: *stars,
                        pushed_at: "2026-11-01T00:00:00Z".to_string(),
                        archived: false,
                        license: None,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn record_same_day_overwrites() {
        let mut history = StarHistory::default();
        history.record("2026-12-01", &meta(&[("owner/alpha", 10)]));
        history.record("2026-12-01", &meta(&[("owner/alpha", 12)]));
        assert_eq!(history.0["owner/alpha"].len(), 1);
        assert_eq!(history.0["owner/alpha"]["2026-12-01"], 12);
    }

    #[test]
    fn record_new_day_appends() {
        let mut history = StarHistory::default();
        history.record("2026-12-01", &meta(&[("owner/alpha", 12)]));
        history.record("2026-12-02", &meta(&[("owner/alpha", 15)]));
        assert_eq!(history.0["owner/alpha"]["2026-12-01"], 12);
        assert_eq!(history.0["owner/alpha"]["2026-12-02"], 15);
    }

    #[test]
    fn record_lowercases_repo() {
        let mut history = StarHistory::default();
        history.record("2026-12-01", &meta(&[("Owner/Alpha", 10)]));
        assert!(history.0.contains_key("owner/alpha"));
        assert!(!history.0.contains_key("Owner/Alpha"));
    }

    #[test]
    fn record_keeps_repos_missing_from_meta() {
        let mut history = StarHistory::default();
        history.record(
            "2026-12-01",
            &meta(&[("owner/alpha", 10), ("owner/beta", 5)]),
        );
        history.record("2026-12-02", &meta(&[("owner/alpha", 11)]));
        assert_eq!(history.0["owner/beta"]["2026-12-01"], 5);
        assert!(!history.0["owner/beta"].contains_key("2026-12-02"));
        assert_eq!(history.0["owner/alpha"]["2026-12-02"], 11);
    }
}
