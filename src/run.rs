// SPDX-License-Identifier: MIT

//! The program: a socket to the zone, a connection to the engine, a clock, and
//! the referee between them.

use std::collections::{BTreeMap, VecDeque};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::engine::{Engine, Heard};
use crate::referee::{Do, Referee};
use crate::settings::Settings;
use crate::zone::{Login, MAX_PASSWORD, Pilot, Spot, WATCHING, Zone, ZoneEvent};

/// The map comes in first and holds up everything behind it. After this time
/// we open without it.
const MAP_PATIENCE_MS: u64 = 60_000;

fn log(line: &str) {
    eprintln!("zone-adapter: {line}");
}

/// A number that differs each time. Nothing depends on its being secret.
fn random() -> u32 {
    RandomState::new().build_hasher().finish() as u32
}

/// How much of what comes in is taken before something goes out again. A zone
/// with many pilots sends without a pause.
const MOST_AT_ONCE: usize = 256;

/// Between two looks at a silent socket. Not a timeout of the socket, because
/// Windows makes half a second of a short one.
const PAUSE: Duration = Duration::from_millis(5);

const WRONG_TOKEN: &str = "does not know this token";

/// For saying goodbye.
const FAREWELL: Duration = Duration::from_secs(3);

/// Runs until `stop` is set, or the zone refuses the bot.
pub fn run(
    settings: Settings,
    password: &str,
    token: &str,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    check_password(password)?;
    let login = Login {
        name: settings.name.clone(),
        password: password.to_string(),
        arena: settings.arena.clone(),
        create: settings.create,
        ship: WATCHING,
        can_warp: false,
    };
    let zone_address = settings.zone_address.clone();
    let mut bot = Bot {
        began: Instant::now(),
        token: token.to_string(),
        engine: Engine::connect(settings.engine_address.clone()),
        engine_trouble: None,
        outbox: Outbox::new(settings.lines_per_s, settings.chat_limit),
        referee: Referee::new(settings),
    };
    let mut wait = 2;
    while !stop.load(Ordering::Relaxed) {
        let why = match open(&zone_address) {
            Ok(socket) => {
                let zone = Zone::connect(login.clone(), random(), bot.now());
                match bot.visit(zone, &socket, stop, &mut wait) {
                    End::Stopped => return Ok(()),
                    End::Refused(why) => return Err(why),
                    End::Lost(why) => why,
                }
            }
            Err(error) => format!("the zone {zone_address}: {error}"),
        };
        log(&format!("{why}. Trying again in {wait} seconds"));
        let again = Instant::now() + Duration::from_secs(wait);
        while Instant::now() < again && !stop.load(Ordering::Relaxed) {
            // The engine goes on meanwhile, and nobody is there to hear of it.
            bot.hear(&BTreeMap::new());
            bot.outbox.clear();
            std::thread::sleep(Duration::from_millis(50));
        }
        wait = (wait * 2).min(60);
    }
    Ok(())
}

/// The game cuts off a longer one without a word, and then it is wrong.
pub fn check_password(password: &str) -> Result<(), String> {
    let fits = password.len() <= MAX_PASSWORD && password.bytes().all(|b| (32..127).contains(&b));
    if fits {
        Ok(())
    } else {
        Err(format!(
            "zone.password: the game takes up to {MAX_PASSWORD} plain letters, digits and signs, together with the password of the staff"
        ))
    }
}

/// Why a connection to the zone ended.
enum End {
    Stopped,
    Refused(String),
    Lost(String),
}

struct Bot {
    began: Instant,
    token: String,
    engine: Engine,
    /// What was wrong with the engine last, to say it once.
    engine_trouble: Option<String>,
    outbox: Outbox,
    referee: Referee,
}

impl Bot {
    /// Not from zero, so that a time before the start is a time as well.
    fn now(&self) -> u64 {
        self.began.elapsed().as_millis() as u64 + 1_000_000
    }

