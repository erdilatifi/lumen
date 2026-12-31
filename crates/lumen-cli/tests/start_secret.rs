use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SECRET: &str = "start-secret-0123456789abcdefghijklmnop";

fn lumen(root: &Path, args: &[&str], stdin: &str) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env("RUST_LOG", "trace")
        .env_remove("LUMEN_HOST")
        .env_remove("LUMEN_REQUIRE_AUTH")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(root.join("stderr.log")).unwrap())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child
}

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn get(&self, path: &str, authorization: Option<&str>) -> Option<u16> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .ok()?;
        let authorization = authorization
            .map(|token| format!("Authorization: Bearer {token}\r\n"))
            .unwrap_or_default();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{authorization}Connection: close\r\n\r\n",
            self.port
        );
        stream.write_all(request.as_bytes()).ok()?;
        let mut response = String::new();
        stream.read_to_string(&mut response).ok()?;
        response.split_whitespace().nth(1)?.parse().ok()
    }
}

fn start(root: &Path, extra: &[&str], stdin: &str) -> Server {
    let args = [&["serve", "--port", "0"], extra].concat();
    let mut server = Server {
        child: lumen(root, &args, stdin),
        port: 0,
    };
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let stderr = std::fs::read_to_string(root.join("stderr.log")).unwrap();
        if let Some(port) = announced_port(&stderr) {
            server.port = port;
            if server.get("/health", None) == Some(200) {
                return server;
            }
        }
        let ended = server.child.try_wait().unwrap();
        assert!(
            ended.is_none() && Instant::now() < deadline,
            "the server did not start, exit {ended:?}:\n{stderr}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn announced_port(stderr: &str) -> Option<u16> {
    let (_, rest) = stderr.split_once("http://127.0.0.1:")?;
    let (port, _) = rest.split_once(|c: char| !c.is_ascii_digit())?;
    port.parse().ok()
}

fn files_holding(dir: &Path, needle: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_holding(&path, needle));
        } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(needle) {
            found.push(path.display().to_string());
        }
    }
    found
}

#[test]
fn a_secret_given_on_standard_input_is_required_and_written_nowhere() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(dir.path(), &["--secret-stdin"], &format!("{SECRET}\r\n"));
    assert_eq!(server.get("/v1/collections", None), Some(401));
    assert_eq!(server.get("/v1/collections", Some("lmn_wrong")), Some(401));
    assert_eq!(
        server.get(&format!("/v1/collections?secret={SECRET}"), None),
        Some(401)
    );
    assert_eq!(server.get("/v1/collections", Some(SECRET)), Some(200));
    drop(server);
    assert_eq!(files_holding(dir.path(), SECRET), Vec::<String>::new());
}

#[test]
fn a_supervised_server_takes_the_secret_first_and_stops_when_stdin_closes() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = start(
        dir.path(),
        &["--secret-stdin", "--supervised"],
        &format!("{SECRET}\n"),
    );
    assert_eq!(server.get("/v1/collections", None), Some(401));
    assert_eq!(server.get("/v1/collections", Some(SECRET)), Some(200));

    drop(server.child.stdin.take());

    let deadline = Instant::now() + Duration::from_secs(4);
    let status = loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the server outlived its standard input"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success());
}

#[test]
fn without_the_option_standard_input_is_not_a_secret() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(dir.path(), &[], &format!("{SECRET}\n"));
    assert_eq!(server.get("/v1/collections", None), Some(200));
    assert_eq!(server.get("/v1/collections", Some(SECRET)), Some(401));
}

#[test]
fn an_unusable_secret_stops_the_start_without_being_shown() {
    for stdin in [
        "",
        "\n",
        "too-short-secret\n",
        "two words are not a secret at all, no\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut child = lumen(
            dir.path(),
            &["serve", "--port", "0", "--secret-stdin"],
            stdin,
        );
        drop(child.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(90);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > deadline {
                child.kill().unwrap();
                panic!("the server started with {stdin:?}");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        assert!(!status.success());
        let stderr = std::fs::read_to_string(dir.path().join("stderr.log")).unwrap();
        assert!(stderr.contains("32 to 256 printable ASCII"), "{stderr}");
        assert!(stdin.trim().is_empty() || !stderr.contains(stdin.trim()));
    }
}
