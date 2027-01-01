// SPDX-License-Identifier: MIT
//! The referee alone, with an engine and a zone that the test plays, and two
//! tests of the whole program under load.

mod common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, UdpSocket};
use std::path::Path;
use std::time::{Duration, Instant};

use common::{Adapter, Kind, Matches, TestZone, Tester, folder};
use serde_json::{Value, json};
use zone_adapter::link::{Link, word};
use zone_adapter::referee::{Do, Referee};
use zone_adapter::settings::Settings;
use zone_adapter::zone::{Login, Pilot, Said, WATCHING, Zone, ZoneEvent};

type Pilots = BTreeMap<u16, Pilot>;

/// A referee with an engine that the test plays.
struct Desk {
    r: Referee,
    pilots: Pilots,
    now: u64,
    said: Vec<Do>,
}

fn pilot(name: &str, ship: u8, team: u16) -> Pilot {
    Pilot {
        name: name.into(),
        ship,
        team,
    }
}

fn sides(list: &[&[&str]]) -> Value {
    json!(
        list.iter()
            .map(|s| s.iter().map(|n| json!({"player": n})).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    )
}

impl Desk {
    fn new(per_side: &str) -> Self {
        Self::with(json!({
            "modes": [{ "format": "f", "names": [per_side], "win": { "rounds": 2 } }],
        }))
    }
    fn with(changes: Value) -> Self {
        let mut settings = json!({
            "zone": { "address": "x:1", "name": "MatchBot", "password": { "env": "U" } },
            "match_engine": { "address": "x:2", "token": { "env": "U" }, "server": "s" },
            "fields": { "1": { "teams": [10, 11], "spawns": [[100, 200], [300, 400]] } },
            "staff": ["Boss"], "countdown_s": 1,
        });
        for (field, value) in changes.as_object().unwrap() {
            settings[field] = value.clone();
        }
        let mut desk = Self {
            r: Referee::new(Settings::parse(&settings.to_string(), Path::new("")).unwrap()),
            pilots: Pilots::new(),
            now: 1_000_000,
            said: Vec::new(),
        };
        desk.hello("run-1");
        desk.r.zone_ready(&Pilots::new());
        desk
    }
    fn hello(&mut self, run: &str) {
        let out = self.r.engine_connected("t");
        let Do::Ask(hello) = &out[0] else { panic!() };
        self.engine(json!({ "ok": true, "id": hello["id"], "run": run }));
    }
    fn engine(&mut self, line: Value) -> Vec<Do> {
        let out = self.r.engine_said(&line, &self.pilots, self.now);
        self.said.extend(out.clone());
        out
    }
    /// Answer the last request of this kind.
    fn answer(&mut self, what: &str, mut answer: Value) -> Vec<Do> {
        let id = self.said.iter().rev().find_map(|d| match d {
            Do::Ask(v) if v["do"] == what => Some(v["id"].clone()),
            _ => None,
        });
        answer["id"] = id.unwrap_or_else(|| panic!("no {what} was asked"));
        self.engine(answer)
    }
    fn zone(&mut self, event: ZoneEvent) -> Vec<Do> {
        let out = self.r.zone_said(&event, &self.pilots, self.now);
        self.said.extend(out.clone());
        out
    }
    fn say(&mut self, from: u16, text: &str) -> Vec<Do> {
        self.zone(ZoneEvent::Chat {
            from,
            kind: Said::Public,
            text: text.into(),
        })
    }
    fn change(&mut self, id: u16, ship: u8, team: u16) -> Vec<Do> {
        let before = self.pilots[&id].clone();
        let p = self.pilots.get_mut(&id).unwrap();
        (p.ship, p.team) = (ship, team);
        self.zone(ZoneEvent::Changed { id, before })
    }
    fn pass(&mut self, ms: u64) -> Vec<Do> {
        let mut all = Vec::new();
        for _ in 0..ms / 100 {
            self.now += 100;
            all.extend(self.r.tick(&self.pilots, self.now));
        }
        self.said.extend(all.clone());
        all
    }
    fn formed(&mut self, reference: &str, who: &Value) -> Vec<Do> {
        self.engine(
            json!({ "event": "match_formed", "match": reference, "format": "f",
            "place": { "server": "s", "arena": "public", "slot": "1" }, "sides": who }),
        )
    }
    fn ready(&mut self, reference: &str) -> Vec<Do> {
        self.engine(json!({ "event": "match_ready", "match": reference }))
    }
    /// Everybody is flying.
    fn fly(&mut self, reference: &str, who: &[&[&str]]) {
        for (at, name) in who.iter().copied().flatten().enumerate() {
            self.pilots.insert(at as u16, pilot(name, 0, 0));
        }
        self.formed(reference, &sides(who));
        self.ready(reference);
        for (side, names) in who.iter().enumerate() {
            for name in *names {
                let id = *self.pilots.iter().find(|(_, p)| p.name == *name).unwrap().0;
                self.change(id, 0, 10 + side as u16);
            }
        }
        self.answer("start", json!({ "ok": true }));
        let out = self.pass(1_500);
        assert!(has(&out, "GO!"), "{out:?}");
    }
}

fn has(out: &[Do], part: &str) -> bool {
    out.iter().any(|d| format!("{d:?}").contains(part))
}

// 1. The loop of the program ---------------------------------------------

/// Positions of ships come all the time in a busy zone. They must not keep
/// the bot from answering.
#[test]
fn a_busy_zone_does_not_stop_the_bot() {
    let zone = TestZone::start();
    let matches = Matches::start(folder(), "127.0.0.1:0");
    let front = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = front.local_addr().unwrap();
    let real = zone.address;
    std::thread::spawn(move || {
        front.set_nonblocking(true).unwrap();
        let back = UdpSocket::bind("127.0.0.1:0").unwrap();
        back.connect(real).unwrap();
        back.set_nonblocking(true).unwrap();
        let (mut bot, mut last, mut b) = (None, Instant::now(), [0; 2048]);
        loop {
            std::thread::sleep(common::MOMENT);
            while let Ok((n, from)) = front.recv_from(&mut b) {
                bot = Some(from);
                let _ = back.send(&b[..n]);
            }
            let Some(bot) = bot else { continue };
            while let Ok(n) = back.recv(&mut b) {
                let _ = front.send_to(&b[..n], bot);
            }
            // 250 small datagrams a second of a kind that is not known.
            if last.elapsed() > Duration::from_millis(4) {
                last = Instant::now();
                let _ = front.send_to(&[0x28; 16], bot);
            }
        }
    });
    let _adapter = Adapter::start(common::settings(address, matches.address, json!({})));
    let mut a = Tester::enter(real, "Anvil", 0);
    let began = Instant::now();
    while a.zone.find("MatchBot").is_none() {
        a.turn();
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "the bot never got in"
        );
    }
}

