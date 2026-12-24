use lumen_llm::{Catalogue, Day, PriceUnit};

const SHIPPED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../configs/model-catalogue.yaml"
));

const HANDMADE: &str = "
models:
  - provider: handmade
    model: handmade-1
    description: A made-up model.
    price: {currency: EUR, unit: million_tokens, input: 1, output: 2}
    longest_input_tokens: 1000
    data_note: Nothing is kept.
    data_source: https://handmade.invalid/data
    checked: 2024-01-31
    source: https://handmade.invalid/models
";

fn day(text: &str) -> Day {
    text.parse().unwrap()
}

#[test]
fn the_shipped_catalogue_loads_with_a_source_and_a_date_for_every_entry() {
    let catalogue = Catalogue::parse(SHIPPED).unwrap();
    assert!(!catalogue.models.is_empty());
    for entry in &catalogue.models {
        assert!(entry.source.starts_with("https://"), "{}", entry.model);
        assert!(entry.checked >= day("2026-12-23"), "{}", entry.model);
        assert_eq!(entry.price.unit, PriceUnit::MillionTokens);
        assert_eq!(
            catalogue.find(&entry.provider, &entry.model),
            Some(entry),
            "{}",
            entry.model
        );
    }
    assert_eq!(catalogue.find("handmade", "handmade-1"), None);
}

#[test]
fn a_price_is_fresh_for_sixty_days_from_the_day_it_was_checked() {
    let catalogue = Catalogue::parse(HANDMADE).unwrap();
    let entry = &catalogue.models[0];
    for (today, old) in [
        ("2023-12-31", true),
        ("2024-01-30", true),
        ("2024-01-31", false),
        ("2024-03-31", false),
        ("2024-04-01", true),
        ("2025-01-31", true),
    ] {
        assert_eq!(entry.price_is_old(day(today)), old, "{today}");
    }
}

#[test]
fn sixty_days_are_counted_across_a_new_year_and_a_short_february() {
    for (checked, fresh, old) in [
        ("2025-12-31", "2026-03-01", "2026-03-02"),
        ("2023-12-31", "2024-02-29", "2024-03-01"),
    ] {
        let catalogue = Catalogue::parse(&HANDMADE.replace("2024-01-31", checked)).unwrap();
        let entry = &catalogue.models[0];
        assert!(!entry.price_is_old(day(fresh)), "{fresh}");
        assert!(entry.price_is_old(day(old)), "{old}");
    }
}

#[test]
fn only_real_dates_are_read() {
    for text in [
        "2026-02-29",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "2026-1-1",
        "0000-01-01",
        "today",
        "",
    ] {
        assert!(text.parse::<Day>().is_err(), "{text}");
    }
    assert_eq!(String::from(day("2024-02-29")), "2024-02-29");
}

#[test]
fn an_incomplete_entry_is_refused() {
    for (from, to) in [
        ("    source: https://handmade.invalid/models\n", ""),
        ("    checked: 2024-01-31\n", ""),
        ("https://handmade.invalid/models", "http://handmade.invalid"),
        ("https://handmade.invalid/data", "somewhere"),
        ("currency: EUR", "currency: euro"),
        ("input: 1,", "input: -1,"),
        ("input: 1,", "input: .nan,"),
        ("tokens: 1000", "tokens: 0"),
        ("A made-up model.", "''"),
        ("data_note", "datanote"),
    ] {
        assert!(HANDMADE.contains(from), "{from}");
        assert!(
            Catalogue::parse(&HANDMADE.replace(from, to)).is_err(),
            "{from} -> {to}"
        );
    }
}

#[test]
fn a_model_listed_twice_is_refused() {
    let entry = HANDMADE.trim_start().strip_prefix("models:\n").unwrap();
    let error = Catalogue::parse(&format!("models:\n{entry}{entry}")).unwrap_err();
    assert!(error.to_string().contains("listed twice"), "{error}");
}
