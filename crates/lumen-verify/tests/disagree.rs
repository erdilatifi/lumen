use lumen_verify::disagree::{Passage, conflict, disagreements};

const DISAGREE: [(&str, &str); 20] = [
    ("The deposit is 500 euros.", "The deposit is 700 euros."),
    (
        "The notice period is 30 days.",
        "The notice period is 14 days.",
    ),
    (
        "The rent amounts to 900 EUR per month.",
        "The rent is 950 EUR per month.",
    ),
    ("The warranty lasts 2 years.", "The warranty lasts 3 years."),
    ("The team has 12 members.", "The team has 15 members."),
    (
        "The discount is 10% on every order.",
        "The discount is 15% on every order.",
    ),
    (
        "Backups are kept for 90 days.",
        "Backups are kept for 30 days.",
    ),
    (
        "The contract ends on 31 March 2027.",
        "The contract ends on 30 June 2027.",
    ),
    (
        "The launch is planned for 2027-02-01.",
        "The launch is planned for 2027-04-15.",
    ),
    ("The office opens at 9:00.", "The office opens at 8:30."),
    (
        "The project lead is Anna Berg.",
        "The project lead is Tom Reed.",
    ),
    (
        "The weekly meeting takes place on Monday.",
        "The weekly meeting takes place on Thursday.",
    ),
    (
        "The service runs on version 2.4.1.",
        "The service runs on version 3.0.0.",
    ),
    (
        "The upload limit is 25 MB per file.",
        "The upload limit is 50 MB per file.",
    ),
    (
        "Remote work is allowed on all days.",
        "Remote work is not allowed on all days.",
    ),
    (
        "Travel costs are included in the price.",
        "Travel costs are excluded in the price.",
    ),
    (
        "A second signature is required.",
        "A second signature is optional.",
    ),
    ("The machine weighs 80 kg.", "The machine weighs 95 kg."),
    ("The free trial lasts 14 days.", "The trial lasts 30 days."),
    (
        "Support answers within 24 hours.",
        "Support answers within 48 hours.",
    ),
];

const AGREE: [(&str, &str); 20] = [
    (
        "The deposit is 500 euros.",
        "The deposit amounts to 500 EUR.",
    ),
    (
        "The notice period is 2 weeks.",
        "The notice period is 14 days.",
    ),
    (
        "The basic plan costs 10 euros.",
        "The large plan costs 20 euros.",
    ),
    ("Anna Berg works in Berlin.", "Tom Reed works in Berlin."),
    (
        "The Berlin office has a kitchen.",
        "The Paris office has a kitchen.",
    ),
    ("Room 12 has a projector.", "Room 14 has a projector."),
    (
        "In 2023 the revenue was 5 million euros.",
        "In 2024 the revenue was 6 million euros.",
    ),
    ("The rent is 900 euros.", "The parking rent is 90 euros."),
    (
        "The notice period is 30 days.",
        "The notice period is 90 days for managers.",
    ),
    (
        "The contract ends on 31 March 2027.",
        "The contract ends on 2027-03-31.",
    ),
    ("The team has about 12 members.", "The team has 15 members."),
    (
        "Remote work is allowed on all days.",
        "Remote work is allowed on all days.",
    ),
    (
        "Visitors are not allowed in the lab.",
        "Dogs are allowed in the garden.",
    ),
    ("The deposit is 500 euros.", "The rent is 900 euros."),
    ("The office opens at 9:00.", "The canteen opens at 11:30."),
    ("The machine weighs 80 kg.", "The machine costs 95 euros."),
    ("Version 2 supports Windows.", "Version 3 supports Windows."),
    (
        "The contract ends in March 2027.",
        "The contract ends on 31 March 2027.",
    ),
    ("A second signature is required.", "A stamp is optional."),
    (
        "Refunds are possible within 30 days.",
        "Refunds are possible.",
    ),
];

#[test]
fn twenty_pairs_that_disagree_are_found_in_both_directions() {
    let missed: Vec<_> = DISAGREE
        .iter()
        .filter(|(a, b)| !conflict(a, b) || !conflict(b, a))
        .collect();
    assert!(missed.is_empty(), "{missed:#?}");
}

#[test]
fn pairs_that_can_both_be_true_stay_silent() {
    let wrong: Vec<_> = AGREE
        .iter()
        .filter(|(a, b)| conflict(a, b) || conflict(b, a))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn only_a_disagreement_about_the_answer_is_named_and_only_once() {
    let passages = [
        Passage {
            document: "contract",
            text: "The deposit is 500 euros. The office opens at 9:00.",
        },
        Passage {
            document: "mail",
            text: "Keys are at the desk. The office opens at 8:30. The deposit is 700 euros.",
        },
        Passage {
            document: "mail",
            text: "The deposit is 700 euros.",
        },
    ];
    let found = disagreements(
        &["The deposit is 500 euros.", "So the deposit is 500 euros."],
        &passages,
    );
    let [only] = found.as_slice() else {
        panic!("{found:#?}");
    };
    assert_eq!(only.first.document, "contract");
    assert_eq!(only.first.sentence, "The deposit is 500 euros.");
    assert_eq!(only.second.document, "mail");
    assert_eq!(only.second.sentence, "The deposit is 700 euros.");
    assert!(disagreements(&["Keys are at the desk."], &passages).is_empty());
}

#[test]
fn two_points_on_which_the_same_two_files_differ_are_both_named() {
    let passages = [
        Passage {
            document: "contract",
            text: "The deposit is 500 euros. The notice period is 30 days.",
        },
        Passage {
            document: "mail",
            text: "The deposit is 700 euros. The notice period is 14 days.",
        },
    ];
    let found = disagreements(
        &["The deposit is 500 euros.", "The notice period is 30 days."],
        &passages,
    );
    let named: Vec<&str> = found.iter().map(|d| d.second.sentence.as_str()).collect();
    assert_eq!(
        named,
        ["The deposit is 700 euros.", "The notice period is 14 days."]
    );
}

#[test]
fn one_file_that_contradicts_itself_is_not_two_files() {
    let passages = ["The deposit is 500 euros.", "The deposit is 700 euros."].map(|text| Passage {
        document: "contract",
        text,
    });
    assert!(disagreements(&["The deposit is 500 euros."], &passages).is_empty());
}

#[test]
fn a_number_that_only_names_a_thing_is_not_a_value() {
    let (second, third) = ("Step 2 is optional.", "Step 3 is optional.");
    assert!(!conflict(second, third) && !conflict(third, second));
}
