// SPDX-License-Identifier: MIT

//! A zone for tests: small, on this computer, and with the commands that the
//! adapter uses. It is written from what the messages mean and is no server
//! for a game.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use match_engine_server::server::{Parts, Server};
use match_engine_server::token::Token;
use serde_json::{Value, json};
use zone_adapter::link::{Link, half, word};
use zone_adapter::settings::Settings;
use zone_adapter::zone::{Login, Said, Spot, WATCHING, Zone, ZoneEvent};

pub const TOKEN: &str = "a-token-only-for-tests";
/// Between two looks at a socket. Short timeouts of sockets are long ones on
/// Windows.
pub const MOMENT: Duration = Duration::from_millis(2);
/// Long enough for any computer. A test that needs it has failed.
pub const PATIENCE: Duration = Duration::from_secs(60);

struct Guest {
    link: Link,
    id: u16,
    name: String,
    ship: u8,
    team: u16,
    is_in: bool,
    is_locked: bool,
    hears_kills: bool,
    /// Whom they look at, if they watch.
    looks_at: Option<u16>,
    came: Instant,
    /// When they said something, for the limit.
    said: Vec<Instant>,
}

/// What servers do differently.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// `*setship 9` sends a pilot to watch.
    New,
    /// The ways of subgame, as seen on subgame2 1.34.14: it asks for the time
    /// before it gives its key, and only `*spec` sends a pilot to watch, which
    /// locks and unlocks in turns.
    Subgame,
}

/// The zone, on a thread of its own.
pub struct TestZone {
    pub address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Orders that staff gave, as `name: order`.
    pub orders: Receiver<String>,
}

impl TestZone {
    pub fn start() -> Self {
        Self::start_at("127.0.0.1:0", Kind::New)
    }

    pub fn start_at(address: &str, kind: Kind) -> Self {
        let socket = UdpSocket::bind(address).unwrap();
        socket.set_nonblocking(true).unwrap();
        let address = socket.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let (tell, orders) = channel();
        let thread = std::thread::spawn(move || serve(&socket, &signal, &tell, kind));
        Self {
            address,
            stop,
            thread: Some(thread),
            orders,
        }
    }

    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            assert!(result.is_ok() || std::thread::panicking());
        }
    }
}

impl Drop for TestZone {
    fn drop(&mut self) {
        self.end();
    }
}

fn enter(guest: &Guest) -> Vec<u8> {
    let mut message = vec![0x03, guest.ship, 0];
    let mut name = guest.name.clone().into_bytes();
    name.resize(40, 0);
    message.extend(name);
    message.extend([0; 8]);
    message.extend(guest.id.to_le_bytes());
    message.extend(guest.team.to_le_bytes());
    message.resize(64, 0);
    message
}

fn chat(kind: u8, from: u16, text: &str) -> Vec<u8> {
    let mut message = vec![0x07, kind, 0];
    message.extend(from.to_le_bytes());
    message.extend(text.chars().map(|c| c as u8));
    message.push(0);
    message
}

fn serve(socket: &UdpSocket, stop: &AtomicBool, orders: &Sender<String>, server: Kind) {
    let began = Instant::now();
    let mut guests: BTreeMap<SocketAddr, Guest> = BTreeMap::new();
    let mut next_id = 0;
    let mut asked: BTreeMap<SocketAddr, u32> = BTreeMap::new();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(MOMENT);
        let now = began.elapsed().as_millis() as u64 + 1_000;
        let mut buffer = [0; 2048];
        let mut gone: Vec<SocketAddr> = Vec::new();
        while let Ok((length, from)) = socket.recv_from(&mut buffer) {
            let data = &buffer[..length];
            if data.starts_with(&[0, 1])
                && let Some(key) = word(data, 2)
                && server == Kind::Subgame
            {
                asked.insert(from, key);
                let _ = socket.send_to(&[0, 5, 1, 2, 3, 4], from);
                continue;
            }
            let answer = data.starts_with(&[0, 6, 1, 2, 3, 4]) && data.len() == 10;
            let key = match asked.get(&from) {
                Some(key) if answer => Some(*key),
                _ if data.starts_with(&[0, 1]) => word(data, 2),
                _ => None,
            };
            if let Some(key) = key
                && !guests.contains_key(&from)
            {
                let guest = Guest {
                    link: Link::accept(key, now),
                    id: next_id,
                    name: String::new(),
                    ship: WATCHING,
                    team: 9_999,
                    is_in: false,
                    is_locked: false,
                    hears_kills: server == Kind::New,
                    looks_at: None,
                    came: Instant::now(),
                    said: Vec::new(),
                };
                next_id += 1;
                guests.insert(from, guest);
                continue;
            }
            let Some(guest) = guests.get_mut(&from) else {
                continue;
            };
            let messages = guest.link.receive(data, now);
            for message in messages {
                let mut all = Vec::new();
                handle(&mut guests, from, &message, &mut all, orders, server);
                for guest in guests.values_mut().filter(|g| g.is_in) {
                    let is_deaf = guest.ship == WATCHING && !guest.hears_kills;
                    for message in all.iter().filter(|m| m[0] != 0x06 || !is_deaf) {
                        guest.link.send(message);
                    }
                }
            }
        }
        for (address, guest) in &mut guests {
            guest.link.tick(now);
            while let Some(datagram) = guest.link.poll() {
                let _ = socket.send_to(&datagram, address);
            }
            if guest.link.state() != zone_adapter::link::LinkState::Open {
                gone.push(*address);
            }
        }
        for address in gone {
            if let Some(left) = guests.remove(&address) {
                let [low, high] = left.id.to_le_bytes();
                for guest in guests.values_mut().filter(|g| g.is_in) {
                    guest.link.send(&[0x04, low, high]);
                }
            }
        }
    }
    for (address, guest) in &mut guests {
        guest.link.close();
        while let Some(datagram) = guest.link.poll() {
            let _ = socket.send_to(&datagram, address);
        }
    }
}

