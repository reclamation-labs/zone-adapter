// SPDX-License-Identifier: MIT

//! The connection to Match Engine Server: one JSON object in each line.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde_json::Value;

/// Longest line that is read. Lists of 100 players fit well.
const MAX_LINE: u64 = 1 << 20;
const AGAIN: Duration = Duration::from_secs(3);

pub enum Heard {
    Connected,
    Line(Value),
    Lost(String),
}

enum Inner {
    Connected(TcpStream),
    Line(Value),
    Lost(String),
}

pub struct Engine {
    from: Receiver<Inner>,
    to: Option<TcpStream>,
}

impl Engine {
    /// Connect, and again whenever the connection is lost.
    pub fn connect(address: String) -> Self {
        let (sender, from) = channel();
        std::thread::spawn(move || {
            loop {
                let why = match open(&address) {
                    Ok(stream) => listen(stream, &sender),
                    Err(error) => error.to_string(),
                };
                if sender.send(Inner::Lost(why)).is_err() {
                    return;
                }
                std::thread::sleep(AGAIN);
            }
        });
        Self { from, to: None }
    }

    pub fn poll(&mut self) -> Option<Heard> {
        Some(match self.from.try_recv().ok()? {
            Inner::Connected(stream) => {
                self.to = Some(stream);
                Heard::Connected
            }
            Inner::Line(line) => Heard::Line(line),
            Inner::Lost(why) => {
                self.to = None;
                Heard::Lost(why)
            }
        })
    }

    /// What cannot be sent is lost. The end of the connection is heard soon.
    pub fn send(&mut self, lines: &str) {
        if let Some(stream) = &mut self.to
            && stream.write_all(lines.as_bytes()).is_err()
        {
            let _ = stream.shutdown(Shutdown::Both);
            self.to = None;
        }
    }
}

fn open(address: &str) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::other("the address leads nowhere");
    for address in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
            Ok(stream) => {
                stream.set_nodelay(true)?;
                // We ask once a minute, so silence means that nobody is there.
                stream.set_read_timeout(Some(Duration::from_secs(150)))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                return Ok(stream);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn listen(stream: TcpStream, sender: &Sender<Inner>) -> String {
    let Ok(writer) = stream.try_clone() else {
        return "the connection cannot be shared".to_string();
    };
    if sender.send(Inner::Connected(writer)).is_err() {
        return String::new();
    }
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = Vec::new();
        match reader.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) => return "Match Engine Server closed the connection".to_string(),
            Ok(_) if line.last() != Some(&b'\n') => return "a line was cut off".to_string(),
            Ok(_) => {}
            Err(error) => return error.to_string(),
        }
        let Ok(value) = serde_json::from_slice(&line) else {
            return "something else than Match Engine Server answers there".to_string();
        };
        if sender.send(Inner::Line(value)).is_err() {
            return String::new();
        }
    }
}
