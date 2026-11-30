use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::site::{RepoMeta, SiteTool};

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

/// Days of the star trend line (the end day included).
pub const TREND_DAYS: i64 = 30;
/// How many tools the "Rising this week" box shows.
pub const RISING_MAX: usize = 10;

/// The two record days a weekly gain is the difference of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GainWindow {
    /// Start day, `YYYY-MM-DD` (normally 7 days before `to`).
    pub from: String,
    /// End day, `YYYY-MM-DD`: the newest date anywhere in the history.
    pub to: String,
}

/// Days since 1970-01-01 of `YYYY-MM-DD`; `None` unless it is a real calendar date.
fn parse_day(date: &str) -> Option<i64> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let part = date.get(r)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month_len = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if d < 1 || d > month_len {
        return None;
    }
    // days-from-civil (Howard Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// `YYYY-MM-DD` of a day count made by [`parse_day`].
fn format_day(days: i64) -> String {
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `MM/DD` of a `YYYY-MM-DD` day (empty when it is not a date).
pub fn month_day(date: &str) -> String {
    match parse_day(date) {
        Some(_) => format!("{}/{}", &date[5..7], &date[8..10]),
        None => String::new(),
    }
}

/// The start day of the 30-day trend that ends at `to` and has `len` values
/// (the values run without a gap up to `to`).
pub fn trend_start(to: &str, len: usize) -> Option<String> {
    let end = parse_day(to)?;
    Some(format_day(end - (len as i64 - 1).max(0)))
}

/// `+1,210` for a gain, `0`, or `-12` for a loss.
pub fn format_gain(gain: i64) -> String {
    let digits = gain.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    match gain {
        0 => out,
        g if g > 0 => format!("+{out}"),
        _ => format!("-{out}"),
    }
}

/// Points of a 60 x 18 sparkline for `values` (oldest first): x spreads the values evenly
/// over 0..60; y runs from 17 (the window's minimum) to 1 (its maximum), each tool scaled to
/// its own min..max, so only the shape is comparable. A flat line sits at y = 9.
/// `None` for fewer than 2 values.
pub fn sparkline_points(values: &[u64]) -> Option<String> {
    if values.len() < 2 {
        return None;
    }
    const W: f64 = 60.0;
    const TOP: f64 = 1.0;
    const BOTTOM: f64 = 17.0;
    let min = *values.iter().min()?;
    let max = *values.iter().max()?;
    let last = (values.len() - 1) as f64;
    let num = |v: f64| {
        let s = format!("{v:.1}");
        s.strip_suffix(".0").map_or(s.clone(), str::to_string)
    };
    let points: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = W * i as f64 / last;
            let y = if min == max {
                (TOP + BOTTOM) / 2.0
            } else {
                BOTTOM - (BOTTOM - TOP) * (v - min) as f64 / (max - min) as f64
            };
            format!("{},{}", num(x), num(y))
        })
        .collect();
    Some(points.join(" "))
}