/// The way to the zone stands still for a second, again and again. Everything
/// then arrives at once, which must not look like flooding.
#[test]
fn a_bad_connection_does_not_get_the_bot_thrown_out() {
    let zone = TestZone::start_at("127.0.0.1:0", Kind::Subgame);
    let matches = Matches::start(folder(), "127.0.0.1:0");
    let front = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = front.local_addr().unwrap();
    let real = zone.address;
    std::thread::spawn(move || {
        front.set_nonblocking(true).unwrap();
        let back = UdpSocket::bind("127.0.0.1:0").unwrap();
        back.connect(real).unwrap();
        back.set_nonblocking(true).unwrap();
        let (mut bot, began, mut b) = (None, Instant::now(), [0; 2048]);
        let mut held: Vec<Vec<u8>> = Vec::new();
        loop {
            std::thread::sleep(common::MOMENT);
            while let Ok((n, from)) = front.recv_from(&mut b) {
                bot = Some(from);
                held.push(b[..n].to_vec());
            }
            if began.elapsed().as_millis() % 1_500 > 1_000 {
                for datagram in held.drain(..) {
                    let _ = back.send(&datagram);
                }
            }
            while let (Ok(n), Some(bot)) = (back.recv(&mut b), bot) {
                let _ = front.send_to(&b[..n], bot);
            }
        }
    });
    let changes = json!({ "chat_limit": 8 });
    let _adapter = Adapter::start(common::settings(address, matches.address, changes));
    let mut a = Tester::enter(real, "Anvil", 0);
    a.until("the bot", |a| {
        a.lines().any(|l| l.contains("Matches are open"))
    });
    for round in 0..3 {
        a.events.clear();
        // New names, for each has five answers in ten seconds.
        for name in ["C", "D", "E", "F"] {
            let mut one = Tester::enter(real, &format!("{name}{round}"), 0);
            for _ in 0..4 {
                one.say("!who");
            }
            one.until("an answer", |one| {
                one.lines().filter(|l| l.contains("In the queue")).count() == 4
            });
            one.leave();
        }
        a.turn();
        let is_out = |e: &ZoneEvent| matches!(e, ZoneEvent::Left(_, p) if p.name == "MatchBot");
        assert!(!a.events.iter().any(is_out), "{:?}", a.events);
    }
}

