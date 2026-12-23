use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use lumen_core::traits::TagSpan;
use lumen_core::{Error, Result};
use lumen_models::Tagger;

use super::names::{sign_word, tagged_names};
use super::spread::Value;
use super::{Found, RULES_VERSION, View, merge, refine, repeat, values};

pub const TAGGER_ENV: &str = "LUMEN_TAGGER";

struct Configured {
    tagger: Arc<dyn Tagger>,
    version: String,
}

fn load() -> std::result::Result<Option<Configured>, String> {
    let id = match std::env::var(TAGGER_ENV) {
        Ok(id) if !id.trim().is_empty() => id.trim().to_string(),
        Ok(_) | Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let tagger =
        lumen_models::load_tagger(&id, &lumen_models::models_dir()).map_err(|e| e.to_string())?;
    Ok(Some(Configured {
        version: named(tagger.as_ref()),
        tagger,
    }))
}

fn named(tagger: &dyn Tagger) -> String {
    let short: String = tagger.sha256().chars().take(8).collect();
    format!("{RULES_VERSION}+tagger@{short}")
}

fn current() -> Result<Option<&'static Configured>> {
    static CONFIGURED: OnceLock<std::result::Result<Option<Configured>, String>> = OnceLock::new();
    CONFIGURED
        .get_or_init(load)
        .as_ref()
        .map(Option::as_ref)
        .map_err(|e| {
            Error::Model(format!(
                "{TAGGER_ENV} names a tagger that cannot be loaded, so nothing is shared: {e}"
            ))
        })
}

pub fn configured() -> Result<Option<&'static dyn Tagger>> {
    Ok(current()?.map(|c| c.tagger.as_ref()))
}

pub fn version() -> Result<&'static str> {
    Ok(current()?.map_or(RULES_VERSION, |c| c.version.as_str()))
}

fn in_view(view: &View, tags: Vec<TagSpan>) -> Vec<TagSpan> {
    tags.into_iter()
        .map(|t| TagSpan {
            start: view.shown(t.start),
            end: view.shown(t.end),
            ..t
        })
        .filter(|t| t.start < t.end)
        .collect()
}

fn spread_names(
    views: &[View],
    tags: &[Vec<TagSpan>],
    tagged: &[Option<Vec<Found>>],
) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut repeated = Vec::new();
    let mut named = HashSet::new();
    for ((view, tags), found) in views.iter().zip(tags).zip(tagged) {
        let Some(found) = found else { continue };
        let names = tagged_names(view, tags, found);
        named.extend(
            names
                .iter()
                .flat_map(|f| view.text()[f.start..f.end].split(|c: char| !c.is_alphanumeric()))
                .map(str::to_lowercase),
        );
        repeated.extend(values(view.text(), found, &mut seen));
        repeated.extend(values(view.text(), &names, &mut seen));
    }
    repeated.retain(|v| {
        named.contains(&v.text.to_lowercase()) || matches!(sign_word(&v.text), Ok(false))
    });
    repeated
}

