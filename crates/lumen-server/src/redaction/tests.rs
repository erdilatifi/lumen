use std::collections::BTreeMap;

use super::{Kind, RULES_VERSION, Redactor, hide};

fn kinds(text: &str) -> Vec<(String, Kind)> {
    Redactor
        .spans(&[text], &[])
        .remove(0)
        .expect("checked")
        .into_iter()
        .map(|f| (text[f.start..f.end].to_string(), f.kind))
        .collect()
}

fn redact(texts: &[&str], terms: &[&str]) -> (Vec<String>, BTreeMap<String, usize>) {
    let terms: Vec<String> = terms.iter().map(|t| t.to_string()).collect();
    let mut counts = BTreeMap::new();
    let out = Redactor.redact(texts, &terms, &mut counts);
    (out, counts)
}

#[test]
fn every_shape_and_cue_finds_its_value() {
    for (text, value, kind) in [
        (
            "use sk-abcdefghijkl12 now",
            "sk-abcdefghijkl12",
            Kind::Secret,
        ),
        ("passphrase = correcthorse", "correcthorse", Kind::Secret),
        ("Bearer abc.def-123 was sent", "abc.def-123", Kind::Secret),
        (
            "hash a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6 seen",
            "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6",
            Kind::Secret,
        ),
        ("see www.example.com/ana.", "www.example.com/ana", Kind::Url),
        ("see example.org/ana now", "example.org/ana", Kind::Url),
        ("open users/ana.lee now", "users/ana.lee", Kind::Url),
        ("to ana@example.org now", "ana@example.org", Kind::Email),
        (
            "to ana [at] example [dot] org now",
            "ana [at] example [dot] org",
            Kind::Email,
        ),
        ("to ana.lee@ and more", "ana.lee@", Kind::Email),
        ("at 10[.]12[.]0[.]7 now", "10[.]12[.]0[.]7", Kind::Ip),
        (
            "at fe80::1ff:fe23:4567 now",
            "fe80::1ff:fe23:4567",
            Kind::Ip,
        ),
        (
            "to DE88 3704 0044 0532 0130 00 now",
            "DE88 3704 0044 0532 0130 00",
            Kind::Iban,
        ),
        ("on 555 01 99 now", "555 01 99", Kind::Number),
        ("file 3624/06 was read", "3624/06", Kind::Id),
        ("as AB-12345 now", "AB-12345", Kind::Id),
        ("as INV-204-337 now", "INV-204-337", Kind::Id),
        ("as K204-33771 now", "K204-33771", Kind::Id),
        ("as QQ 12 34 56 C now", "QQ 12 34 56 C", Kind::Id),
        ("as RSSMRA85T10A562S now", "RSSMRA85T10A562S", Kind::Id),
        ("hey @ana_lee now", "@ana_lee", Kind::Handle),
        ("saw Judge Okafor there", "Okafor", Kind::Name),
        ("date of birth: 4 March 1987", "4 March 1987", Kind::Date),
        ("born on 1987-03-04 here", "1987-03-04", Kind::Date),
        ("dob 1987-03-04 00:00:00 here", "1987-03-04", Kind::Date),
        ("born March 4th, 1987 here", "March 4th, 1987", Kind::Date),
        ("debit: 4417 was lost", "4417", Kind::Id),
        ("tax id: 55-19 was used", "55-19", Kind::Id),
        ("badge no. 7731 was lost", "7731", Kind::Id),
        ("call 555-019 today", "555-019", Kind::Phone),
        ("source ip fe80:0:12 seen", "fe80:0:12", Kind::Ip),
        ("logged in as mokafor77 today", "mokafor77", Kind::Handle),
        ("the pin is tulip!9x today", "tulip!9x", Kind::Secret),
        ("mailbox ana.okafor is full", "ana.okafor", Kind::Email),
        ("Name: Mira van Dongelen", "Mira van Dongelen", Kind::Name),
        ("Address: Kestrel Rise", "Kestrel Rise", Kind::Address),
        (
            "to 12 Kestrel Rise, Leeds LS1 4AP now",
            "12 Kestrel Rise, Leeds LS1 4AP",
            Kind::Address,
        ),
        (
            "at Lindenweg 12, 10115 Berlin now",
            "Lindenweg 12, 10115 Berlin",
            Kind::Address,
        ),
        (
            "at Lindenweg 7 1011 Delft now",
            "Lindenweg 7 1011 Delft",
            Kind::Address,
        ),
    ] {
        assert_eq!(kinds(text), [(value.to_string(), kind)], "{text}");
    }
}

