use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Validity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<String>,
}

impl Validity {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn started(&self, at: i64) -> bool {
        self.valid_from.is_none_or(|from| from <= at)
    }

    pub fn expired(&self, at: i64) -> bool {
        self.valid_until.is_some_and(|until| until <= at)
    }

    pub fn or(self, fallback: Self) -> Self {
        Self {
            valid_from: self.valid_from.or(fallback.valid_from),
            valid_until: self.valid_until.or(fallback.valid_until),
            supersedes: self.supersedes.or(fallback.supersedes),
        }
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn iso_time(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms.rem_euclid(1000)
    )
}

pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim().trim_matches(['"', '\'']).trim_end_matches('Z');
    let (date, time) = text.split_once(['T', ' ']).unwrap_or((text, ""));
    let mut parts = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(1000..=9999).contains(&year) {
        return None;
    }
    let mut clock = time
        .split(':')
        .filter(|p| !p.is_empty())
        .map(str::parse::<f64>);
    let mut next = || clock.next().transpose().ok().map(Option::unwrap_or_default);
    let (h, m, s) = (next()?, next()?, next()?);
    if h >= 24.0 || m >= 60.0 || s >= 61.0 {
        return None;
    }
    Some(days_from_civil(year, month, day) * DAY_MS + ((h * 3600.0 + m * 60.0 + s) * 1000.0) as i64)
}

pub fn front_matter(text: &str) -> Validity {
    let mut lines = text.trim_start_matches('\u{FEFF}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Validity::default();
    }
    let mut v = Validity::default();
    for line in lines.take_while(|l| l.trim_end() != "---") {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['"', '\'']);
        match key.trim() {
            "valid_from" | "effective" | "effective_date" => v.valid_from = parse_time(value),
            "valid_until" | "expires" | "deprecated" | "sunset" => {
                v.valid_until = parse_time(value)
            }
            "supersedes" | "replaces" if !value.is_empty() => v.supersedes = Some(value.into()),
            _ => {}
        }
    }
    v
}

static TIME_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(as of|in|during|by|on|before|until|prior to)\s+(?:(?:[a-z][\w-]*\s+)?v?(\d+\.\d+(?:\.\d+)?)\b|(\d{4})(?:-(\d{2})-(\d{2}))?\b)",
    )
    .expect("time word regex")
});
static RELEASE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)^[#\s]*(?:version\s+|release\s+)?\[?v?(\d+\.\d+(?:\.\d+)?)\]?\s*(?:[-:\x{2013}\x{2014}]\s*)?\(?(\d{4}-\d{2}-\d{2})\)?",
    )
    .expect("release regex")
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeWord {
    At(i64),
    Release { version: String, before: bool },
}

impl TimeWord {
    pub fn resolve(&self, releases: &[(String, i64)]) -> Option<i64> {
        match self {
            Self::At(at) => Some(*at),
            Self::Release { version, before } => {
                let key = version_key(version);
                let day = releases.iter().find(|(v, _)| version_key(v) == key)?.1;
                Some(if *before { day - 1 } else { day + DAY_MS - 1 })
            }
        }
    }
}

fn version_key(version: &str) -> Vec<u64> {
    let mut parts: Vec<u64> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    while parts.len() > 1 && parts.last() == Some(&0) {
        parts.pop();
    }
    parts
}

pub fn time_word(question: &str) -> Option<TimeWord> {
    TIME_WORD.captures_iter(question).find_map(|c| {
        let before = matches!(
            c[1].to_lowercase().as_str(),
            "before" | "until" | "prior to"
        );
        if let Some(version) = c.get(2) {
            return Some(TimeWord::Release {
                version: version.as_str().into(),
                before,
            });
        }
        let year: i64 = c[3].parse().ok()?;
        if !(1970..=2100).contains(&year) {
            return None;
        }
        let (start, end) = match (c.get(4), c.get(5)) {
            (Some(m), Some(d)) => {
                let day = parse_time(&format!("{year}-{}-{}", m.as_str(), d.as_str()))?;
                (day, day + DAY_MS)
            }
            _ => (
                days_from_civil(year, 1, 1) * DAY_MS,
                days_from_civil(year + 1, 1, 1) * DAY_MS,
            ),
        };
        Some(TimeWord::At(if before { start - 1 } else { end - 1 }))
    })
}

pub fn release_dates(text: &str) -> Vec<(String, i64)> {
    RELEASE
        .captures_iter(text)
        .filter_map(|c| Some((c[1].to_string(), parse_time(&c[2])?)))
        .collect()
}

#[derive(Debug, Clone)]
pub struct Dated {
    pub document_id: String,
    pub uri: String,
    pub validity: Validity,
    pub first_seen: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Timeline {
    pub absent: HashSet<String>,
    pub expired: HashSet<String>,
    pub superseded: Vec<String>,
}

fn names(uri: &str, target: &str) -> bool {
    let target = target.trim_start_matches("./");
    uri == target || uri.ends_with(&format!("/{target}"))
}

impl Timeline {
    pub fn at(docs: &[Dated], at: i64) -> Self {
        Self::build(docs, at, true)
    }

    pub fn valid_at(docs: &[Dated], at: i64) -> Self {
        Self::build(docs, at, false)
    }