/// Six pilots type !help five times, which the limit for each allows.
#[test]
fn chat_of_others_does_not_make_pilots_miss_their_match() {
    let zone = TestZone::start_at("127.0.0.1:0", Kind::New);
    let matches = Matches::start(folder(), "127.0.0.1:0");
    let _adapter = Adapter::start(common::settings(
        zone.address,
        matches.address,
        json!({ "chat_limit": 8 }),
    ));
    let mut crowd: Vec<Tester> = ["C", "D", "E", "F", "G", "H"]
        .map(|n| Tester::enter(zone.address, n, 0))
        .into();
    let mut a = Tester::enter(zone.address, "Anvil", 0);
    let mut b = Tester::enter(zone.address, "Basalt", 0);
    std::thread::sleep(Duration::from_secs(4));
    for one in &mut crowd {
        for _ in 0..5 {
            one.say("!help");
        }
    }
    std::thread::sleep(Duration::from_millis(200));
    let began = Instant::now();
    a.say("!queue 1v1");
    b.say("!queue 1v1");
    a.hear("Type !yes");
    let waited = began.elapsed();
    a.say("!yes");
    b.hear("Type !yes");
    b.say("!yes");
    a.until("an end", |a| {
        a.lines()
            .any(|l| l.contains("GO!") || l.contains("not ready"))
    });
    assert!(
        a.lines().any(|l| l.contains("GO!")),
        "the question came after {waited:?}: {:?}",
        a.lines().collect::<Vec<_>>()
    );
}

// 2. Matches that never end ------------------------------------------------

/// The engine was restarted during a match, which is allowed. Then the zone
/// restarts, and the pilots do not come back.
#[test]
fn a_match_ends_when_zone_and_engine_were_both_restarted() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.r.engine_lost();
    d.hello("run-2");
    d.pilots.clear();
    d.r.zone_lost();
    let pilots = d.pilots.clone();
    d.r.zone_ready(&pilots);
    // The engine does not know the match: refused, and nobody listens.
    d.pass(3_600_000);
    d.pilots.insert(5, pilot("Anvil", 0, 0));
    d.zone(ZoneEvent::Came(5));
    let out = d.say(5, "!queue 1v1");
    assert!(!has(&out, "You are in a match"), "{out:?}");
}

/// The zone moves the bot, or starts its arena again: everybody is gone at
/// once, without a goodbye for each.
#[test]
fn a_pilot_who_is_not_there_is_missing_however_they_left() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.pilots.remove(&1);
    d.zone(ZoneEvent::Entered);
    let out = d.pass(3_600_000);
    assert!(has(&out, "\"result\""), "no result after an hour: {out:?}");
}

