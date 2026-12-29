use std::collections::HashMap;

use reqwest::header::WWW_AUTHENTICATE;
use reqwest::{Response, StatusCode};

const BLANK: [char; 2] = [' ', '\t'];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Challenge {
    pub metadata: Option<String>,
    pub scope: Option<String>,
}

pub(crate) fn challenge(response: &Response) -> Option<Challenge> {
    let values = response.headers().get_all(WWW_AUTHENTICATE).iter();
    let texts: Vec<&str> = values.filter_map(|value| value.to_str().ok()).collect();
    let mut fields = bearer(&texts.join(", "));
    let more_scope = fields
        .get("error")
        .is_some_and(|e| e == "insufficient_scope");
    match response.status() {
        StatusCode::UNAUTHORIZED => {}
        StatusCode::FORBIDDEN if more_scope => {}
        _ => return None,
    }
    Some(Challenge {
        metadata: fields.remove("resource_metadata"),
        scope: fields.remove("scope"),
    })
}

fn bearer(text: &str) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    let mut ours = false;
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches([' ', '\t', ',', '=', '"']);
        if rest.is_empty() {
            return fields;
        }
        let end = rest.find([' ', '\t', ',', '=', '"']).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        let Some(value) = after.trim_start_matches(BLANK).strip_prefix('=') else {
            ours = word.eq_ignore_ascii_case("bearer");
            rest = after;
            continue;
        };
        let (value, after) = field(value.trim_start_matches(BLANK));
        if ours {
            fields.entry(word.to_ascii_lowercase()).or_insert(value);
        }
        rest = after;
    }
}

fn field(text: &str) -> (String, &str) {
    let Some(quoted) = text.strip_prefix('"') else {
        let end = text.find([' ', '\t', ',']).unwrap_or(text.len());
        return (text[..end].to_owned(), &text[end..]);
    };
    let mut value = String::new();
    let mut chars = quoted.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return (value, &quoted[at + 1..]),
            '\\' => value.extend(chars.next().map(|(_, c)| c)),
            c => value.push(c),
        }
    }
    (value, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fields_of_the_bearer_challenge_are_read() {
        let fields = bearer(
            r#"Basic realm="a, Bearer scope=x", Bearer Scope="read \"all\"", error=invalid_token, scope="late", Digest scope="other", nonce=abc=="#,
        );
        assert_eq!(fields["scope"], r#"read "all""#);
        assert_eq!(fields["error"], "invalid_token");
        assert_eq!(fields.len(), 2);
    }

    #[test]
    fn spaces_around_the_sign_are_accepted() {
        let fields = bearer("Bearer scope = \"a b\" , error\t=\tinvalid_token, realm= x");
        assert_eq!(fields["scope"], "a b");
        assert_eq!(fields["error"], "invalid_token");
        assert_eq!(fields["realm"], "x");
    }

    #[test]
    fn a_broken_challenge_ends() {
        for text in [
            "Bearer",
            "Bearer =",
            "Bearer a = ",
            "Bearer a=\"",
            "Bearer a=\"\\",
            "=\"=,",
            "Bearer é=é",
        ] {
            assert!(bearer(text).len() <= 1, "{text}");
        }
    }
}
