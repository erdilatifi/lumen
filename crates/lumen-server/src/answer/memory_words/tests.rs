use super::{Command, command};

#[test]
fn a_clear_request_is_read_as_one() {
    for (message, expected) in [
        (
            "Remember that I like short answers.",
            Some("I like short answers"),
        ),
        (
            "please remember this: the port is 8421",
            Some("the port is 8421"),
        ),
        ("REMEMBER: use metric units!", Some("use metric units")),
        ("remember this", None),
        ("Please remember that.", None),
    ] {
        assert_eq!(
            command(message),
            Some(Command::Remember(expected)),
            "{message}"
        );
    }
    for (message, expected) in [
        (
            "Forget that I like short answers",
            Some("I like short answers"),
        ),
        ("forget this: the port is 8421.", Some("the port is 8421")),
        ("forget that", None),
        ("Please forget this!", None),
    ] {
        assert_eq!(
            command(message),
            Some(Command::Forget(expected)),
            "{message}"
        );
    }
}

#[test]
fn a_question_or_other_text_is_left_to_be_answered() {
    for message in [
        "Do you remember that I like short answers?",
        "Remember that time in Vienna?",
        "remember when we spoke",
        "Remembering dates is hard",
        "forgetful people write lists",
        "forget it",
        "I forget that often",
        "remember:",
        "Ünicode first letters",
        "",
    ] {
        assert_eq!(command(message), None, "{message}");
    }
}