    fn build(docs: &[Dated], at: i64, seen: bool) -> Self {
        let mut t = Self::default();
        for d in docs {
            if (seen && d.first_seen > at) || !d.validity.started(at) {
                t.absent.insert(d.document_id.clone());
            } else {
                if d.validity.expired(at) {
                    t.expired.insert(d.document_id.clone());
                }
                if let Some(target) = &d.validity.supersedes {
                    t.superseded.push(target.clone());
                }
            }
        }
        t
    }

    pub fn is_empty(&self) -> bool {
        self.absent.is_empty() && self.expired.is_empty() && self.superseded.is_empty()
    }

    pub fn stale(&self, document_id: &str, uri: &str) -> bool {
        self.expired.contains(document_id) || self.superseded.iter().any(|s| names(uri, s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_round_trip_through_iso_text() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_time(1_763_251_200_123), "2025-11-16T00:00:00.123Z");
        assert_eq!(parse_time("2000-02-29"), Some(951_782_400_000));
        assert_eq!(parse_time("2025-11-16T00:00:00Z"), Some(1_763_251_200_000));
        assert_eq!(
            parse_time("2025-11-16 06:30"),
            Some(1_763_251_200_000 + 23_400_000)
        );
        assert_eq!(parse_time("\"2024-01-01\""), parse_time("2024-01-01"));
        assert_eq!(parse_time("soon"), None);
        assert_eq!(parse_time("2024-13-01"), None);
    }

    #[test]
    fn front_matter_fills_only_the_dates_it_states() {
        let v = front_matter(
            "---\ntitle: Limits\nvalid_from: 2024-01-01\nsupersedes: guide/limits-v1.md\n---\n# Limits\n",
        );
        assert_eq!(v.valid_from, parse_time("2024-01-01"));
        assert_eq!(v.valid_until, None);
        assert_eq!(v.supersedes.as_deref(), Some("guide/limits-v1.md"));
        assert!(front_matter("# No front matter\nvalid_from: 2024-01-01").is_empty());
        assert!(front_matter("---\nvalid_from: someday\n---").is_empty());
    }

    fn dated(id: &str, uri: &str, validity: Validity, first_seen: i64) -> Dated {
        Dated {
            document_id: id.into(),
            uri: uri.into(),
            validity,
            first_seen,
        }
    }

    #[test]
    fn a_timeline_separates_absent_expired_and_superseded_documents() {
        let docs = [
            dated("old", "docs/limits-v1.md", Validity::default(), 0),
            dated(
                "new",
                "docs/limits-v2.md",
                Validity {
                    valid_from: Some(100),
                    supersedes: Some("limits-v1.md".into()),
                    ..Default::default()
                },
                50,
            ),
            dated(
                "promo",
                "docs/promo.md",
                Validity {
                    valid_until: Some(80),
                    ..Default::default()
                },
                0,
            ),
            dated("late", "docs/late.md", Validity::default(), 500),
        ];
        let before = Timeline::at(&docs, 60);
        assert!(before.absent.contains("new") && before.absent.contains("late"));
        assert!(
            !before.stale("old", "docs/limits-v1.md") && !before.stale("promo", "docs/promo.md")
        );
        let after = Timeline::at(&docs, 200);
        assert!(after.stale("old", "docs/limits-v1.md") && after.stale("promo", "docs/promo.md"));
        assert!(!after.stale("new", "docs/limits-v2.md"));
        assert!(after.absent.contains("late") && !after.absent.contains("new"));
        assert!(!after.stale("x", "docs/other-limits-v1.md"));
        let valid = Timeline::valid_at(&docs, 60);
        assert!(!valid.absent.contains("late"));
    }

    #[test]
    fn questions_name_years_dates_and_releases() {
        let at = |q: &str| time_word(q);
        let end_2023 = parse_time("2024-01-01").map(|t| TimeWord::At(t - 1));
        assert_eq!(at("What was the retention policy as of 2023?"), end_2023);
        assert_eq!(at("how did borrowing work in 2023"), end_2023);
        assert_eq!(
            at("limits before 2022"),
            parse_time("2022-01-01").map(|t| TimeWord::At(t - 1))
        );
        assert_eq!(
            at("rules on 2024-03-05"),
            parse_time("2024-03-06").map(|t| TimeWord::At(t - 1))
        );
        assert_eq!(
            at("what changed before Rust 1.70?"),
            Some(TimeWord::Release {
                version: "1.70".into(),
                before: true
            })
        );
        assert_eq!(at("how do lifetimes work"), None);
        assert_eq!(at("store 4096 bytes in 1024 slots"), None);
    }

    #[test]
    fn releases_come_from_changelog_headings() {
        let text = "# Changelog\n\nVersion 1.70.0 (2023-06-01)\n==========\n\n## [1.69.0] - 2023-04-20\n- fixed 1.2 things on 2020-01-01\n";
        let releases = release_dates(text);
        assert_eq!(
            releases,
            [
                ("1.70.0".to_string(), parse_time("2023-06-01").unwrap()),
                ("1.69.0".to_string(), parse_time("2023-04-20").unwrap())
            ]
        );
        let before = TimeWord::Release {
            version: "1.70".into(),
            before: true,
        };
        assert_eq!(
            before.resolve(&releases),
            parse_time("2023-06-01").map(|t| t - 1)
        );
        let during = TimeWord::Release {
            version: "1.69".into(),
            before: false,
        };
        assert_eq!(
            during.resolve(&releases),
            parse_time("2023-04-21").map(|t| t - 1)
        );
        let unknown = TimeWord::Release {
            version: "3.2".into(),
            before: true,
        };
        assert_eq!(unknown.resolve(&releases), None);
    }
}