/// The answer to `start` is lost with the connection. The same run goes on.
#[test]
fn a_match_starts_when_the_answer_to_start_was_lost() {
    let mut d = Desk::new("1v1");
    for (id, name) in [(0, "Anvil"), (1, "Basalt")] {
        d.pilots.insert(id, pilot(name, 0, 0));
    }
    let who = sides(&[&["Anvil"], &["Basalt"]]);
    d.formed("m1", &who);
    d.ready("m1");
    d.r.engine_lost();
    d.hello("run-1");
    d.answer(
        "matches",
        json!({ "ok": true, "to_clear": [], "matches": [{ "match": "m1",
        "state": "active", "place": { "server": "s", "arena": "public", "slot": "1" } }] }),
    );
    let out = d.pass(600_000);
    assert!(
        has(&out, "GO!") || has(&out, "cancel"),
        "nothing for ten minutes: {out:?}"
    );
}

/// The ready check ended while the connection was down.
#[test]
fn a_match_that_the_engine_does_not_have_any_more_is_over() {
    let mut d = Desk::new("1v1");
    for (id, name) in [(0, "Anvil"), (1, "Basalt")] {
        d.pilots.insert(id, pilot(name, 0, 0));
    }
    d.formed("m1", &sides(&[&["Anvil"], &["Basalt"]]));
    d.r.engine_lost();
    d.hello("run-1");
    d.answer(
        "matches",
        json!({ "ok": true, "to_clear": [], "matches": [] }),
    );
    d.pass(600_000);
    let out = d.say(0, "!queue 1v1");
    assert!(!has(&out, "You are in a match"), "{out:?}");
}

/// Staff can stop a match, also if the engine has ended it already.
#[test]
fn staff_can_stop_a_match_that_the_engine_lost() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.pilots.insert(9, pilot("Boss", WATCHING, 99));
    d.say(9, "!stop Anvil");
    d.answer(
        "cancel",
        json!({ "ok": false, "error": { "code": "unknown_match" } }),
    );
    let out = d.say(9, "!who");
    assert!(!has(&out, "Anvil vs Basalt"), "{out:?}");
}

/// The new run of the engine thinks that all places are free.
#[test]
fn two_matches_are_never_on_one_field() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.pilots.insert(2, pilot("Cinder", 0, 0));
    d.pilots.insert(3, pilot("Dynamo", 0, 0));
    d.r.engine_lost();
    d.hello("run-2");
    d.formed("m2", &sides(&[&["Cinder"], &["Dynamo"]]));
    let out = d.ready("m2");
    let orders: Vec<&Do> = out
        .iter()
        .filter(|o| matches!(o, Do::Order(2, c) if c == "*setfreq 10"))
        .collect();
    assert!(
        orders.is_empty(),
        "Cinder joins Anvil's team in a running match: {orders:?}"
    );
}

// 3. Pilots who are left behind ---------------------------------------------

/// Only the bot lost its connection. The pilots are still in the zone.
#[test]
fn pilots_go_home_when_the_bot_comes_back() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    let pilots = std::mem::take(&mut d.pilots);
    d.r.zone_lost();
    // run.rs hears the engine again with the first turn of the next
    // connection, when nobody is in the list yet.
    let mut out = d.engine(
        json!({ "event": "match_ended", "match": "m1", "reason": "cancelled",
        "clear_needed": true }),
    );
    d.pilots = pilots;
    out.extend(d.zone(ZoneEvent::Entered));
    let back = d.pilots.clone();
    out.extend(d.r.zone_ready(&back));
    out.extend(d.pass(60_000));
    assert!(
        has(&out, "your match is over") && has(&out, "*setfreq 0"),
        "{out:?}"
    );
}

/// Somebody who was gone for good flies again.
#[test]
fn who_is_gone_is_not_brought_into_the_match() {
    let mut d = Desk::new("2v2");
    d.fly("m1", &[&["Anvil", "Cinder"], &["Basalt", "Dynamo"]]);
    d.change(1, WATCHING, 99);
    let out = d.pass(31_000);
    assert!(has(&out, "Cinder left the match"));
    let out = d.change(1, 0, 0);
    assert!(!has(&out, "*setfreq 10"), "a ghost who cannot die: {out:?}");
}

