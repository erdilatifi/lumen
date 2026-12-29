use std::path::Path;

use lumen_llm::EXTERNAL_PROGRAMS;

#[test]
fn a_program_is_on_only_with_a_saved_confirmation() {
    let saved = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/confirmations");
    for program in EXTERNAL_PROGRAMS.iter().filter(|p| p.enabled) {
        let file = saved.join(format!("{}.md", program.id));
        assert!(file.is_file(), "{} is on without {file:?}", program.name);
    }
}

#[test]
fn the_settings_card_names_exactly_the_programs_that_are_off() {
    let card = include_str!("../../../web/src/components/other-programs.tsx");
    for program in &EXTERNAL_PROGRAMS {
        let named = card.contains(&format!("\"{}\"", program.name));
        assert_eq!(named, !program.enabled, "{}", program.name);
    }
}
