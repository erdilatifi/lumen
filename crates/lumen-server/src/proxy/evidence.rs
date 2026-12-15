use std::collections::HashSet;
use std::str::FromStr;

use lumen_verify::format::{Passage, PassageInput};
use serde::Serialize;
use serde_json::Value;

const TAGS: [&str; 5] = ["context", "documents", "document", "sources", "source"];
const HEADINGS: [&str; 2] = ["context:", "sources:"];
const PASSAGE_CHARS: usize = 1200;

#[derive(Debug, Default, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub tool: usize,
    pub system: usize,
    pub context: usize,
    pub user: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub retrieved: usize,
    pub passages: usize,
    pub dropped: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Default, Clone)]
pub struct Provenance {
    pub trace_id: Option<String>,
    pub collection_id: Option<String>,
    pub collections: Vec<String>,
    pub citations: Vec<super::retrieval::Citation>,
}

pub struct Evidence {
    pub passages: Vec<PassageInput>,
    pub question: Option<String>,
    pub counts: Counts,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub tool: bool,
    pub system: bool,
    pub context: bool,
    pub user: bool,
    pub all: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            tool: true,
            system: true,
            context: true,
            user: false,
            all: false,
        }
    }
}

impl FromStr for Rule {
    type Err = String;

    fn from_str(list: &str) -> Result<Self, String> {
        let mut rule = Self {
            tool: false,
            system: false,
            context: false,
            user: false,
            all: false,
        };
        for kind in list.split(',').map(str::trim) {
            match kind.to_ascii_lowercase().as_str() {
                "tool" => rule.tool = true,
                "system" => rule.system = true,
                "context" => rule.context = true,
                "user" => rule.user = true,
                "all" => rule.all = true,
                _ => {
                    return Err(format!(
                        "unknown evidence kind `{kind}`; use tool, system, context, user or all"
                    ));
                }
            }
        }
        Ok(rule)
    }
}

pub fn text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn role(message: &Value) -> &str {
    message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn kind_of(role: &str) -> Option<&'static str> {
    match role {
        "tool" | "function" => Some("tool"),
        "system" | "developer" => Some("system"),
        "user" => Some("user"),
        _ => None,
    }
}

