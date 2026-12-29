use std::collections::HashSet;

use lumen_core::text::content_words;
use lumen_core::{Result, now_ms};
use lumen_store::{Fact, FactKind};

use super::scope::AnswerScope;
use crate::engine::Engine;
use crate::redaction::lines_with_a_secret;

const MOST_FACTS: usize = 10;
const MOST_WAYS: usize = 5;
const CONFIRMED: u8 = 2;

fn topics(text: &str) -> HashSet<String> {
    content_words(text)
        .into_iter()
        .map(|word| word.trim_end_matches('s').to_string())
        .collect()
}

fn holds(fact: &Fact, now: i64) -> bool {
    fact.level >= CONFIRMED
        && fact.valid_from.is_none_or(|from| from <= now)
        && fact.expires_at.is_none_or(|until| now < until)
        && lines_with_a_secret(&fact.statement).is_some_and(|lines| lines.is_empty())
}

fn always_bears(kind: FactKind) -> bool {
    matches!(
        kind,
        FactKind::Instruction | FactKind::Preference | FactKind::WayOfWorking
    )
}

fn choose(facts: Vec<Fact>, question: &str, now: i64) -> Vec<Fact> {
    let asked = topics(question);
    let mut found: Vec<(usize, Fact)> = facts
        .into_iter()
        .filter(|fact| holds(fact, now))
        .map(|fact| (topics(&fact.statement).intersection(&asked).count(), fact))
        .collect();
    found.sort_by_key(|(shared, fact)| {
        std::cmp::Reverse((
            *shared > 0,
            fact.project_id.is_some(),
            *shared,
            fact.updated_at,
        ))
    });
    let (mut ways, others): (Vec<Fact>, Vec<Fact>) = found
        .into_iter()
        .map(|(_, fact)| fact)
        .partition(|fact| always_bears(fact.kind));
    ways.truncate(MOST_FACTS);
    let room = MOST_FACTS - ways.len();
    let mut first: Vec<Fact> = others.into_iter().take(room.max(8)).collect();
    first.extend(ways);
    first.truncate(MOST_FACTS);
    first
}

impl Engine {
    pub(super) fn recall(&self, scope: &AnswerScope, question: &str) -> Result<Vec<Fact>> {
        Ok(choose(self.own_facts(scope)?, question, now_ms()))
    }
}

#[cfg(test)]
mod tests;
