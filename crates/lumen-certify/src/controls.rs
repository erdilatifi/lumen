const NUMBER_WORDS: [&str; 13] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve",
];
const NEGATIONS: [&str; 2] = ["not", "never"];
const AUXILIARIES: [&str; 8] = ["is", "are", "was", "were", "can", "will", "does", "do"];

pub fn edit(sentence: &str) -> Option<String> {
    bump_number(sentence)
        .or_else(|| bump_number_word(sentence))
        .or_else(|| remove_negation(sentence))
        .or_else(|| insert_negation(sentence))
}

pub fn control_count(answers: usize, share: f64) -> usize {
    (share * answers as f64 / (1.0 - share)).floor() as usize
}

pub fn bump_number(sentence: &str) -> Option<String> {
    let bytes = sentence.as_bytes();
    let start = bytes.iter().position(u8::is_ascii_digit)?;
    let end = start
        + bytes[start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
    let value: u128 = sentence[start..end].parse().ok()?;
    Some(format!(
        "{}{}{}",
        &sentence[..start],
        value + 1,
        &sentence[end..]
    ))
}

fn words(sentence: &str) -> Vec<(usize, &str)> {
    let is_word = |c: char| c.is_alphanumeric() || c == '\'';
    let mut found = Vec::new();
    let mut start = None;
    for (i, c) in sentence.char_indices().chain([(sentence.len(), ' ')]) {
        match (start, is_word(c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                found.push((s, &sentence[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    found
}

pub fn bump_number_word(sentence: &str) -> Option<String> {
    words(sentence).into_iter().find_map(|(start, word)| {
        let lower = word.to_lowercase();
        let index = NUMBER_WORDS.iter().position(|w| *w == lower)?;
        let next = NUMBER_WORDS[(index + 1) % NUMBER_WORDS.len()];
        let replacement = if word.starts_with(char::is_uppercase) {
            capitalise(next)
        } else {
            next.to_string()
        };
        Some(splice(sentence, start, word.len(), &replacement))
    })
}

pub fn remove_negation(sentence: &str) -> Option<String> {
    words(sentence).into_iter().find_map(|(start, word)| {
        NEGATIONS.contains(&word.to_lowercase().as_str()).then(|| {
            let end = (start + word.len() + 1).min(sentence.len());
            splice(sentence, start, end - start, "")
        })
    })
}

pub fn insert_negation(sentence: &str) -> Option<String> {
    words(sentence).into_iter().find_map(|(start, word)| {
        AUXILIARIES
            .contains(&word.to_lowercase().as_str())
            .then(|| splice(sentence, start + word.len(), 0, " not"))
    })
}

fn splice(sentence: &str, start: usize, len: usize, with: &str) -> String {
    format!("{}{}{}", &sentence[..start], with, &sentence[start + len..])
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digit_number_goes_up_by_one() {
        assert_eq!(
            edit("Rust 1.75 added it in 2023.").as_deref(),
            Some("Rust 2.75 added it in 2023.")
        );
    }

    #[test]
    fn a_number_word_changes() {
        assert_eq!(
            edit("Three threads share it.").as_deref(),
            Some("Four threads share it.")
        );
    }

    #[test]
    fn a_negation_is_removed_before_one_is_inserted() {
        assert_eq!(
            edit("The value is never moved.").as_deref(),
            Some("The value is moved.")
        );
        assert_eq!(
            edit("The value is moved.").as_deref(),
            Some("The value is not moved.")
        );
    }

    #[test]
    fn a_sentence_with_nothing_to_change_is_skipped() {
        assert_eq!(edit("Ownership moves values."), None);
    }

    #[test]
    fn the_control_count_keeps_the_share() {
        assert_eq!(control_count(400, 0.2), 100);
        assert_eq!(control_count(400, 0.1), 44);
        let c = control_count(337, 0.173);
        assert!(c as f64 <= 0.173 * (337 + c) as f64);
        assert!((c + 1) as f64 > 0.173 * (337 + c + 1) as f64);
    }
}