#[test]
fn ordinary_text_beside_the_same_words_is_left_alone() {
    for text in [
        "The account grew in 2019 and the card was new.",
        "The licence dates from 2021.",
        "The client runs version 2.14.3 today.",
        "The ticket was closed on 2026-10-21.",
        "Call volume rose by 12 percent.",
        "The record of 2026-10-21T14:05:09Z was kept.",
        "Case opened 2026-10-21 14:05:09.1234567 here.",
        "Ticket 2026-10-21T14:05:09+02:00 closed.",
        "2026-10-21 14:05:09,123 server ready",
        "Payment of €1,250,000.00 was made.",
        "The pump cost $4300000 last year.",
        "Sales reached 1,200,000 units.",
        "The host was kind and the server was slow.",
        "The key point is clear.",
        "She was born in Leeds.",
        "The user guide is long.",
        "A copy was sent on Monday.",
        "The name of the pump is Falcon.",
        "He moved to Leeds.",
        "Form 10/2 has 48 pages.",
        "The ratio is 3/4 in both cases.",
        "The judge ruled at 10:45:12.",
        "Room 12 has 40 seats.",
        "Hearn Holdings opened Kestrel Street in 1998.",
        "The secret garden is a novel.",
    ] {
        assert_eq!(kinds(text), [], "{text}");
    }
}

#[test]
fn a_labelled_value_is_hidden_whether_or_not_its_checksum_holds() {
    assert_eq!(
        kinds("card: 4111 1111 1111 1112."),
        [("4111 1111 1111 1112".to_string(), Kind::Number)]
    );
    assert_eq!(
        kinds("card: 4111 1111 1111 1111."),
        [("4111 1111 1111 1111".to_string(), Kind::Card)]
    );
}

#[test]
fn a_uuid_is_not_called_a_secret() {
    assert_eq!(
        kinds("Job 0f8fad5b-d9cb-469f-a165-70867728950e failed"),
        [(
            "0f8fad5b-d9cb-469f-a165-70867728950e".to_string(),
            Kind::Uuid
        )]
    );
}

#[test]
fn hidden_characters_and_wide_digits_do_not_hide_a_value() {
    for (text, value, kind) in [
        (
            "to an\u{200b}a@exam\u{ad}ple.org now",
            "an\u{200b}a@exam\u{ad}ple.org",
            Kind::Email,
        ),
        (
            "to DE89\u{a0}3704\u{a0}0044\u{a0}0532\u{a0}0130\u{a0}00 now",
            "DE89\u{a0}3704\u{a0}0044\u{a0}0532\u{a0}0130\u{a0}00",
            Kind::Iban,
        ),
        (
            "to \u{ff10}\u{ff12}\u{ff10} \u{ff17}\u{ff19}\u{ff14}\u{ff16} \u{ff10}\u{ff19}\u{ff15}\u{ff18} now",
            "\u{ff10}\u{ff12}\u{ff10} \u{ff17}\u{ff19}\u{ff14}\u{ff16} \u{ff10}\u{ff19}\u{ff15}\u{ff18}",
            Kind::Phone,
        ),
        ("😀 é @ana_lee", "@ana_lee", Kind::Handle),
    ] {
        assert_eq!(kinds(text), [(value.to_string(), kind)], "{text}");
    }
}

