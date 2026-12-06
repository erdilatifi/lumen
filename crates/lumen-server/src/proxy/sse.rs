const DONE: &str = "[DONE]";

#[derive(Default)]
pub struct Parser {
    line: Vec<u8>,
    data: Vec<String>,
    after_cr: bool,
    done: bool,
}

impl Parser {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut events = Vec::new();
        for &b in bytes {
            if self.done {
                break;
            }
            match b {
                b'\n' if self.after_cr => self.after_cr = false,
                b'\r' | b'\n' => {
                    self.after_cr = b == b'\r';
                    self.end_line(&mut events);
                }
                _ => {
                    self.after_cr = false;
                    self.line.push(b);
                }
            }
        }
        events
    }

    pub fn done(&self) -> bool {
        self.done
    }

    fn end_line(&mut self, events: &mut Vec<String>) {
        let line = String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
        if line.is_empty() {
            if self.data.is_empty() {
                return;
            }
            let data = std::mem::take(&mut self.data).join("\n");
            if data == DONE {
                self.done = true;
            } else {
                events.push(data);
            }
            return;
        }
        if line.starts_with(':') {
            return;
        }
        let (field, value) = line.split_once(':').unwrap_or((&line, ""));
        if field == "data" {
            self.data
                .push(value.strip_prefix(' ').unwrap_or(value).to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Parser;

    fn all(input: &[u8]) -> (Vec<String>, bool) {
        let mut parser = Parser::default();
        (parser.feed(input), parser.done())
    }

    #[test]
    fn sse_parser_follows_event_stream_rules() {
        let (events, done) = all(
            b"data: a\r\n\r\ndata:b\r\rdata: c\ndata: d\n\nevent: x\nid: 7\nretry: 5\ndata: e\n\n",
        );
        assert_eq!(events, ["a", "b", "c\nd", "e"]);
        assert!(!done);

        let mut parser = Parser::default();
        let mut events = parser.feed(b"data: {\"spl");
        events.extend(parser.feed(b"it\": 1}\r"));
        events.extend(parser.feed(b"\n\r\n"));
        assert_eq!(events, ["{\"split\": 1}"]);
    }

    #[test]
    fn sse_parser_handles_one_byte_at_a_time() {
        let input = "data: één\r\n\r\ndata: two\r\rdata: [DONE]\n\n".as_bytes();
        let mut parser = Parser::default();
        let events: Vec<String> = input.iter().flat_map(|b| parser.feed(&[*b])).collect();
        assert_eq!(events, ["één", "two"]);
        assert!(parser.done());
    }

    #[test]
    fn sse_parser_ignores_comments_and_second_done() {
        let (events, done) =
            all(b": keep-alive\n\ndata: one\n\n:\ndata: [DONE]\n\ndata: late\n\ndata: [DONE]\n\n");
        assert_eq!(events, ["one"]);
        assert!(done);
    }

    #[test]
    fn sse_parser_drops_an_unterminated_event() {
        let (events, done) = all(b"data: whole\n\ndata: cut");
        assert_eq!(events, ["whole"]);
        assert!(!done);
    }
}
