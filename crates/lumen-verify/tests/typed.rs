use lumen_core::events::{Contradiction, EvidenceSpan};
use lumen_verify::typed::{ALL, Glossary, GlossaryError, check};

fn span(text: &str) -> EvidenceSpan {
    EvidenceSpan {
        source_tag: "S1".into(),
        document_id: "doc".into(),
        revision: 1,
        start: 0,
        end: text.len(),
        text: text.into(),
        score: 1.0,
    }
}

fn typed(claim: &str, evidence: &[&str]) -> Option<Contradiction> {
    typed_with(claim, evidence, &Glossary::default())
}

fn typed_with(claim: &str, evidence: &[&str], glossary: &Glossary) -> Option<Contradiction> {
    let spans: Vec<EvidenceSpan> = evidence.iter().map(|t| span(t)).collect();
    check(claim, &spans, glossary, &ALL)
}

#[test]
fn numbers_fire_on_a_changed_count_and_hold_on_formats_and_hedges() {
    assert_eq!(
        typed(
            "The library exposes 35 public functions.",
            &["The library exposes 38 public functions."]
        ),
        Some(Contradiction::Number)
    );
    for (claim, evidence) in [
        (
            "The index stores 2 million documents.",
            "The index stores 2,000,000 documents.",
        ),
        (
            "The project has more than 300 contributors.",
            "The project has 327 contributors.",
        ),
        (
            "The council has seven members.",
            "The council has 7 members.",
        ),
    ] {
        assert_eq!(typed(claim, &[evidence]), None, "{claim}");
    }
}

#[test]
fn units_fire_within_a_dimension_and_convert_scales() {
    assert_eq!(
        typed(
            "The nightly job takes 15 hours.",
            &["The nightly job takes 15 minutes."]
        ),
        Some(Contradiction::Unit)
    );
    assert_eq!(
        typed(
            "The cache holds 1 GiB of entries.",
            &["The cache holds 1024 MiB of entries."]
        ),
        None
    );
    assert_eq!(
        typed(
            "The warranty lasts 1 year.",
            &["The warranty lasts 12 months."]
        ),
        None
    );
}

#[test]
fn a_claim_value_inside_an_evidence_range_holds() {
    assert_eq!(
        typed(
            "The buffer needs 3 MB of memory.",
            &["The buffer needs 2 to 4 MB of memory."]
        ),
        None
    );
    assert_eq!(
        typed(
            "The buffer needs 6 MB of memory.",
            &["The buffer needs 2 to 4 MB of memory."]
        ),
        Some(Contradiction::Number)
    );
}

#[test]
fn heads_decide_which_numbers_are_rivals() {
    let claim = "The server spawns 4 worker threads.";
    assert_eq!(
        typed(
            claim,
            &["The server spawns 8 worker threads and 4 I/O handles."]
        ),
        Some(Contradiction::Number)
    );
    assert_eq!(
        typed(
            claim,
            &["The server spawns 8 threads per core and 4 worker threads."]
        ),
        None
    );
}

#[test]
fn dates_fire_on_a_changed_component_and_hold_across_formats() {
    assert_eq!(
        typed(
            "The project launched in March 2020.",
            &["The project launched in May 2020."]
        ),
        Some(Contradiction::Date)
    );
    assert_eq!(
        typed(
            "The outage began on 2020-01-05.",
            &["The outage began on 5 January 2020."]
        ),
        None
    );
}

#[test]
fn bare_years_count_after_a_preposition_and_editions_are_versions() {
    assert_eq!(
        typed(
            "The company was founded in 1998.",
            &["The company was founded in 2001."]
        ),
        Some(Contradiction::Date)
    );
    assert_eq!(
        typed(
            "The 2019 edition added a chapter on testing.",
            &["The 2021 edition added a chapter on testing."]
        ),
        Some(Contradiction::Version)
    );
}

#[test]
fn versions_fire_on_a_changed_release_and_hold_on_a_coarser_one() {
    assert_eq!(
        typed(
            "The site runs WordPress 6.2.",
            &["The site runs WordPress 6.4 on a shared host."]
        ),
        Some(Contradiction::Version)
    );
    assert_eq!(
        typed(
            "The tool requires Python 3.12.",
            &["The tool requires Python 3.12.1."]
        ),
        None
    );
    assert_eq!(
        typed(
            "The build uses Python 3.12.",
            &["The build uses Rust 1.75 and Python."]
        ),
        None
    );
}

#[test]
fn identifiers_fire_on_a_swapped_name_and_hold_on_separators() {
    assert_eq!(
        typed(
            "Call `spawn_local` to run the future.",
            &["Call `spawn_blocking` to run the future."]
        ),
        Some(Contradiction::Identifier)
    );
    assert_eq!(
        typed(
            "The helper calls std::fs::read on the path.",
            &["The helper calls `std::fs::read()` on the path."]
        ),
        None
    );
    assert_eq!(
        typed(
            "The function read_manifest loads the project file.",
            &["Call read_manifest to load the project file. The write_manifest function saves it."]
        ),
        None
    );
}

#[test]
fn identifiers_with_digits_are_not_numbers() {
    assert_eq!(
        typed(
            "The compiler reports error E0425 for this call.",
            &["The compiler reports error E0433 for this call."]
        ),
        Some(Contradiction::Identifier)
    );
}

#[test]
fn entities_fire_on_one_swapped_name_and_hold_on_a_shorter_form() {
    assert_eq!(
        typed(
            "The bridge was designed by Gustave Eiffel.",
            &["The bridge was designed by John Roebling."]
        ),
        Some(Contradiction::Entity)
    );
    assert_eq!(
        typed(
            "The bridge was designed by Eiffel.",
            &["The bridge was designed by Gustave Eiffel."]
        ),
        None
    );
}

#[test]
fn unrelated_evidence_never_fires() {
    assert_eq!(
        typed(
            "The library exposes 35 public functions.",
            &["Lifetimes ensure that 38 references stay valid."]
        ),
        None
    );
}

#[test]
fn the_glossary_makes_aliases_equal() {
    let claim = "The office moved to the Big Apple.";
    let evidence = ["The office moved to New York."];
    assert_eq!(typed(claim, &evidence), Some(Contradiction::Entity));
    let glossary = Glossary::parse("# aliases\nBig Apple\tNew York\n").unwrap();
    assert_eq!(typed_with(claim, &evidence, &glossary), None);
    assert!(matches!(
        Glossary::parse("no tab here"),
        Err(GlossaryError::Line { line: 1 })
    ));
}