/// The top [`RISING_MAX`] tools with a gain of at least 1, biggest gain first (ties: name, A-Z).
/// Eleventh place and below are not part of the result.
pub fn rising(tools: &[SiteTool]) -> Vec<&SiteTool> {
    let mut up: Vec<&SiteTool> = tools
        .iter()
        .filter(|t| t.stars_gain.is_some_and(|g| g >= 1))
        .collect();
    up.sort_by(|a, b| {
        b.stars_gain
            .cmp(&a.stars_gain)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    up.truncate(RISING_MAX);
    up
}

impl StarHistory {
    /// The window of the weekly gain.
    ///
    /// End day = the newest date anywhere in the history (shared by all tools).
    /// Start day = of the record dates that are 7 to 10 days before the end day, the newest
    /// one (normally exactly 7 days before). When no record date is 7 to 10 days before the
    /// end day, there is no window: no tool has a gain and there is no rising box.
    pub fn window(&self) -> Option<GainWindow> {
        let days: BTreeSet<i64> = self
            .0
            .values()
            .flat_map(|by_day| by_day.keys())
            .filter_map(|d| parse_day(d))
            .collect();
        let end = *days.last()?;
        let start = days.range(end - 10..=end - 7).next_back()?;
        Some(GainWindow {
            from: format_day(*start),
            to: format_day(end),
        })
    }

    fn series(&self, repo: &str) -> Option<&BTreeMap<String, u64>> {
        self.0.get(&repo.to_lowercase())
    }

    /// Stars gained by `repo` in `window`: its count on the end day minus its count on the
    /// start day. It is the difference of two records; nothing is summed. `None` when the
    /// repository has no record on either day. Negative when it lost stars.
    pub fn gain(&self, repo: &str, window: &GainWindow) -> Option<i64> {
        let by_day = self.series(repo)?;
        let from = *by_day.get(&window.from)?;
        let to = *by_day.get(&window.to)?;
        Some(to as i64 - from as i64)
    }

    /// The star counts of the 30 days ending at `to` (inclusive), oldest first, one value per
    /// day, at most 30 values. A day without a record takes the previous day's value; days
    /// before the repository's first record in those 30 days are skipped, so the line starts
    /// later. Fewer than 2 values means there is no line.
    pub fn trend(&self, repo: &str, to: &str) -> Vec<u64> {
        let (Some(by_day), Some(end)) = (self.series(repo), parse_day(to)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut current = None;
        for day in end - (TREND_DAYS - 1)..=end {
            if let Some(v) = by_day.get(&format_day(day)) {
                current = Some(*v);
            }
            if let Some(v) = current {
                out.push(v);
            }
        }
        out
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

    fn hist(entries: &[(&str, &[(&str, u64)])]) -> StarHistory {
        StarHistory(
            entries
                .iter()
                .map(|(repo, days)| {
                    (
                        repo.to_string(),
                        days.iter().map(|(d, n)| (d.to_string(), *n)).collect(),
                    )
                })
                .collect(),
        )
    }

    fn win(from: &str, to: &str) -> GainWindow {
        GainWindow {
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn day_arithmetic_round_trips() {
        for d in ["2026-11-30", "2026-12-31", "2028-02-29", "2026-03-01"] {
            assert_eq!(format_day(parse_day(d).unwrap()), d);
        }
        assert_eq!(
            parse_day("2026-12-01").unwrap() - parse_day("2026-11-24").unwrap(),
            7
        );
        assert!(parse_day("2026-02-29").is_none());
        assert!(parse_day("2026-13-01").is_none());
        assert!(parse_day("2026-1-01").is_none());
    }

    #[test]
    fn window_is_exactly_seven_days() {
        let h = hist(&[(
            "o/a",
            &[("2026-11-24", 1), ("2026-11-25", 2), ("2026-12-01", 9)],
        )]);
        assert_eq!(h.window(), Some(win("2026-11-24", "2026-12-01")));
    }

    #[test]
    fn window_uses_the_eighth_day_when_the_seventh_is_missing() {
        let h = hist(&[(
            "o/a",
            &[("2026-11-23", 1), ("2026-11-21", 1), ("2026-12-01", 9)],
        )]);
        assert_eq!(h.window(), Some(win("2026-11-23", "2026-12-01")));
    }

    #[test]
    fn window_takes_the_newest_of_seven_to_ten_days() {
        let h = hist(&[(
            "o/a",
            &[
                ("2026-11-21", 1),
                ("2026-11-22", 1),
                ("2026-11-26", 1),
                ("2026-12-01", 9),
            ],
        )]);
        // 11/26 is only 5 days before: not a start day. 11/22 is 9 days before and the newest allowed.
        assert_eq!(h.window(), Some(win("2026-11-22", "2026-12-01")));
    }

    #[test]
    fn window_none_when_records_are_older_than_ten_days() {
        let h = hist(&[("o/a", &[("2026-11-10", 1), ("2026-12-01", 9)])]);
        assert_eq!(h.window(), None);
        assert_eq!(StarHistory::default().window(), None);
    }

    #[test]
    fn end_day_is_shared_by_all_tools() {
        let h = hist(&[
            ("o/a", &[("2026-11-24", 1), ("2026-12-01", 5)]),
            ("o/b", &[("2026-11-24", 1), ("2026-11-30", 5)]),
        ]);
        let w = h.window().unwrap();
        assert_eq!(w.to, "2026-12-01");
        assert_eq!(h.gain("o/a", &w), Some(4));
        // b has no record on the end day.
        assert_eq!(h.gain("o/b", &w), None);
    }

    #[test]
    fn gain_is_a_difference_and_is_case_insensitive() {
        let h = hist(&[(
            "o/a",
            &[
                ("2026-11-24", 100),
                ("2026-11-27", 900),
                ("2026-12-01", 130),
            ],
        )]);
        let w = h.window().unwrap();
        assert_eq!(h.gain("O/A", &w), Some(30));
    }

    #[test]
    fn gain_none_for_a_tool_added_within_seven_days() {
        let h = hist(&[
            ("o/a", &[("2026-11-24", 1), ("2026-12-01", 5)]),
            ("o/new", &[("2026-11-28", 7), ("2026-12-01", 9)]),
        ]);
        let w = h.window().unwrap();
        assert_eq!(h.gain("o/new", &w), None);
        assert_eq!(h.gain("o/missing", &w), None);
    }

    #[test]
    fn gain_can_be_negative() {
        let h = hist(&[("o/a", &[("2026-11-24", 50), ("2026-12-01", 42)])]);
        let w = h.window().unwrap();
        assert_eq!(h.gain("o/a", &w), Some(-8));
    }

    #[test]
    fn trend_drops_records_older_than_thirty_days() {
        // 2026-12-01 minus 29 days is 2026-11-02.
        let h = hist(&[(
            "o/a",
            &[
                ("2026-11-01", 1),
                ("2026-11-02", 2),
                ("2026-11-03", 3),
                ("2026-12-01", 9),
            ],
        )]);
        let t = h.trend("o/a", "2026-12-01");
        assert_eq!(t.len(), 30);
        assert_eq!(t[0], 2);
        assert_eq!(*t.last().unwrap(), 9);
    }

    #[test]
    fn trend_fills_a_gap_with_the_previous_day() {
        let h = hist(&[("o/a", &[("2026-11-28", 10), ("2026-11-30", 14)])]);
        let t = h.trend("o/a", "2026-11-30");
        assert_eq!(t, vec![10, 10, 14]);
    }

    #[test]
    fn trend_starts_at_the_first_record() {
        let h = hist(&[("o/a", &[("2026-11-29", 3), ("2026-11-30", 4)])]);
        assert_eq!(h.trend("o/a", "2026-11-30"), vec![3, 4]);
        assert!(h.trend("o/none", "2026-11-30").is_empty());
        assert_eq!(trend_start("2026-11-30", 2).as_deref(), Some("2026-11-29"));
    }

    #[test]
    fn sparkline_needs_two_values() {
        assert_eq!(sparkline_points(&[]), None);
        assert_eq!(sparkline_points(&[5]), None);
    }

    #[test]
    fn sparkline_flat_is_a_horizontal_line_in_the_middle() {
        assert_eq!(sparkline_points(&[7, 7, 7]).unwrap(), "0,9 30,9 60,9");
    }

    #[test]
    fn sparkline_scales_to_its_own_min_and_max() {
        // min at the bottom (y 17), max at the top (y 1), x over 0..60.
        assert_eq!(
            sparkline_points(&[100, 150, 200]).unwrap(),
            "0,17 30,9 60,1"
        );
        assert_eq!(sparkline_points(&[10, 11]).unwrap(), "0,17 60,1");
    }

    #[test]
    fn gain_formatting() {
        assert_eq!(format_gain(1210), "+1,210");
        assert_eq!(format_gain(5), "+5");
        assert_eq!(format_gain(0), "0");
        assert_eq!(format_gain(-1234567), "-1,234,567");
    }

    #[test]
    fn rising_keeps_the_top_ten_with_a_gain() {
        let mk = |name: &str, gain: Option<i64>| SiteTool {
            id: name.to_lowercase(),
            name: name.into(),
            url: String::new(),
            repo: None,
            summary: crate::model::Lang {
                en: String::new(),
                ja: String::new(),
            },
            pricing: crate::model::Pricing::Free,
            open_source: true,
            platforms: vec![],
            tags: vec![],
            added: "2026-11-01".into(),
            links: Default::default(),
            stars: None,
            pushed_at: None,
            archived: false,
            favicon: None,
            stars_gain: gain,
            stars_trend: vec![],
        };
        let mut tools: Vec<SiteTool> = (0..12)
            .map(|i| mk(&format!("T{i:02}"), Some(10 + i)))
            .collect();
        tools.push(mk("Zero", Some(0)));
        tools.push(mk("Down", Some(-3)));
        tools.push(mk("None", None));
        tools.push(mk("Tie", Some(21)));
        let names: Vec<&str> = rising(&tools).iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names.len(), 10);
        // gain 21: T11 and Tie tie, so by name.
        assert_eq!(&names[..2], ["T11", "Tie"]);
        assert!(!names.contains(&"Zero") && !names.contains(&"Down") && !names.contains(&"None"));
        // 13 tools have a gain of at least 1; 11th place and below are cut.
        assert!(!names.contains(&"T00"));
    }
}