pub fn collect(messages: &[Value], rule: &Rule) -> Evidence {
    let last_user = messages
        .iter()
        .rposition(|m| role(m) == "user")
        .map(|i| text(messages[i].get("content").unwrap_or(&Value::Null)));
    let split = last_user.as_deref().map(context);
    let mut sources: Vec<(&'static str, String)> = Vec::new();
    for message in messages {
        let Some(kind) = kind_of(role(message)) else {
            continue;
        };
        let wanted = rule.all || (kind == "tool" && rule.tool) || (kind == "system" && rule.system);
        if wanted && (kind != "user" || rule.all) {
            sources.push((kind, text(message.get("content").unwrap_or(&Value::Null))));
        }
    }
    if !rule.all {
        if rule.context
            && let Some((blocks, _)) = &split
        {
            sources.extend(blocks.iter().map(|b| ("context", b.clone())));
        }
        if rule.user
            && let Some(user) = &last_user
        {
            sources.push(("user", user.clone()));
        }
    }
    let mut counts = Counts::default();
    let mut passages = Vec::new();
    for (kind, body) in sources {
        let k = match kind {
            "tool" => &mut counts.tool,
            "system" => &mut counts.system,
            "context" => &mut counts.context,
            _ => &mut counts.user,
        };
        *k += 1;
        let source = format!("{kind}:{k}");
        passages.extend(chunks(&body).into_iter().enumerate().map(|(p, text)| {
            PassageInput::Passage(Passage {
                id: format!("{source}.{}", p + 1),
                text,
                source: Some(source.clone()),
                revision: None,
                offset: None,
            })
        }));
    }
    counts.passages = passages.len();
    let question = split
        .map(|(_, rest)| rest.trim().to_string())
        .filter(|q| !q.is_empty());
    Evidence {
        passages,
        question,
        counts,
        provenance: Provenance::default(),
    }
}

pub fn select(evidence: &mut Evidence, answer: &str, limit: usize) -> Option<String> {
    let total = evidence.passages.len();
    if total <= limit {
        return None;
    }
    let wanted = tokens(answer);
    let mut ranked: Vec<(usize, usize)> = evidence
        .passages
        .iter()
        .enumerate()
        .map(|(i, p)| (overlap(&wanted, passage_text(p)), i))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let kept: HashSet<usize> = ranked.into_iter().take(limit).map(|(_, i)| i).collect();
    let mut index = 0;
    evidence.passages.retain(|_| {
        index += 1;
        kept.contains(&(index - 1))
    });
    evidence.counts.passages = limit;
    evidence.counts.dropped = total - limit;
    Some(format!(
        "evidence truncated: kept {limit} of {total} passages"
    ))
}

fn passage_text(passage: &PassageInput) -> &str {
    match passage {
        PassageInput::Text(text) => text,
        PassageInput::Passage(p) => &p.text,
    }
}

fn tokens(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn overlap(wanted: &HashSet<String>, passage: &str) -> usize {
    tokens(passage).intersection(wanted).count()
}

fn context(message: &str) -> (Vec<String>, String) {
    let (mut blocks, outside) = tagged(message);
    let mut rest = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    for line in outside.lines() {
        let trimmed = line.trim().to_lowercase();
        if HEADINGS.contains(&trimmed.as_str()) {
            blocks.extend(current.take().map(|b| b.join("\n")));
            current = Some(Vec::new());
        } else if trimmed.starts_with("question:") {
            blocks.extend(current.take().map(|b| b.join("\n")));
            rest.push(line);
        } else if let Some(block) = current.as_mut() {
            block.push(line);
        } else {
            rest.push(line);
        }
    }
    blocks.extend(current.map(|b| b.join("\n")));
    blocks.retain(|b| !b.trim().is_empty());
    (blocks, rest.join("\n"))
}

fn tagged(message: &str) -> (Vec<String>, String) {
    let lower = message.to_ascii_lowercase();
    let mut blocks = Vec::new();
    let mut outside = String::new();
    let mut cursor = 0;
    let mut scan = 0;
    while let Some(at) = lower[scan..].find('<').map(|i| scan + i) {
        let found = TAGS.iter().find_map(|name| {
            let end = opening(&lower, at, name)?;
            close(&lower, end, name).map(|(inner, after)| (end, inner, after))
        });
        match found {
            Some((start, inner, after)) => {
                outside.push_str(&message[cursor..at]);
                blocks.push(message[start..inner].to_string());
                cursor = after;
                scan = after;
            }
            None => scan = at + 1,
        }
    }
    outside.push_str(&message[cursor..]);
    (blocks, outside)
}

fn opening(lower: &str, at: usize, name: &str) -> Option<usize> {
    let rest = lower[at..].strip_prefix('<')?.strip_prefix(name)?;
    let next = rest.chars().next()?;
    if next == '>' {
        return Some(at + 1 + name.len() + 1);
    }
    if next.is_whitespace() {
        return rest.find('>').map(|i| at + 1 + name.len() + i + 1);
    }
    None
}

fn close(lower: &str, from: usize, name: &str) -> Option<(usize, usize)> {
    let closing = format!("</{name}>");
    let mut depth = 1;
    let mut scan = from;
    while let Some(at) = lower[scan..].find('<').map(|i| scan + i) {
        if lower[at..].starts_with(&closing) {
            depth -= 1;
            if depth == 0 {
                return Some((at, at + closing.len()));
            }
            scan = at + closing.len();
        } else if let Some(end) = opening(lower, at, name) {
            depth += 1;
            scan = end;
        } else {
            scan = at + 1;
        }
    }
    None
}

fn chunks(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in source.split("\n\n").map(str::trim) {
        if paragraph.is_empty() {
            continue;
        }
        if paragraph.chars().count() <= PASSAGE_CHARS {
            out.push(paragraph.to_string());
            continue;
        }
        let mut current = String::new();
        for sentence in sentences(paragraph) {
            if current.chars().count() + sentence.chars().count() > PASSAGE_CHARS
                && !current.is_empty()
            {
                out.push(std::mem::take(&mut current).trim().to_string());
            }
            if sentence.chars().count() > PASSAGE_CHARS {
                out.extend(hard(sentence));
            } else {
                current.push_str(sentence);
            }
        }
        if !current.trim().is_empty() {
            out.push(current.trim().to_string());
        }
    }
    out
}

fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?')
            && let Some(&(j, next)) = chars.peek()
            && next.is_whitespace()
        {
            out.push(&text[start..j]);
            start = j;
        }
    }
    out.push(&text[start..]);
    out.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

fn hard(sentence: &str) -> Vec<String> {
    let chars: Vec<char> = sentence.trim().chars().collect();
    chars
        .chunks(PASSAGE_CHARS)
        .map(|c| c.iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(evidence: &Evidence) -> Vec<String> {
        evidence
            .passages
            .iter()
            .map(|p| match p {
                PassageInput::Passage(p) => p.id.clone(),
                PassageInput::Text(_) => String::new(),
            })
            .collect()
    }

    fn texts(evidence: &Evidence) -> Vec<&str> {
        evidence.passages.iter().map(passage_text).collect()
    }

    fn user(content: &str) -> Vec<Value> {
        vec![json!({ "role": "user", "content": content })]
    }

    #[test]
    fn rule_parses_lists_and_rejects_unknown_kinds() {
        assert_eq!(Rule::from_str("tool,system,context"), Ok(Rule::default()));
        let rule: Rule = "Tool, context".parse().unwrap();
        assert!(rule.tool && rule.context && !rule.system);
        assert!("tool,bogus".parse::<Rule>().unwrap_err().contains("bogus"));
    }

    #[test]
    fn tags_with_attributes_and_mixed_case_become_sources() {
        let messages = user(
            "<Context id=\"a\">Paris is in France.</CONTEXT> Where is Paris? <documents>Rome is in Italy.</documents>",
        );
        let evidence = collect(&messages, &Rule::default());
        assert_eq!(ids(&evidence), ["context:1.1", "context:2.1"]);
        assert_eq!(
            texts(&evidence),
            ["Paris is in France.", "Rome is in Italy."]
        );
        assert_eq!(evidence.question.as_deref(), Some("Where is Paris?"));
        assert_eq!(evidence.counts.context, 2);
    }

    #[test]
    fn nested_tags_stay_inside_the_outer_block() {
        let messages =
            user("<source>outer <source>inner</source> tail</source><sources>x</sources>");
        let evidence = collect(&messages, &Rule::default());
        assert_eq!(texts(&evidence), ["outer <source>inner</source> tail", "x"]);
    }

    #[test]
    fn unclosed_tag_is_plain_text() {
        let messages = user("<context>never closed. What now?");
        let evidence = collect(&messages, &Rule::default());
        assert!(evidence.passages.is_empty());
        assert_eq!(
            evidence.question.as_deref(),
            Some("<context>never closed. What now?")
        );
    }

    #[test]
    fn headings_run_to_question_or_end() {
        let messages =
            user("Context:\nThe sky is blue.\n\nGrass is green.\nQuestion: what colour?");
        let evidence = collect(&messages, &Rule::default());
        assert_eq!(texts(&evidence), ["The sky is blue.", "Grass is green."]);
        assert_eq!(ids(&evidence), ["context:1.1", "context:1.2"]);
        assert_eq!(evidence.question.as_deref(), Some("Question: what colour?"));
        let open = collect(
            &user("Ask me.\n  SOURCES:  \nWater is wet."),
            &Rule::default(),
        );
        assert_eq!(texts(&open), ["Water is wet."]);
    }

    #[test]
    fn numbering_counts_per_kind_in_message_order() {
        let messages = vec![
            json!({ "role": "system", "content": "S one." }),
            json!({ "role": "tool", "content": "T one." }),
            json!({ "role": "assistant", "content": "ignored" }),
            json!({ "role": "developer", "content": [{ "type": "text", "text": "S two." }] }),
            json!({ "role": "function", "content": "T two." }),
            json!({ "role": "user", "content": "<context>C one.</context> q" }),
        ];
        let evidence = collect(&messages, &Rule::default());
        assert_eq!(
            ids(&evidence),
            [
                "system:1.1",
                "tool:1.1",
                "system:2.1",
                "tool:2.1",
                "context:1.1"
            ]
        );
        let tool_context: Rule = "tool,context".parse().unwrap();
        assert_eq!(
            ids(&collect(&messages, &tool_context)),
            ["tool:1.1", "tool:2.1", "context:1.1"]
        );
        let user_rule: Rule = "user".parse().unwrap();
        assert_eq!(ids(&collect(&messages, &user_rule)), ["user:1.1"]);
        let all: Rule = "all".parse().unwrap();
        assert_eq!(
            ids(&collect(&messages, &all)),
            [
                "system:1.1",
                "tool:1.1",
                "system:2.1",
                "tool:2.1",
                "user:1.1"
            ]
        );
    }

    #[test]
    fn long_sources_split_on_sentences_then_hard() {
        let sentence = format!("{}. ", "a".repeat(700));
        let paragraph = sentence.repeat(3);
        let parts = chunks(&paragraph);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.chars().count() <= PASSAGE_CHARS));
        let wall = "b".repeat(2500);
        let parts = chunks(&wall);
        assert_eq!(
            parts.iter().map(|p| p.chars().count()).collect::<Vec<_>>(),
            [1200, 1200, 100]
        );
    }

    #[test]
    fn selection_keeps_overlap_in_order_and_warns() {
        let body: String = (0..70)
            .map(|i| format!("Filler passage number {i}."))
            .chain(["The tower is 300 metres tall.".to_string()])
            .collect::<Vec<_>>()
            .join("\n\n");
        let messages = user(&format!("<context>{body}</context> How tall?"));
        let mut evidence = collect(&messages, &Rule::default());
        assert_eq!(evidence.passages.len(), 71);
        let warning = select(&mut evidence, "The tower is 330 metres tall.", 64);
        assert_eq!(
            warning.as_deref(),
            Some("evidence truncated: kept 64 of 71 passages")
        );
        assert_eq!(evidence.counts.dropped, 7);
        assert_eq!(evidence.counts.passages, 64);
        assert_eq!(
            texts(&evidence).last().copied(),
            Some("The tower is 300 metres tall.")
        );
        let order = ids(&evidence);
        let mut sorted = order.clone();
        sorted.sort_by_key(|id| id.rsplit('.').next().unwrap().parse::<usize>().unwrap());
        assert_eq!(order, sorted);
    }
}
