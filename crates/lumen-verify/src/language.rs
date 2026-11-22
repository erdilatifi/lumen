pub const ENGLISH_FUNCTION_WORDS: [&str; 50] = [
    "the", "of", "and", "to", "a", "in", "is", "it", "that", "for", "on", "was", "with", "as",
    "be", "by", "at", "this", "are", "or", "from", "not", "but", "have", "an", "they", "which",
    "you", "were", "has", "had", "their", "we", "can", "if", "all", "will", "there", "been", "one",
    "would", "more", "when", "its", "so", "no", "do", "than", "other", "into",
];

pub const OTHER_FUNCTION_WORDS: [&str; 49] = [
    "der", "das", "und", "ist", "nicht", "ein", "eine", "mit", "auf", "für", "den", "dem", "des",
    "sich", "auch", "el", "la", "los", "las", "del", "que", "por", "para", "con", "una", "es",
    "se", "les", "le", "du", "et", "est", "une", "pas", "pour", "dans", "qui", "sur", "il", "di",
    "che", "per", "della", "non", "sono", "um", "os", "não", "uma",
];

const MIN_LETTERS: usize = 20;
const MAX_FOREIGN_SCRIPT: f64 = 0.3;
const MIN_WORDS: usize = 12;
const MIN_ENGLISH_SHARE: f64 = 0.05;

pub fn is_english(text: &str, tag: Option<&str>) -> bool {
    if let Some(tag) = tag {
        let primary = tag.split(['-', '_']).next().unwrap_or_default();
        return primary.eq_ignore_ascii_case("en");
    }
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let foreign = letters.iter().filter(|c| !latin(**c)).count();
    if letters.len() >= MIN_LETTERS && foreign as f64 > MAX_FOREIGN_SCRIPT * letters.len() as f64 {
        return false;
    }
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.len() < MIN_WORDS {
        return true;
    }
    let count = |list: &[&str]| words.iter().filter(|w| list.contains(&w.as_str())).count();
    let english = count(&ENGLISH_FUNCTION_WORDS);
    let other = count(&OTHER_FUNCTION_WORDS);
    (english as f64) >= MIN_ENGLISH_SHARE * words.len() as f64 && other <= english
}

fn latin(c: char) -> bool {
    matches!(c as u32, 0..=0x024F | 0x1E00..=0x1EFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_lists_and_tags_are_pinned() {
        assert_eq!(ENGLISH_FUNCTION_WORDS.len(), 50);
        assert_eq!(OTHER_FUNCTION_WORDS.len(), 49);
        assert!(is_english("x", Some("en-GB")));
        assert!(is_english("x", Some("EN_us")));
        assert!(!is_english("The cache is flushed.", Some("de")));
        assert!(is_english("Short.", None));
        assert!(is_english(
            "The cache is flushed to the disk when the server stops and all of the data is kept.",
            None
        ));
        assert!(!is_english(
            "Der Cache wird geleert, wenn der Server stoppt, und die Daten werden auf der Festplatte gespeichert.",
            None
        ));
    }
}