#[test]
fn a_name_in_a_quote_is_hidden_in_the_claim() {
    let (out, counts) = redact(
        &[
            "Okafor approved the pump and Mira agreed.",
            "Name: Mira Okafor\nThe pump was approved.",
        ],
        &[],
    );
    assert_eq!(out[0], "[NAME] approved the pump and [NAME] agreed.");
    assert_eq!(out[1], "Name: [NAME]\nThe pump was approved.");
    assert_eq!(counts, BTreeMap::from([("name".to_string(), 3)]));
}

#[test]
fn a_value_beside_a_timestamp_is_hidden() {
    for (text, value) in [
        ("2026-10-21 14:05:09 5551234 joined", "5551234"),
        ("2026-10-21 14:05:09, 44171234 joined", "44171234"),
        ("card 4417 2026-10-21 14:05:09 failed", "4417"),
        ("at ref 5551234 2026-10-21 14:05 failed", "5551234"),
        (
            "see example.org/ana?at=2026-10-21T14:05 now",
            "example.org/ana",
        ),
        ("by @anna_lee-2026-10-21 14:05:09 here", "anna_lee"),
    ] {
        let (out, _) = redact(&[text], &[]);
        assert!(!out[0].contains(value), "{text} -> {}", out[0]);
    }
}

#[test]
fn a_value_after_a_comma_is_hidden() {
    for (text, value) in [
        ("id,44171234,joined", "44171234"),
        ("7,44171234,joined", "44171234"),
        ("a,b,4417 1234,c", "4417 1234"),
        ("row,441-71234", "441-71234"),
        ("3,441-7123,open", "441-7123"),
        ("3,(441) 7123,open", "(441) 7123"),
        ("x,+44171234", "+44171234"),
        ("1,200 44171234", "44171234"),
        ("x,\u{200b}44171234,y", "44171234"),
        ("10023,441 7123,open", "441 7123"),
        ("1990,4417 1234,open", "4417 1234"),
    ] {
        let found: Vec<String> = kinds(text).into_iter().map(|(v, _)| v).collect();
        assert_eq!(found, [value], "{text}");
    }
}

#[test]
fn a_value_joined_by_a_full_stop_or_underscore_is_hidden() {
    for (text, value) in [
        ("Ref.44171234 is open", "44171234"),
        ("No.4417 1234 is open", "4417 1234"),
        ("acct_44171234 is open", "44171234"),
        ("44171234_joined", "44171234"),
        ("id_44171234_old,open", "44171234"),
    ] {
        let found: Vec<String> = kinds(text).into_iter().map(|(v, _)| v).collect();
        assert_eq!(found, [value], "{text}");
    }
}

#[test]
fn grouped_numbers_after_a_comma_stay_readable() {
    for text in [
        "Sales reached 1,200,000 units.",
        "Sales reached 12,345,678,901 units.",
        "The mean was 1,234.5678901 units.",
        "The share was .5678901 of it.",
        "The run read 10_000_000 rows in 2026_10_21.",
        "It rose from 12,345,678 1400 times.",
        "It rose from 1,200 1400 times.",
        "It rose from 1,200,000 - 1,400,000 units.",
        "It rose from 1,200,000-1,400,000 units.",
        "It rose from 1,200 - 1400 units.",
        "Payment of €1,250,000.00 was made.",
        "Payment of 1,250,000.00 EUR was made.",
        "The total was 12,34,56,789 rupees.",
        "Rows 1,2,3,4,5,6,7,8 were kept.",
        "2026-10-21 14:05:09,123 server ready",
        "opened,2026-10-21,closed",
    ] {
        assert_eq!(kinds(text), [], "{text}");
    }
}

#[test]
fn a_long_run_of_numbers_is_hidden_to_its_end() {
    for text in [
        "5551234567890(4111-1111-1111-1111 ok",
        "4111-1111-1111-1111 \u{661} ok",
        "4111 1111 1111 1111 12/27 5500 0000 0000 0004 ok",
    ] {
        let (out, _) = redact(&[text], &[]);
        assert!(!out[0].contains(|c: char| c.is_ascii_digit()), "{}", out[0]);
    }
}