    /// One connection, from the first datagram to the last.
    fn visit(
        &mut self,
        mut zone: Zone,
        socket: &UdpSocket,
        stop: &AtomicBool,
        wait: &mut u64,
    ) -> End {
        let mut entered = None;
        let mut is_open = false;
        loop {
            if stop.load(Ordering::Relaxed) {
                self.farewell(&mut zone, socket);
                return End::Stopped;
            }
            let events = self.receive(&mut zone, socket);
            let mut end = None;
            for event in &events {
                match event {
                    ZoneEvent::Entered => {
                        log("in the zone, waiting for its map");
                        entered = Some(self.now());
                    }
                    ZoneEvent::Refused(why) => return End::Refused(why.clone()),
                    ZoneEvent::Lost(why) => end = Some(End::Lost(why.clone())),
                    _ => {}
                }
                let now = self.now();
                let what = self.referee.zone_said(event, zone.pilots(), now);
                self.put(what);
            }
            if let Some(end) = end {
                let what = self.referee.zone_lost();
                self.put(what);
                self.outbox.clear();
                return end;
            }
            let now = self.now();
            if !is_open && entered.is_some_and(|at| zone.has_map() || at + MAP_PATIENCE_MS <= now) {
                is_open = true;
                *wait = 2;
                log("open");
                zone.follow_kills();
                let what = self.referee.zone_ready(zone.pilots());
                self.put(what);
            }
            self.hear(zone.pilots());
            // While a new list of pilots comes in, nobody is missing.
            if zone.is_in() {
                let what = self.referee.tick(zone.pilots(), now);
                self.put(what);
            }
            self.outbox.send(&mut zone, now);
            self.flush(&mut zone, socket);
        }
    }

    /// Takes what is there, or waits a moment if that is nothing.
    fn receive(&self, zone: &mut Zone, socket: &UdpSocket) -> Vec<ZoneEvent> {
        let mut events = Vec::new();
        let mut buffer = [0; 2048];
        let mut count = 0;
        while count < MOST_AT_ONCE
            && let Ok(length) = socket.recv(&mut buffer)
        {
            events.extend(zone.receive(&buffer[..length], self.now()));
            count += 1;
        }
        if count == 0 {
            std::thread::sleep(PAUSE);
        }
        events.extend(zone.tick(self.now()));
        events
    }

    fn flush(&self, zone: &mut Zone, socket: &UdpSocket) {
        zone.tick(self.now());
        while let Some(datagram) = zone.poll() {
            // What is lost here is sent again like any other loss.
            let _ = socket.send(&datagram);
        }
    }

    fn put(&mut self, what: Vec<Do>) {
        // Requests that belong together go in one piece, so that nothing of
        // the engine's comes between them.
        let mut requests = String::new();
        for one in what {
            match one {
                Do::Ask(request) => requests.push_str(&format!("{request}\n")),
                other => self.outbox.put(other),
            }
        }
        if !requests.is_empty() {
            self.engine.send(&requests);
        }
    }

    /// Take what Match Engine Server said.
    fn hear(&mut self, pilots: &BTreeMap<u16, Pilot>) {
        while let Some(heard) = self.engine.poll() {
            let now = self.now();
            let what = match heard {
                Heard::Connected => self.referee.engine_connected(&self.token),
                Heard::Line(line) => {
                    if line["error"]["code"] == "bad_token" {
                        self.engine_has(Some(WRONG_TOKEN));
                    } else if line["run"].is_string() && line["ok"] == true {
                        self.engine_has(None);
                    }
                    self.referee.engine_said(&line, pilots, now)
                }
                Heard::Lost(why) => {
                    // After a wrong token the engine hangs up. That is known.
                    if self.engine_trouble.as_deref() != Some(WRONG_TOKEN) {
                        self.engine_has(Some(&why));
                    }
                    self.referee.engine_lost();
                    Vec::new()
                }
            };
            self.put(what);
        }
    }

    fn engine_has(&mut self, trouble: Option<&str>) {
        if self.engine_trouble.as_deref() != trouble {
            log(&format!(
                "Match Engine Server: {}",
                trouble.unwrap_or("connected")
            ));
            self.engine_trouble = trouble.map(str::to_string);
        }
    }