fn handle(
    guests: &mut BTreeMap<SocketAddr, Guest>,
    from: SocketAddr,
    message: &[u8],
    all: &mut Vec<Vec<u8>>,
    orders: &Sender<String>,
    server: Kind,
) {
    let me = guests.get_mut(&from).unwrap();
    match message[0] {
        0x09 => {
            let name = &message[2..34];
            let end = name.iter().position(|b| *b == 0).unwrap();
            me.name = String::from_utf8(name[..end].to_vec()).unwrap();
            let mut answer = vec![0; 36];
            answer[0] = 0x0A;
            answer[1] = if me.name == "Banned" { 4 } else { 0 };
            me.link.send(&answer);
        }
        0x01 => {
            me.ship = message[1];
            me.is_in = true;
            let id = me.id;
            let news = enter(me);
            let list: Vec<Vec<u8>> = guests.values().filter(|g| g.is_in).map(enter).collect();
            for (address, guest) in guests.iter_mut().filter(|(_, g)| g.is_in) {
                if *address != from {
                    guest.link.send(&news);
                }
            }
            let me = guests.get_mut(&from).unwrap();
            let [low, high] = id.to_le_bytes();
            me.link.send(&[0x01, low, high]);
            // Settings and a list are long messages, sent in pieces.
            let mut settings = vec![0; 1_428];
            settings[0] = 0x0F;
            me.link.send(&settings);
            me.link.send(&list.concat());
            let mut map = vec![0x29];
            map.extend([0; 20]);
            me.link.send(&map);
            me.link.send(&[0x02]);
        }
        0x0C => {
            let mut map = vec![0x2A];
            map.extend([0; 16]);
            let tiles: Vec<u8> = (0..40_000_u32).flat_map(u32::to_le_bytes).collect();
            map.extend(miniz_oxide::deflate::compress_to_vec_zlib(&tiles, 1));
            me.link.send(&map);
            let mut question = vec![0x18];
            question.extend([1; 16]);
            me.link.send(&question);
        }
        0x05 => {
            let mut death = vec![0x06, 0];
            death.extend(&message[1..3]);
            death.extend(me.id.to_le_bytes());
            death.extend([0; 4]);
            all.push(death);
        }
        // Where a ship is hears who looks at it.
        0x03 if me.ship != WATCHING => {
            let mut place = vec![0; 21];
            place[0] = 0x05;
            place[4..6].copy_from_slice(&message[12..14]);
            place[8..10].copy_from_slice(&me.id.to_le_bytes());
            place[13] = message[11];
            place[15..17].copy_from_slice(&message[8..10]);
            let id = me.id;
            for guest in guests.values_mut().filter(|g| g.looks_at == Some(id)) {
                guest.link.send_once(&place);
            }
        }
        0x08 => me.looks_at = half(message, 1),
        0x10 => {
            let mut link = vec![0x0E];
            link.extend(me.id.to_le_bytes());
            link.extend(&message[1..3]);
            all.push(link);
        }
        0x18 => {
            if me.is_locked {
                return;
            }
            me.ship = message[1];
            let [low, high] = me.id.to_le_bytes();
            let [a, b] = me.team.to_le_bytes();
            all.push(vec![0x1D, me.ship, low, high, a, b]);
        }
        0x06 => {
            let (kind, to) = (message[1], half(message, 3).unwrap());
            let text: String = message[5..message.len() - 1]
                .iter()
                .map(|b| char::from(*b))
                .collect();
            let (id, is_staff) = (me.id, me.name == "MatchBot");
            if text == "*relkills 1" && is_staff {
                me.hears_kills = true;
                return;
            }
            if let Some(line) = text.strip_prefix("*arena ").filter(|_| is_staff) {
                all.push(chat(0, 0xFFFF, line));
                return;
            }
            if text == "GOAL" {
                let [low, high] = me.team.to_le_bytes();
                all.push(vec![0x0B, low, high, 0, 0, 0, 0]);
                return;
            }
            if !(text.starts_with('*') && is_staff) && server == Kind::Subgame {
                let now = Instant::now();
                me.said
                    .retain(|at| now.duration_since(*at) < Duration::from_millis(1_600));
                me.said.push(now);
                if me.said.len() > 8 {
                    println!("the zone throws out {} for flooding", me.name);
                    me.link.close();
                    return;
                }
            }
            if kind == 4 {
                let team = guests
                    .values()
                    .find(|g| g.is_in && g.id == to)
                    .map(|g| g.team);
                for (address, guest) in guests.iter_mut().filter(|(_, g)| g.is_in) {
                    if *address != from && Some(guest.team) == team {
                        guest.link.send(&chat(4, id, &text));
                    }
                }
                return;
            }
            if kind != 5 {
                for (address, guest) in guests.iter_mut().filter(|(_, g)| g.is_in) {
                    if *address != from {
                        guest.link.send(&chat(2, id, &text));
                    }
                }
                return;
            }
            let Some(target) = guests.values_mut().find(|g| g.is_in && g.id == to) else {
                return;
            };
            let Some(order) = text.strip_prefix('*').filter(|_| is_staff) else {
                target.link.send(&chat(5, id, &text));
                return;
            };
            let _ = orders.send(format!("{}: {order}", target.name));
            if server == Kind::Subgame && target.came.elapsed() < Duration::from_secs(1) {
                return;
            }
            let words: Vec<&str> = order.split(' ').collect();
            let number = |at: usize| words[at].parse::<u16>().unwrap();
            match words[0] {
                "setship" if number(1) == 9 && server == Kind::Subgame => return,
                "spec" if server == Kind::Subgame => {
                    target.is_locked = !target.is_locked;
                    if !target.is_locked || target.ship == WATCHING {
                        return;
                    }
                    (target.ship, target.team) = (WATCHING, 8_025);
                }
                "setship" => {
                    let before = std::mem::replace(&mut target.ship, number(1) as u8 - 1);
                    if before == WATCHING && server == Kind::Subgame {
                        target.team = 0;
                    }
                }
                "setfreq" => target.team = number(1),
                "warpto" => {
                    let mut warp = vec![0x32];
                    warp.extend(number(1).to_le_bytes());
                    warp.extend(number(2).to_le_bytes());
                    target.link.send(&warp);
                    return;
                }
                _ => return,
            }
            let [low, high] = target.id.to_le_bytes();
            let [a, b] = target.team.to_le_bytes();
            all.push(vec![0x1D, target.ship, low, high, a, b]);
        }
        _ => {}
    }
}

