use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};

const LIMIT: Duration = Duration::from_secs(10);
const OPENED: &str = "opened-files";

pub struct Api {
    address: SocketAddr,
    secret: String,
}

impl Api {
    pub fn new(address: SocketAddr, secret: String) -> Self {
        Self { address, secret }
    }

    pub fn jobs(&self) -> io::Result<Vec<(String, String)>> {
        let jobs = self.call("GET", "/v1/jobs", None)?;
        Ok(jobs
            .as_array()
            .into_iter()
            .flatten()
            .filter(|job| job["kind"] == "ingest")
            .filter_map(|job| Some((text(job, "id")?, text(job, "status")?)))
            .collect())
    }

    pub fn answers(&self) -> io::Result<()> {
        self.call("GET", "/v1/collections", None).map(drop)
    }

    pub fn add(&self, source: &str) -> io::Result<()> {
        let collections = self.call("GET", "/v1/collections", None)?;
        let found = collections
            .as_array()
            .into_iter()
            .flatten()
            .find(|collection| collection["name"] == OPENED)
            .and_then(|collection| text(collection, "id"));
        let id = match found {
            Some(id) => id,
            None => {
                let made = self.call("POST", "/v1/collections", Some(json!({ "name": OPENED })))?;
                text(&made, "id").ok_or_else(|| io::Error::other("the collection has no id"))?
            }
        };
        let path = format!("/v1/collections/{id}/ingest");
        self.call("POST", &path, Some(json!({ "source": source })))?;
        Ok(())
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> io::Result<Value> {
        let body = body.map(|body| body.to_string()).unwrap_or_default();
        let mut stream = TcpStream::connect_timeout(&self.address, LIMIT)?;
        stream.set_read_timeout(Some(LIMIT))?;
        stream.set_write_timeout(Some(LIMIT))?;
        write!(
            stream,
            "{method} {path} HTTP/1.0\r\nhost: {}\r\nauthorization: Bearer {}\r\n\
             content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
            self.address,
            self.secret,
            body.len()
        )?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        let (head, body) = answer
            .split_once("\r\n\r\n")
            .ok_or_else(|| io::Error::other("the answer has no body"))?;
        let status = head.split_whitespace().nth(1).unwrap_or_default();
        if !status.starts_with('2') {
            return Err(io::Error::other(format!(
                "{method} {path} answered {status}"
            )));
        }
        Ok(serde_json::from_str(body)?)
    }
}

fn text(value: &Value, name: &str) -> Option<String> {
    value[name].as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use super::*;

    type Answers = &'static [(&'static str, &'static str)];

    fn server(answers: Answers) -> (Api, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(listener.local_addr().unwrap(), "s3cret".into());
        let asked = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for (status, answer) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    reader.read_line(&mut head).unwrap();
                }
                let length = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .and_then(|length| length.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                asked.push(format!("{head}{}", String::from_utf8(body).unwrap()));
                write!(reader.get_mut(), "HTTP/1.0 {status}\r\n\r\n{answer}").unwrap();
            }
            asked
        });
        (api, asked)
    }

    #[test]
    fn imports_are_read_with_the_secret_of_this_start() {
        let (api, asked) = server(&[(
            "200 OK",
            r#"[{"id":"j1","kind":"ingest","status":"running"},
            {"id":"j2","kind":"compare_folder","status":"succeeded"}]"#,
        )]);
        assert_eq!(api.jobs().unwrap(), [("j1".into(), "running".into())]);
        let asked = asked.join().unwrap();
        assert!(asked[0].starts_with("GET /v1/jobs HTTP/1.0\r\n"));
        assert!(asked[0].contains("authorization: Bearer s3cret\r\n"));
    }

    #[test]
    fn an_opened_file_goes_into_its_own_collection_made_once() {
        let (api, asked) = server(&[
            ("200 OK", r#"[{"id":"c1","name":"docs"}]"#),
            ("201 Created", r#"{"id":"c2","name":"opened-files"}"#),
            ("202 Accepted", r#"{"id":"j1"}"#),
            ("200 OK", r#"[{"id":"c2","name":"opened-files"}]"#),
            ("202 Accepted", r#"{"id":"j2"}"#),
        ]);
        api.add(r"C:\notes\a.md").unwrap();
        api.add("/tmp/b.md").unwrap();
        let asked = asked.join().unwrap();
        assert!(asked[1].starts_with("POST /v1/collections HTTP"));
        assert!(asked[1].ends_with(r#"{"name":"opened-files"}"#));
        assert!(asked[2].starts_with("POST /v1/collections/c2/ingest HTTP"));
        assert!(asked[2].ends_with(r#"{"source":"C:\\notes\\a.md"}"#));
        assert!(asked[4].starts_with("POST /v1/collections/c2/ingest HTTP"));
    }

    #[test]
    fn a_refusal_is_an_error_and_not_an_empty_list() {
        let (api, asked) = server(&[("401 Unauthorized", "{}")]);
        assert!(api.jobs().is_err());
        asked.join().unwrap();
    }
}