/// Away for the moment in which the places were taken.
#[test]
fn who_was_away_at_the_start_goes_home_as_well() {
    let mut d = Desk::new("1v1");
    for (id, name) in [(0, "Anvil"), (1, "Basalt")] {
        d.pilots.insert(id, pilot(name, 3, 0));
    }
    d.formed("m1", &sides(&[&["Anvil"], &["Basalt"]]));
    d.pilots.remove(&1);
    d.ready("m1");
    d.answer("start", json!({ "ok": true }));
    d.pilots.insert(7, pilot("Basalt", 3, 0));
    d.zone(ZoneEvent::Came(7));
    d.change(7, 0, 11);
    d.pass(1_500);
    let out = d.engine(
        json!({ "event": "match_ended", "match": "m1", "reason": "cancelled",
        "clear_needed": true }),
    );
    assert!(
        out.iter()
            .any(|o| matches!(o, Do::Order(7, c) if c.starts_with("*setfreq"))),
        "{out:?}"
    );
}

// 4. Names -------------------------------------------------------------------

/// Two names of the zone must not become one name for the bot.
#[test]
fn another_name_is_not_the_name_of_staff() {
    let login = Login {
        name: "MatchBot".into(),
        password: "x".into(),
        arena: String::new(),
        create: false,
        ship: WATCHING,
        can_warp: false,
    };
    let mut zone = Zone::connect(login, 5, 0);
    let hello = zone.poll().unwrap();
    let mut server = Link::accept(word(&hello, 2).unwrap(), 0);
    zone.receive(&server.poll().unwrap(), 1);
    let mut entry = vec![0; 64];
    entry[0] = 3;
    entry[3..8].copy_from_slice(b"Bo\x90ss");
    server.send(&entry);
    server.tick(2);
    zone.receive(&server.poll().unwrap(), 3);
    assert_eq!(zone.find("Boss"), None, "{:?}", zone.pilots());
}

/// Zones take names in any case, and the engine does not.
#[test]
fn a_name_in_another_case_is_the_same_player() {
    let mut d = Desk::new("1v1");
    let mut names = Vec::new();
    for (id, name) in [(0, "Anvil"), (1, "ANVIL")] {
        d.pilots = [(id, pilot(name, 0, 0))].into();
        for one in d.say(id, "!queue 1v1") {
            if let Do::Ask(v) = one {
                names.push(v["player"].clone());
            }
        }
    }
    assert_eq!(names[0], names[1]);
}

// 5. Smaller ones --------------------------------------------------------------

/// Two sides of six with long names: what to type is the most important.
#[test]
fn the_question_fits_in_a_line() {
    let names: Vec<String> = (0..12)
        .map(|n| format!("A-rather-long-name{n:02}"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut d = Desk::new("6v6");
    for (at, name) in names.iter().enumerate() {
        d.pilots.insert(at as u16, pilot(name, 0, 0));
    }
    let out = d.formed("m1", &sides(&[&names[..6], &names[6..]]));
    let Some(Do::Tell(_, line)) = out.iter().find(|o| matches!(o, Do::Tell(..))) else {
        panic!()
    };
    let sent: String = line.chars().take(zone_adapter::zone::MAX_LINE).collect();
    assert!(sent.contains("!yes"), "{sent}");
}

/// Who lost the connection gets their time. The other one does not win rounds
/// against nobody, and does not wait for ever.
#[test]
fn no_round_begins_without_an_opponent() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.change(1, WATCHING, 99);
    assert!(has(&d.pass(2_000), "Anvil takes the round. 1-0"));
    assert!(!has(&d.pass(20_000), "GO!"));
    // Back in time, with a moment to get ready.
    d.change(1, 0, 11);
    assert!(has(&d.pass(5_000), "GO!"));
    // Away again, and for good.
    d.change(1, WATCHING, 99);
    assert!(has(&d.pass(35_000), "\"result\""));
}

/// The bot is stopped with Ctrl+C.
#[test]
fn stopping_sends_everybody_home() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    let pilots = d.pilots.clone();
    let out = d.r.close(&pilots);
    for expected in ["cancel", "called off", "*setfreq 0"] {
        assert!(has(&out, expected), "{expected}: {out:?}");
    }
}