/// Match Engine Server, the real one, in this process.
pub struct Matches {
    server: Option<Server>,
    pub address: SocketAddr,
    pub folder: PathBuf,
}

impl Matches {
    pub fn start(folder: PathBuf, address: &str) -> Self {
        let settings = json!({
            "address": address, "token": { "env": "UNUSED" }, "data_folder": "data",
            "formats": [
                { "mode": "svs-1v1" },
                { "mode": "eg-baseduel-4v4", "ready_ms": 3000 },
                { "mode": "pb-1v1" },
                { "mode": "eg-baseduel-2v2", "ready_ms": 10000 },
            ],
            "places": [
                { "server": "test", "arena": "public", "slot": "1" },
                { "server": "elsewhere", "arena": "public", "slot": "1" },
            ],
        });
        let settings =
            match_engine_server::settings::Settings::parse(&settings.to_string(), &folder);
        let token = Token::new(TOKEN).unwrap();
        let server = Server::start(settings.unwrap(), token, Parts::default()).unwrap();
        Self {
            address: server.address(),
            server: Some(server),
            folder,
        }
    }

    pub fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            server.stop().unwrap();
        }
    }
}

/// A folder of its own for each test, in the one that Cargo has for them.
pub fn folder() -> PathBuf {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::SeqCst);
    let name = format!("zone-adapter-{}-{number}", std::process::id());
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Settings with short waits.
pub fn settings(zone: SocketAddr, engine: SocketAddr, changes: Value) -> Settings {
    let mut settings = json!({
        "zone": { "address": zone.to_string(), "name": "MatchBot", "password": { "env": "UNUSED" } },
        "match_engine": { "address": engine.to_string(), "token": { "env": "UNUSED" }, "server": "test" },
        "fields": { "1": { "teams": [10, 11], "spawns": [[100, 200], [300, 400]] } },
        "modes": [
            { "format": "svs-1v1", "names": ["1v1"], "win": { "rounds": 2 } },
            { "format": "eg-baseduel-4v4", "names": ["4v4", "bd"], "win": { "rounds": 2 }, "ship": 3 },
            { "format": "pb-1v1", "names": ["pb"], "win": { "goals": 2 } },
        ],
        "staff": ["Boss"], "countdown_s": 1, "pause_ms": 500, "missing_ms": 1500, "respawn_ms": 0,
        "lines_per_s": 200, "chat_limit": 200,
    });
    for (field, value) in changes.as_object().unwrap() {
        settings[field] = value.clone();
    }
    Settings::parse(&settings.to_string(), std::path::Path::new("")).unwrap()
}