#[test]
fn a_name_repeats_without_its_ending_and_in_capitals() {
    for text in [
        "Dr. Okafor's pump. Okafor agreed.",
        "Dr. Okafor’s pump. OKAFOR agreed.",
        "Name: OKAFOR. Then Okafor agreed.",
        "Dr. Okafor\nSummary. Then Okafor agreed.",
        "Dr. Иван Петров. Then Петров agreed.",
    ] {
        let (out, _) = redact(&[text], &[]);
        assert!(out[0].ends_with("[NAME] agreed."), "{text} -> {}", out[0]);
    }
    let (out, _) = redact(&["Name: THE BOARD\nThe pump ran."], &[]);
    assert!(out[0].ends_with("The pump ran."), "{}", out[0]);
}

#[test]
fn a_hidden_separator_does_not_join_a_value_to_its_neighbour() {
    for (text, value) in [
        ("ID\u{200b}123-45-6789 ok", "123-45-6789"),
        ("x\u{ad}192.168.10.4 ok", "192.168.10.4"),
        ("no\u{200b}4111111111111111\u{200b}ok", "4111111111111111"),
        ("ana\u{200e}@example.org", "ana"),
        ("4111\u{200a}1111\u{3000}1111\u{2003}1111", "1111"),
    ] {
        let (out, _) = redact(&[text], &[]);
        assert!(!out[0].contains(value), "{text} -> {}", out[0]);
    }
}

#[test]
fn a_user_term_is_found_through_hidden_characters() {
    let (out, _) = redact(
        &["Falcon\u{a0}X and Kes\u{ad}trel flew"],
        &["falcon x", "kestrel"],
    );
    assert_eq!(out[0], "[REDACTED] and [REDACTED] flew");
}

#[test]
fn an_identifier_found_by_its_label_is_hidden_everywhere() {
    let (out, _) = redact(&["Badge 77-31x was lost. Then 77-31x came back."], &[]);
    assert_eq!(out[0], "Badge [ID] was lost. Then [ID] came back.");
}

#[test]
fn user_terms_join_with_what_the_rules_found() {
    let (out, counts) = redact(
        &["Falcon X went to Dr. Mira Okafor."],
        &["falcon x", "MIRA"],
    );
    assert_eq!(out[0], "[REDACTED] went to [NAME].");
    assert_eq!(
        counts,
        BTreeMap::from([("name".to_string(), 1), ("term".to_string(), 1)])
    );
}

#[test]
fn long_repetitive_text_is_checked_to_the_end() {
    for unit in [
        "7",
        "7 ",
        "card number is ",
        "Name of the ",
        "Ana Lee ",
        "a",
        "a.b-",
        "key:a1!",
    ] {
        let mut text = unit.repeat(100_000 / unit.len());
        text.push_str(" ana@example.org");
        let (out, counts) = redact(&[&text], &[]);
        assert!(!counts.contains_key("unchecked"), "{unit}");
        assert!(!out[0].contains("ana@example.org"), "{unit}");
    }
}

#[test]
fn a_text_that_cannot_be_checked_is_hidden_whole() {
    let mut counts = BTreeMap::new();
    assert_eq!(hide("Mira approved it.", None, &mut counts), "[REDACTED]");
    assert_eq!(counts, BTreeMap::from([("unchecked".to_string(), 1)]));
}

#[test]
fn a_private_key_block_is_hidden_whole_even_when_cut_off() {
    let complete = "-----BEGIN PGP PRIVATE KEY BLOCK-----\nComment: made up\n\nabc\n=xy12\n-----END PGP PRIVATE KEY BLOCK-----";
    let cut_off = "-----BEGIN PGP PRIVATE KEY BLOCK-----\nComment: made up\nabc";
    for key in [complete, cut_off] {
        assert_eq!(
            kinds(&format!("Kept. {key}")),
            [(key.to_string(), Kind::Secret)]
        );
    }
}

#[test]
fn the_version_names_the_rule_list() {
    assert_eq!(Redactor.version(), RULES_VERSION);
    assert_eq!(RULES_VERSION, "rules-5");
}