/// Nobody is moved before the engine agrees.
#[test]
fn a_match_that_may_not_start_moves_nobody() {
    let mut d = Desk::new("1v1");
    for (id, name) in [(0, "Anvil"), (1, "Basalt")] {
        d.pilots.insert(id, pilot(name, 0, 0));
    }
    d.formed("m1", &sides(&[&["Anvil"], &["Basalt"]]));
    let mut out = d.ready("m1");
    out.extend(d.answer(
        "start",
        json!({ "ok": false, "error": { "code": "wrong_state", "state": "ended" } }),
    ));
    assert!(!has(&out, "*warpto") && has(&out, "called off"), "{out:?}");
}

/// The result was saved, and the engine stopped before it could say so.
#[test]
fn a_result_that_was_counted_by_the_run_before_counts() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.change(1, WATCHING, 99);
    d.pass(40_000);
    d.r.engine_lost();
    d.hello("run-2");
    let out = d.answer(
        "result",
        json!({ "ok": true, "result": "already_counted",
        "ratings": [[{ "player": "anvil", "before": 1500, "after": 1516 }]] }),
    );
    assert!(
        has(&out, "1500 -> 1516") && has(&out, "Anvil wins"),
        "{out:?}"
    );
}

/// A staff command of some servers begins with a bar.
#[test]
fn a_bar_in_a_name_is_no_command() {
    let zone = TestZone::start();
    let mut bot = Tester::enter(zone.address, "MatchBot", WATCHING);
    let mut a = Tester::enter(zone.address, "Anvil", 0);
    bot.zone.announce("a|shutdown");
    bot.turn();
    assert!(!a.hear("shutdown").contains('|'));
}

#[test]
fn a_login_shows_no_password() {
    let login = Login {
        name: "B".into(),
        password: "hunter2".into(),
        arena: String::new(),
        create: false,
        ship: 8,
        can_warp: false,
    };
    assert!(!format!("{login:?}").contains("hunter2"));
}

// Calling off, coming back and being stubborn --------------------------------------------

fn ask_engine(address: std::net::SocketAddr, requests: &[Value]) -> Vec<Value> {
    let mut s = TcpStream::connect(address).unwrap();
    writeln!(
        s,
        "{}",
        json!({"do":"hello","protocol":1,"token":common::TOKEN})
    )
    .unwrap();
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    requests
        .iter()
        .map(|q| {
            writeln!(s, "{q}").unwrap();
            line.clear();
            r.read_line(&mut line).unwrap();
            serde_json::from_str(&line).unwrap()
        })
        .collect()
}

/// Ctrl+C while the bot asks who is ready.
#[test]
fn stopping_during_the_ready_check_punishes_nobody() {
    let zone = TestZone::start();
    use match_engine_server::{
        server::{Parts, Server},
        settings::Settings as Theirs,
        token::Token,
    };
    let theirs = json!({ "address": "127.0.0.1:0", "token": { "env": "U" }, "data_folder": "data",
        "formats": [{ "mode": "svs-1v1", "ready_ms": 5000 }],
        "penalties": { "no_answer": 2, "ladder": [{ "from_points": 1, "wait_ms": 60000 }] },
        "places": [{ "server": "test", "arena": "public", "slot": "1" }] });
    let theirs = Theirs::parse(&theirs.to_string(), &folder()).unwrap();
    let server =
        Server::start(theirs, Token::new(common::TOKEN).unwrap(), Parts::default()).unwrap();
    let adapter = Adapter::start(common::settings(zone.address, server.address(), json!({})));
    let mut a = Tester::enter(zone.address, "Anvil", 0);
    let mut b = Tester::enter(zone.address, "Basalt", 0);
    std::thread::sleep(Duration::from_secs(4));
    a.say("!queue 1v1");
    b.say("!queue 1v1");
    a.hear("Type !yes");
    drop(adapter);
    std::thread::sleep(Duration::from_secs(1));
    std::thread::sleep(Duration::from_secs(7));
    let p = [
        json!({"do":"penalty","player":"anvil"}),
        json!({"do":"penalty","player":"basalt"}),
        json!({"do":"queue"}),
        json!({"do":"matches"}),
    ];
    let p = ask_engine(server.address(), &p);
    assert!(p[..2].iter().all(|p| p["points"] == 0), "{p:?}");
    assert!(
        p[3]["matches"] == json!([]) && p[2]["groups"] == json!([]),
        "left behind in the engine: {p:?}"
    );
}