    /// Call everything off, bring everybody home, and go.
    fn farewell(&mut self, zone: &mut Zone, socket: &UdpSocket) {
        let what = self.referee.close(zone.pilots());
        self.put(what);
        let began = Instant::now();
        while began.elapsed() < FAREWELL && !(self.outbox.is_empty() && zone.is_settled()) {
            let _ = self.receive(zone, socket);
            self.outbox.send(zone, self.now());
            self.flush(zone, socket);
        }
        zone.leave();
        self.flush(zone, socket);
    }
}

/// What is to be said and ordered in the zone, each at a speed that the zone
/// bears.
struct Outbox {
    orders: VecDeque<Do>,
    /// To a whole side, such as GO! These go first.
    calls: VecDeque<Do>,
    /// To one pilot about their match.
    chat: VecDeque<Do>,
    /// To pilots who asked something.
    answers: VecDeque<Do>,
    speed: Speed,
    talk: Talk,
}

impl Outbox {
    /// More waiting answers than this would come too late to be of use.
    const MOST_ANSWERS: usize = 40;
    /// The same for one pilot and what they hear about their match.
    const MOST_EACH: usize = 8;
    /// The same for the arena.
    const MOST_NEWS: usize = 100;

    fn new(lines_per_s: u32, chat_limit: u32) -> Self {
        Self {
            orders: VecDeque::new(),
            calls: VecDeque::new(),
            chat: VecDeque::new(),
            answers: VecDeque::new(),
            speed: Speed::new(lines_per_s),
            talk: Talk::new(chat_limit),
        }
    }

    fn put(&mut self, one: Do) {
        match one {
            Do::TellSide(..) => self.calls.push_back(one),
            Do::Tell(to, _) => {
                let is_same = |other: &&Do| matches!(other, Do::Tell(id, _) if *id == to);
                if self.chat.iter().filter(is_same).count() < Self::MOST_EACH {
                    self.chat.push_back(one);
                }
            }
            Do::Answer(..) if self.answers.len() < Self::MOST_ANSWERS => {
                self.answers.push_back(one);
            }
            Do::Answer(..) | Do::Ask(_) => {}
            Do::Announce(_) => {
                let is_news = |other: &&Do| matches!(other, Do::Announce(_));
                if self.orders.iter().filter(is_news).count() < Self::MOST_NEWS {
                    self.orders.push_back(one);
                }
            }
            Do::Look { .. } => {
                // Only the last one is of use.
                self.orders
                    .retain(|other| !matches!(other, Do::Look { .. }));
                self.orders.push_back(one);
            }
            Do::Order(..) | Do::Watch(_) => self.orders.push_back(one),
        }
    }

    fn is_empty(&self) -> bool {
        self.orders.is_empty() && !self.has_lines()
    }

    fn has_lines(&self) -> bool {
        !(self.calls.is_empty() && self.chat.is_empty() && self.answers.is_empty())
    }

    fn clear(&mut self) {
        self.orders.clear();
        self.calls.clear();
        self.chat.clear();
        self.answers.clear();
        self.talk.forget();
    }

    fn next_line(&mut self) -> Option<Do> {
        let queues = [&mut self.calls, &mut self.chat, &mut self.answers];
        queues.into_iter().find_map(VecDeque::pop_front)
    }

    fn send(&mut self, zone: &mut Zone, now_ms: u64) {
        while !self.orders.is_empty() && self.speed.allows(now_ms) {
            match self.orders.pop_front() {
                Some(Do::Announce(line)) => zone.announce(&line),
                Some(Do::Order(id, line)) => zone.order(id, &line),
                Some(Do::Watch(id)) => zone.send_to_watch(id),
                Some(Do::Look { id, x, y }) => {
                    let at = Spot {
                        x,
                        y,
                        is_safe: false,
                    };
                    zone.watch(id);
                    zone.place(at, now_ms);
                }
                _ => {}
            }
        }
        while self.has_lines() && self.talk.allows(zone.taken(), now_ms) {
            match self.next_line() {
                Some(Do::Tell(id, line) | Do::Answer(id, line)) => zone.tell(id, &line),
                Some(Do::TellSide(id, line)) => zone.tell_side(id, &line),
                _ => {}
            }
            self.talk.said(zone.given());
        }
    }
}

