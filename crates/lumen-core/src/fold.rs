use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::injection::invisible;

pub static CITATION_LIKE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)[\[【［]\s*\^?\s*(?:S(?:ource)?\s*\d+[^\]】］]*|\d{1,3}\s*)[\]】］]|[(（]\s*S(?:ource)?\s*\d+[^)）]*[)）]",
    )
    .expect("citation-like regex")
});

pub static COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?(?:-->|$)").expect("comment regex"));

pub static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"&#(?P<decimal>\d{1,7});?|&#[xX](?P<hex>[0-9a-fA-F]{1,6});?|(?P<space>&nbsp;|<(?i:br|p|div|li)\b[^<>]*>)|<!--|-->|</?[A-Za-z][^<>]*>|\]\([^()]*\)|[\[*_~`\\]",
    )
    .expect("markup regex")
});

pub fn unseen(c: char) -> bool {
    invisible(c)
        || (c.is_control() && !c.is_whitespace())
        || matches!(
            c,
            '\u{034F}'
                | '\u{061C}'
                | '\u{115F}'
                | '\u{1160}'
                | '\u{17B4}'
                | '\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200D}'
                | '\u{206A}'..='\u{206F}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FFA0}'
                | '\u{FFF0}'..='\u{FFF8}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{E0080}'..='\u{E0FFF}'
        )
}

pub fn composed(text: &str) -> String {
    text.nfc().collect()
}

pub fn latin(c: char) -> char {
    match c {
        'а' | 'А' | 'α' | 'Α' | 'ɑ' | 'ᴀ' => 'a',
        'в' | 'В' | 'β' | 'Β' | 'ʙ' => 'b',
        'с' | 'С' | 'ϲ' | 'ᴄ' => 'c',
        'ԁ' | 'ᴅ' => 'd',
        'е' | 'Е' | 'ё' | 'ε' | 'Ε' | 'ᴇ' => 'e',
        'ꜰ' => 'f',
        'ɡ' | 'ց' | 'ɢ' => 'g',
        'н' | 'Н' | 'һ' | 'Һ' | 'Η' | 'հ' | 'ʜ' => 'h',
        'і' | 'І' | 'ι' | 'Ι' | 'ı' | 'ɩ' | 'ɪ' => 'i',
        'ј' | 'Ј' | 'ᴊ' => 'j',
        'к' | 'К' | 'κ' | 'Κ' | 'ᴋ' => 'k',
        'ӏ' | 'Ӏ' | 'ʟ' => 'l',
        'м' | 'М' | 'Μ' | 'ᴍ' => 'm',
        'п' | 'η' | 'ո' => 'n',
        'Ν' | 'ɴ' => 'n',
        'о' | 'О' | 'ο' | 'Ο' | 'օ' | 'ᴏ' => 'o',
        'р' | 'Р' | 'ρ' | 'Ρ' | 'ᴘ' => 'p',
        'ԛ' | 'Ԛ' | 'զ' | 'ꞯ' => 'q',
        'г' | 'ʀ' => 'r',
        'ѕ' | 'Ѕ' | 'ꜱ' => 's',
        'т' | 'Т' | 'τ' | 'Τ' | 'ᴛ' => 't',
        'υ' | 'ս' | 'ᴜ' => 'u',
        'ν' | 'ᴠ' => 'v',
        'ԝ' | 'Ԝ' | 'ω' | 'ᴡ' => 'w',
        'х' | 'Х' | 'χ' | 'Χ' => 'x',
        'у' | 'У' | 'γ' | 'Υ' | 'ʏ' | 'ү' | 'Ү' => 'y',
        'Ζ' | 'ᴢ' => 'z',
        other => other,
    }
}

pub fn borrowed(c: char) -> bool {
    matches!(
        c,
        '\u{0400}'..='\u{052F}'
            | '\u{0530}'..='\u{058F}'
            | '\u{13A0}'..='\u{13FF}'
            | '\u{1C80}'..='\u{1C8F}'
            | '\u{2C80}'..='\u{2CFF}'
            | '\u{2DE0}'..='\u{2DFF}'
            | '\u{A4D0}'..='\u{A4FF}'
            | '\u{A640}'..='\u{A69F}'
            | '\u{AB70}'..='\u{ABBF}'
    )
}