/// The adapter on a thread of its own.
pub struct Adapter {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl Adapter {
    pub fn start(settings: Settings) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let thread =
            std::thread::spawn(move || zone_adapter::run::run(settings, "pw", TOKEN, &signal));
        Self {
            stop,
            thread: Some(thread),
        }
    }

    pub fn wait(mut self) -> Result<(), String> {
        self.thread.take().unwrap().join().unwrap()
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A pilot that a test flies.
pub struct Tester {
    socket: UdpSocket,
    pub zone: Zone,
    began: Instant,
    pub events: Vec<ZoneEvent>,
}

impl Tester {
    pub fn enter(address: SocketAddr, name: &str, ship: u8) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.connect(address).unwrap();
        socket.set_nonblocking(true).unwrap();
        let login = Login {
            name: name.to_string(),
            password: "pw".to_string(),
            arena: String::new(),
            create: false,
            ship,
            can_warp: true,
        };
        let mut tester = Self {
            socket,
            zone: Zone::connect(login, 3, 0),
            began: Instant::now(),
            events: Vec::new(),
        };
        tester.until("to be in", |t| {
            t.events.contains(&ZoneEvent::Entered) && t.zone.find(name).is_some()
        });
        tester
    }

    /// Send and take what is there.
    pub fn turn(&mut self) {
        std::thread::sleep(MOMENT);
        let now = self.began.elapsed().as_millis() as u64;
        let mut events = self.zone.tick(now);
        let mut buffer = [0; 2048];
        while let Ok(length) = self.socket.recv(&mut buffer) {
            events.extend(self.zone.receive(&buffer[..length], now));
        }
        while let Some(datagram) = self.zone.poll() {
            let _ = self.socket.send(&datagram);
        }
        self.events.extend(events);
    }

    pub fn until(&mut self, what: &str, mut is_so: impl FnMut(&mut Self) -> bool) {
        let began = Instant::now();
        loop {
            self.turn();
            if is_so(self) {
                return;
            }
            assert!(
                began.elapsed() < PATIENCE,
                "waited for {what}: {:?}",
                self.events
            );
        }
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.events.iter().filter_map(|event| match event {
            ZoneEvent::Chat {
                kind: Said::Arena | Said::Private | Said::OtherTeam,
                text,
                ..
            } => Some(text.as_str()),
            _ => None,
        })
    }

    /// Wait for a line from the bot, and forget it and all before it.
    pub fn hear(&mut self, part: &str) -> String {
        self.until(part, |t| t.lines().any(|l| l.contains(part)));
        let at = self.events.iter().position(
            |e| matches!(e, ZoneEvent::Chat { text, kind: Said::Arena | Said::Private | Said::OtherTeam, .. } if text.contains(part)),
        );
        let line = self.events.drain(..=at.unwrap()).next_back();
        match line {
            Some(ZoneEvent::Chat { text, .. }) => text,
            _ => unreachable!(),
        }
    }

    pub fn say(&mut self, text: &str) {
        self.zone.say(text);
        self.turn();
    }

    /// Shot by this one.
    pub fn die_by(&mut self, killer: &str) {
        let killer = self.zone.find(killer).unwrap();
        self.zone.die(killer);
        self.turn();
    }

    /// Fly in this place for a while, as clients say it again and again.
    pub fn fly(&mut self, x: u16, y: u16, is_safe: bool, time: Duration) {
        let began = Instant::now();
        while began.elapsed() < time {
            let now = self.began.elapsed().as_millis() as u64;
            self.zone.place(Spot { x, y, is_safe }, now);
            for _ in 0..20 {
                self.turn();
            }
        }
    }

    pub fn leave(mut self) {
        self.zone.leave();
        while let Some(datagram) = self.zone.poll() {
            let _ = self.socket.send(&datagram);
        }
    }

    pub fn me(&self) -> (u8, u16) {
        let me = self.zone.pilot(self.zone.me.unwrap()).unwrap();
        (me.ship, me.team)
    }
}
