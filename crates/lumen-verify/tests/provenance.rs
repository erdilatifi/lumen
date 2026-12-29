use lumen_core::provenance::{DateKind, FileDate, FileOrigin, FileOwner, Provenance};
use lumen_verify::disagree::Passage;
use lumen_verify::provenance::{Statement, provenance};

const DEPOSIT: &str = "The deposit is 500 euros.";
const DAY_MS: i64 = 86_400_000;

fn origin(document: &str, day: i64, owner: Option<FileOwner>) -> FileOrigin {
    FileOrigin {
        document_id: document.into(),
        name: format!("{document}.md"),
        date: FileDate::new(DateKind::Changed, day * DAY_MS),
        owner,
    }
}

fn rests_on(documents: &[&'static str]) -> [Statement<'static>; 1] {
    [Statement {
        text: DEPOSIT.into(),
        documents: documents.to_vec(),
    }]
}

fn passages() -> [Passage<'static>; 2] {
    [
        Passage {
            document: "contract",
            text: DEPOSIT,
        },
        Passage {
            document: "mail",
            text: "The deposit\nis 700 euros.",
        },
    ]
}

#[test]
fn both_files_are_named_with_their_own_dates() {
    let origins = [origin("contract", 0, None), origin("mail", 31, None)];
    let found = provenance(&origins, &rests_on(&["contract"]), &passages());
    let said: Vec<_> = found
        .disagreements
        .iter()
        .flat_map(|d| [&d.first, &d.second])
        .map(|s| (s.name.as_str(), s.date, s.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("contract.md", FileDate::new(DateKind::Changed, 0), DEPOSIT),
            (
                "mail.md",
                FileDate::new(DateKind::Changed, 31 * DAY_MS),
                "The deposit is 700 euros."
            ),
        ]
    );
}

#[test]
fn a_sentence_says_so_only_when_every_file_under_it_is_from_others() {
    let others = Some(FileOwner::Others);
    let mine = Some(FileOwner::Mine);
    for (contract, mail, said) in [
        (others, others, true),
        (others, mine, false),
        (others, None, false),
        (mine, mine, false),
    ] {
        let origins = [origin("contract", 0, contract), origin("mail", 0, mail)];
        let found = provenance(&origins, &rests_on(&["contract", "mail"]), &[]);
        assert_eq!(
            !found.only_from_others.is_empty(),
            said,
            "{contract:?} {mail:?}"
        );
    }
}

#[test]
fn an_answer_without_a_checked_sentence_has_no_provenance() {
    let origins = [origin("contract", 0, Some(FileOwner::Others))];
    assert_eq!(
        provenance(&origins, &[], &passages()),
        Provenance::default()
    );
}
