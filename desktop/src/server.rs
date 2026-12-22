use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::job;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Server {
    pub port: u16,
    child: Child,
}

impl Server {
    pub fn start(data_dir: &Path) -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let home = exe
            .parent()
            .ok_or_else(|| io::Error::other("the program has no folder"))?;
        std::fs::create_dir_all(data_dir)?;
        let log = File::create(data_dir.join("server.log"))?;
        let port = free_port()?;
        let child = Command::new(home.join("lumen.exe"))
            .args(["serve", "--host", "127.0.0.1", "--port", &port.to_string()])
            .current_dir(home)
            .env("LUMEN_DATA_DIR", data_dir)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let mut server = Self { port, child };
        if let Err(error) = job::kill_with_this_process(&server.child) {
            server.stop();
            return Err(error);
        }
        Ok(server)
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

pub fn healthy(port: u16) -> bool {
    answer(port).is_ok_and(|status| &status == b"HTTP/1.1 200")
}

fn answer(port: u16) -> io::Result<[u8; 12]> {
    let limit = Duration::from_secs(2);
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, limit)?;
    stream.set_read_timeout(Some(limit))?;
    write!(
        stream,
        "GET /health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )?;
    let mut status = [0; 12];
    stream.read_exact(&mut status)?;
    Ok(status)
}