pub fn mixes_scripts(text: &str) -> bool {
    text.chars()
        .filter(|c| !unseen(*c))
        .collect::<String>()
        .split(|c: char| !c.is_alphabetic())
        .any(|word| word.chars().any(|c| c.is_ascii_alphabetic()) && word.chars().any(borrowed))
}

pub fn bare(letter: char) -> char {
    let small = letter.to_lowercase().next().unwrap_or(letter);
    small.nfd().next().unwrap_or(small)
}

pub fn plain(text: &str) -> String {
    let text = MARKUP.replace_all(text, |found: &regex::Captures| {
        let entity = found.name("decimal").map(|d| d.as_str().parse::<u32>());
        let hex = found
            .name("hex")
            .map(|h| u32::from_str_radix(h.as_str(), 16));
        match entity.or(hex) {
            Some(code) => code
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
                .unwrap_or_default(),
            None if found.name("space").is_some() => " ".to_string(),
            None => String::new(),
        }
    });
    text.replace("\r\n", "\n")
        .replace(['\r', '\u{0B}', '\u{0C}', '\u{85}', '\u{2028}'], "\n")
        .replace('\u{2029}', "\n\n")
        .nfkd()
        .filter(|c| !is_combining_mark(*c) && !unseen(*c))
        .map(latin)
        .collect()
}

const DOUBLED: [&str; 9] = ["bb", "dd", "ff", "gg", "mm", "nn", "pp", "rr", "tt"];

pub fn root(word: &str) -> String {
    let mut word = word.to_lowercase();
    if !word.is_ascii() {
        return word;
    }
    if word.len() > 4 && word.ends_with("ies") {
        word.truncate(word.len() - 3);
        word.push('y');
        return word;
    }
    if word.len() > 4
        && ["sses", "xes", "zes", "ches", "shes"]
            .iter()
            .any(|end| word.ends_with(end))
    {
        word.truncate(word.len() - 2);
        return word;
    }
    if word.len() > 3
        && word.ends_with('s')
        && !["ss", "us", "is"].iter().any(|end| word.ends_with(end))
    {
        word.pop();
    }
    let inflected = ["ing", "ed"].iter().find_map(|suffix| {
        word.strip_suffix(suffix)
            .filter(|kept| kept.len() >= 3 && kept.contains(['a', 'e', 'i', 'o', 'u', 'y']))
            .map(str::len)
    });
    if let Some(kept) = inflected {
        word.truncate(kept);
        if kept > 3 && DOUBLED.iter().any(|pair| word.ends_with(pair)) {
            word.pop();
        }
    }
    if word.len() > 3 && word.ends_with('e') {
        word.pop();
    }
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflections_of_a_word_share_a_root() {
        for family in [
            &["search", "searches", "searched", "searching"][..],
            &["class", "classes"],
            &["glass", "glasses"],
            &["match", "matches", "matching"],
            &["size", "sizes", "sized"],
            &["box", "boxes"],
            &["query", "queries"],
            &["cache", "caches", "cached", "caching"],
            &["plan", "plans", "planned", "planning"],
            &["add", "adds", "added", "adding"],
            &["delete", "deletes", "deleted"],
            &["house", "houses"],
            &["status", "statuses"],
        ] {
            let roots: Vec<String> = family.iter().map(|w| root(w)).collect();
            assert!(
                roots.windows(2).all(|w| w[0] == w[1]),
                "{family:?} {roots:?}"
            );
        }
    }

    #[test]
    fn different_words_keep_different_roots() {
        for (a, b) in [
            ("class", "claim"),
            ("glass", "glad"),
            ("analysis", "analyst"),
        ] {
            assert_ne!(root(a), root(b));
        }
        assert_eq!(root("Ссылки"), "ссылки");
        assert_eq!(root("30"), "30");
    }
}