#[test]
fn staff_can_call_off_a_ready_check() {
    let zone = TestZone::start();
    let matches = Matches::start(folder(), "127.0.0.1:0");
    let _adapter = Adapter::start(common::settings(zone.address, matches.address, json!({})));
    let mut a = Tester::enter(zone.address, "Anvil", 0);
    let mut b = Tester::enter(zone.address, "Basalt", 0);
    let mut boss = Tester::enter(zone.address, "Boss", WATCHING);
    std::thread::sleep(Duration::from_secs(4));
    a.say("!queue 1v1");
    b.say("!queue 1v1");
    a.hear("Type !yes");
    boss.say("!stop Anvil");
    a.hear("called off");
    for _ in 0..200 {
        a.turn();
    }
    assert!(
        !a.lines().any(|l| l.contains("Type !yes")),
        "asked again at once"
    );
}

/// Leave, come back shortly before the limit, and leave again.
#[test]
fn nobody_can_hold_a_match_for_ever() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    let mut all = Vec::new();
    for _ in 0..120 {
        d.change(1, WATCHING, 99);
        all.extend(d.pass(29_000));
        d.change(1, 0, 11);
        all.extend(d.pass(1_000));
    }
    assert!(has(&all, "\"result\""), "no result after an hour");
}

/// The arena starts again. Both pilots are back before the bot is, so they
/// are in its list and no `Came` follows.
#[test]
fn who_is_in_the_new_list_is_not_missing() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    let list = std::mem::take(&mut d.pilots);
    d.pass(200);
    d.pilots = list;
    d.zone(ZoneEvent::Entered);
    let out = d.pass(40_000);
    assert!(!has(&out, "left the match"), "{out:?}");
}

#[test]
fn a_yes_while_the_engine_is_away_is_not_lost() {
    let mut d = Desk::new("1v1");
    for (id, name) in [(0, "Anvil"), (1, "Basalt")] {
        d.pilots.insert(id, pilot(name, 0, 0));
    }
    d.formed("m1", &sides(&[&["anvil"], &["basalt"]]));
    d.r.engine_lost();
    let out = d.say(0, "!yes");
    assert!(has(&out, "Ready: 1 of 2"));
    d.hello("run-1");
    let mut out = d.answer(
        "matches",
        json!({ "ok": true, "to_clear": [], "matches": [{ "match": "m1",
        "state": "ready_check", "place": { "server": "s", "arena": "public", "slot": "1" } }] }),
    );
    out.extend(d.say(0, "!yes"));
    assert!(has(&out, "accept"), "{out:?}");
}

#[test]
fn a_space_at_the_end_does_not_make_staff() {
    for name in [&b"Boss\xA0"[..], b"Boss\x85", b"Boss\x0B"] {
        let login = Login {
            name: "MatchBot".into(),
            password: "x".into(),
            arena: String::new(),
            create: false,
            ship: WATCHING,
            can_warp: false,
        };
        let mut zone = Zone::connect(login, 5, 0);
        let hello = zone.poll().unwrap();
        let mut server = Link::accept(word(&hello, 2).unwrap(), 0);
        zone.receive(&server.poll().unwrap(), 1);
        let mut entry = vec![0; 64];
        entry[0] = 3;
        entry[3..3 + name.len()].copy_from_slice(name);
        server.send(&entry);
        server.tick(2);
        zone.receive(&server.poll().unwrap(), 3);
        assert_eq!(zone.find("Boss"), None, "{name:?}");
    }
}

/// The bot was stopped after it came back and before it opened.
#[test]
fn stopping_right_after_coming_back_sends_home_as_well() {
    let mut d = Desk::new("1v1");
    d.fly("m1", &[&["Anvil"], &["Basalt"]]);
    d.r.zone_lost();
    let pilots = d.pilots.clone();
    let out = d.r.close(&pilots);
    assert!(has(&out, "*setfreq 0"), "{out:?}");
}
