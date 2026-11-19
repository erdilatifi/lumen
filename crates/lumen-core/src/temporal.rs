use std::collections::HashSet;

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
        let mut t = Self::default();
        for d in docs {
            if d.first_seen > at || !d.validity.started(at) {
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
    }
}