fn open(address: &str) -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    // Datagrams from anywhere else do not reach us from here on.
    socket.connect(address)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// So many lines in a second, with a few at once.
struct Speed {
    per_s: u32,
    /// In thousandths of a line.
    room: u64,
    last_ms: u64,
}

impl Speed {
    fn new(per_s: u32) -> Self {
        Self {
            per_s,
            room: 0,
            last_ms: 0,
        }
    }

    fn allows(&mut self, now_ms: u64) -> bool {
        let passed = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        let most = u64::from(self.per_s) * 2_000;
        self.room = (self.room + passed.min(10_000) * u64::from(self.per_s)).min(most);
        let has_room = self.room >= 1_000;
        if has_room {
            self.room -= 1_000;
        }
        has_room
    }
}

/// Chat, for a zone that throws out who says too much at once.
///
/// What counts is when the zone takes a line. After a lost datagram it gets
/// everything behind it in one go. So a line counts from the moment in which
/// the zone said that it has it, and until then in any case.
struct Talk {
    most: usize,
    /// The number of each line, and when we heard that the zone has it.
    said: VecDeque<(u64, Option<u64>)>,
}

impl Talk {
    /// subgame counts up to its `QuickMessageLimit` in about 1.6 seconds.
    const WINDOW_MS: u64 = 1_750;

    fn new(limit: u32) -> Self {
        Self {
            most: limit as usize - 1,
            said: VecDeque::new(),
        }
    }

    fn allows(&mut self, taken: u64, now_ms: u64) -> bool {
        for (number, since) in &mut self.said {
            if since.is_none() && *number <= taken {
                *since = Some(now_ms);
            }
        }
        while let Some((_, Some(since))) = self.said.front()
            && since + Self::WINDOW_MS <= now_ms
        {
            self.said.pop_front();
        }
        self.said.len() < self.most
    }

    fn said(&mut self, number: u64) {
        self.said.push_back((number, None));
    }

    fn forget(&mut self) {
        self.said.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_counts_from_when_the_zone_has_it() {
        let mut talk = Talk::new(3);
        for number in 1..=2 {
            assert!(talk.allows(0, 1_000));
            talk.said(number);
        }
        // Nothing arrived yet, however long it takes.
        assert!(!talk.allows(0, 9_000));
        assert!(!talk.allows(1, 9_100));
        assert!(!talk.allows(2, 10_000));
        assert!(talk.allows(2, 9_100 + Talk::WINDOW_MS));
        talk.said(3);
        assert!(!talk.allows(3, 11_000));
        assert!(talk.allows(3, 10_000 + Talk::WINDOW_MS));
    }

    /// However slow the zone wants it, looking around does not pile up.
    #[test]
    fn one_look_waits_at_most() {
        for per_s in [1, 3, 30] {
            let mut outbox = Outbox::new(per_s, 8);
            for x in 1..=50 {
                outbox.put(Do::Look { id: 1, x, y: 1 });
                outbox.put(Do::Order(1, "*shipreset".to_string()));
            }
            let is_look = |one: &&Do| matches!(one, Do::Look { .. });
            let looks: Vec<&Do> = outbox.orders.iter().filter(is_look).collect();
            assert_eq!(looks, [&Do::Look { id: 1, x: 50, y: 1 }]);
        }
    }

    /// A match hears GO! before one pilot hears about themselves, and nobody
    /// has more than a few lines waiting.
    #[test]
    fn lines_for_one_do_not_hold_up_a_match() {
        let mut outbox = Outbox::new(30, 8);
        for _ in 0..1_000 {
            outbox.put(Do::Tell(1, "Welcome back.".to_string()));
        }
        outbox.put(Do::Tell(2, "Type !yes".to_string()));
        outbox.put(Do::TellSide(3, "GO!".to_string()));
        assert_eq!(outbox.next_line(), Some(Do::TellSide(3, "GO!".to_string())));
        let waiting: Vec<Do> = std::iter::from_fn(|| outbox.next_line()).collect();
        assert!(waiting.len() < 20, "{} lines", waiting.len());
        assert!(waiting.contains(&Do::Tell(2, "Type !yes".to_string())));
    }
}
