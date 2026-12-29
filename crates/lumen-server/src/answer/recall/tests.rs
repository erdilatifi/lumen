use lumen_store::{Fact, FactKind, FactOrigin, FactStatus};

use super::{MOST_FACTS, MOST_WAYS, choose};

const NOW: i64 = 1_000;

fn fact(statement: &str) -> Fact {
    Fact {
        id: statement.into(),
        workspace_id: "w".into(),
        project_id: None,
        kind: FactKind::Fact,
        statement: statement.into(),
        level: 2,
        origin: FactOrigin::User,
        status: FactStatus::Active,
        replaced_by: None,
        valid_from: None,
        expires_at: None,
        confirmed_at: None,
        verified_at: None,
        created_by: "owner".into(),
        created_at: 1,
        updated_at: 1,
        local_only: false,
    }
}

fn chosen(facts: Vec<Fact>, question: &str) -> Vec<String> {
    choose(facts, question, NOW)
        .into_iter()
        .map(|fact| fact.statement)
        .collect()
}

#[test]
fn a_fact_about_the_question_is_used_and_an_unrelated_one_is_not() {
    let facts = vec![
        fact("The oven runs hot on Fridays"),
        fact("Vera feeds the cat"),
    ];
    assert_eq!(
        chosen(facts, "Why did the oven burn the bread?"),
        ["The oven runs hot on Fridays"]
    );
}

#[test]
fn a_way_of_answering_bears_on_every_question() {
    let facts = [
        FactKind::Instruction,
        FactKind::Preference,
        FactKind::WayOfWorking,
    ]
    .map(|kind| Fact {
        kind,
        ..fact(&format!("{kind:?}"))
    })
    .to_vec();
    assert_eq!(chosen(facts, "What time is it?").len(), 3);
}

#[test]
fn a_fact_that_is_not_confirmed_not_yet_or_no_longer_true_is_not_used() {
    let suggested = Fact {
        level: 1,
        ..fact("Oven suggested")
    };
    let later = Fact {
        valid_from: Some(NOW + 1),
        ..fact("Oven later")
    };
    let over = Fact {
        expires_at: Some(NOW),
        ..fact("Oven over")
    };
    let secret = fact("Oven password: hunter2");
    assert!(chosen(vec![suggested, later, over, secret], "oven").is_empty());
}

#[test]
fn at_most_ten_are_used_with_the_project_and_the_newest_first() {
    let mut facts: Vec<Fact> = (0..12)
        .map(|n| Fact {
            updated_at: n,
            ..fact(&format!("Oven note {n}"))
        })
        .collect();
    facts.push(Fact {
        project_id: Some("p".into()),
        ..fact("Oven of this project")
    });
    let found = chosen(facts, "oven");
    assert_eq!(found.len(), MOST_FACTS);
    assert_eq!(found[..2], ["Oven of this project", "Oven note 11"]);
}

fn instructions(count: usize) -> Vec<Fact> {
    (0..count)
        .map(|n| Fact {
            kind: FactKind::Instruction,
            ..fact(&format!("Rule {n}"))
        })
        .collect()
}

fn notes(count: usize) -> Vec<Fact> {
    (0..count)
        .map(|n| fact(&format!("Oven note {n}")))
        .collect()
}

fn rules(found: &[String]) -> usize {
    found.iter().filter(|s| s.starts_with("Rule")).count()
}

#[test]
fn facts_about_the_question_do_not_push_out_instructions() {
    let found = chosen([instructions(2), notes(12)].concat(), "oven");
    assert_eq!((found.len(), rules(&found)), (MOST_FACTS, 2));
    assert!(found[0].starts_with("Rule"), "{found:?}");
}

#[test]
fn instructions_do_not_push_out_facts_about_the_question() {
    let found = chosen([instructions(12), notes(12)].concat(), "oven");
    assert_eq!((found.len(), rules(&found)), (MOST_FACTS, MOST_WAYS));
}

#[test]
fn a_hundred_questions_each_get_their_useful_fact_and_no_useless_or_outdated_one() {
    let facts: Vec<Fact> = (0..100)
        .flat_map(|n| {
            [
                fact(&format!("item{n}x lives in the blue box")),
                fact(&format!("item{n}y lives in the red box")),
                Fact {
                    expires_at: Some(NOW),
                    ..fact(&format!("item{n}x lived in the attic"))
                },
            ]
        })
        .collect();
    for n in 0..100 {
        assert_eq!(
            chosen(facts.clone(), &format!("Where is item{n}x?")),
            [format!("item{n}x lives in the blue box")]
        );
    }
}