pub(super) fn add(
    tagger: &dyn Tagger,
    texts: &[&str],
    spans: &mut [Option<Vec<Found>>],
) -> Result<()> {
    let views: Vec<View> = texts.iter().map(|t| View::new(t)).collect();
    let mut tagged = Vec::with_capacity(texts.len());
    let mut in_views = Vec::with_capacity(texts.len());
    for (text, view) in texts.iter().zip(&views) {
        let tags = tagger
            .tag(text)
            .map_err(|e| Error::Model(format!("the tagger failed, so nothing is shared: {e}")))?;
        if tags
            .iter()
            .any(|t| t.start > t.end || text.get(t.start..t.end).is_none())
        {
            return Err(Error::Model(
                "the tagger returned a span outside the text, so nothing is shared".into(),
            ));
        }
        let tags = in_view(view, tags);
        tagged.push(refine(view, &tags).ok());
        in_views.push(tags);
    }
    let repeated = spread_names(&views, &in_views, &tagged);
    for ((view, found), slot) in views.iter().zip(tagged).zip(spans) {
        let (Some(mut all), Some(mut extra)) = (slot.take(), found) else {
            *slot = None;
            continue;
        };
        extra.extend(repeat(view.text(), &repeated));
        all.extend(extra.into_iter().filter(|f| f.start < f.end).map(|f| {
            let source = view.original(f.start, f.end);
            Found {
                start: source.start,
                end: source.end,
                ..f
            }
        }));
        *slot = Some(merge(all));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::redaction::Redactor;

    struct Names(&'static str, f32);

    impl Tagger for Names {
        fn id(&self) -> &str {
            "names"
        }

        fn sha256(&self) -> &str {
            "0123456789abcdef"
        }

        fn tag(&self, text: &str) -> Result<Vec<TagSpan>> {
            Ok(text
                .match_indices(self.0)
                .map(|(start, found)| TagSpan {
                    start,
                    end: start + found.len(),
                    label: "first_name".into(),
                    score: self.1,
                })
                .collect())
        }
    }

    struct Broken(bool);

    impl Tagger for Broken {
        fn id(&self) -> &str {
            "broken"
        }

        fn sha256(&self) -> &str {
            ""
        }

        fn tag(&self, text: &str) -> Result<Vec<TagSpan>> {
            match self.0 {
                true => Err(Error::Model("out of memory".into())),
                false => Ok(vec![TagSpan {
                    start: 0,
                    end: text.len() + 1,
                    label: "first_name".into(),
                    score: 1.0,
                }]),
            }
        }
    }

    fn redacted(tagger: Option<&dyn Tagger>, texts: &[&str]) -> Vec<String> {
        Redactor
            .redact_with(tagger, texts, &[], &mut BTreeMap::new())
            .unwrap()
    }

    #[test]
    fn a_tagger_only_adds_redactions() {
        let texts = [
            "Ünsal  wrote to xq@example.com — Vjollca agreed.",
            "Vjollca left.",
        ];
        let rules = redacted(None, &texts);
        assert!(rules[0].contains("Vjollca") && !rules[0].contains("xq@example.com"));

        assert_eq!(redacted(Some(&Names("nobody", 1.0)), &texts), rules);
        assert_eq!(redacted(Some(&Names("Vjollca", 0.5)), &texts), rules);
        assert_eq!(redacted(Some(&Names("example", 1.0)), &texts), rules);

        let both = redacted(Some(&Names("Vjollca agreed", 0.99)), &texts);
        assert!(!both[0].contains("Vjollca") && !both[0].contains("xq@example.com"));
        assert_eq!(both[0], "Ünsal  wrote to [EMAIL] — [NAME].");
        let one = redacted(Some(&Names("Vjollca", 0.99)), &texts);
        assert_eq!(one[1], "[NAME] left.");
    }

    #[test]
    fn a_tagger_that_fails_shares_nothing() {
        for (broken, message) in [(true, "out of memory"), (false, "outside the text")] {
            let error = Redactor
                .redact_with(Some(&Broken(broken)), &["Ünsal"], &[], &mut BTreeMap::new())
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(message) && error.contains("nothing is shared"),
                "{error}"
            );
        }
    }

    struct Tags(&'static [(&'static str, &'static str, &'static str)]);

    impl Tagger for Tags {
        fn id(&self) -> &str {
            "tags"
        }

        fn sha256(&self) -> &str {
            ""
        }

        fn tag(&self, text: &str) -> Result<Vec<TagSpan>> {
            Ok(self
                .0
                .iter()
                .filter(|(of, _, _)| *of == text)
                .map(|(_, part, label)| {
                    let start = text.find(part).unwrap();
                    TagSpan {
                        start,
                        end: start + part.len(),
                        label: (*label).into(),
                        score: 0.99,
                    }
                })
                .collect())
        }
    }

    #[test]
    fn a_name_joined_to_an_address_is_still_repeated() {
        const FIRST: &str = "ask John Smithers, Park Lane today";
        let tags = Tags(&[
            (FIRST, "John", "first_name"),
            (FIRST, "Smithers", "last_name"),
            (FIRST, "Park Lane", "street_address"),
        ]);
        assert_eq!(
            redacted(Some(&tags), &[FIRST, "then Smithers left the Lane"])[1],
            "then [NAME] left the Lane"
        );
    }

    #[test]
    fn a_street_or_company_word_is_repeated_only_when_tagged() {
        const STREET: &str = "we met on Hearn Street today";
        const HOLDINGS: &str = "call John Voss Holdings now";
        const PERSON: &str = "then Anna Hall came";
        let tags = Tags(&[
            (STREET, "Hearn", "last_name"),
            (HOLDINGS, "John", "first_name"),
            (PERSON, "Anna", "first_name"),
            (PERSON, "Hall", "last_name"),
        ]);
        let shown = redacted(
            Some(&tags),
            &[
                STREET,
                HOLDINGS,
                PERSON,
                "Hearn saw the Street and the Holdings by Hall",
            ],
        );
        assert_eq!(shown[3], "[NAME] saw the Street and the Holdings by [NAME]");
    }

    #[test]
    fn the_version_names_the_tagger() {
        assert_eq!(
            named(&Names("", 1.0)),
            format!("{RULES_VERSION}+tagger@01234567")
        );
    }
}
