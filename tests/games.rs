// SPDX-License-Identifier: MIT

//! Base duels, games that staff decides, groups and the words of a zone. The
//! referee alone, with a zone and an engine that the test plays.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use zone_adapter::referee::{Do, Referee};
use zone_adapter::settings::Settings;
use zone_adapter::zone::{Pilot, Said, Spot, WATCHING, ZoneEvent};

struct Desk {
    referee: Referee,
    pilots: BTreeMap<u16, Pilot>,
    now: u64,
    asked: Vec<Value>,
}

impl Desk {
    /// An evening with these pilots, who get the numbers from 0.
    fn new(names: &[&str], changes: Value) -> Self {
        let mut settings = json!({
            "zone": { "address": "x:1", "name": "MatchBot", "password": { "env": "U" } },
            "match_engine": { "address": "x:2", "token": { "env": "U" }, "server": "s" },
            "fields": { "1": { "teams": [10, 11], "spawns": [[100, 200], [300, 400]] } },
            "modes": [
                { "format": "one", "names": ["1v1"], "win": { "rounds": 2 } },
                { "format": "two", "names": ["2v2"], "win": { "rounds": 2 } },
            ],
            "staff": ["Boss"], "countdown_s": 1,
        });
        for (field, value) in changes.as_object().unwrap() {
            settings[field] = value.clone();
        }
        let settings = Settings::parse(&settings.to_string(), Path::new("")).unwrap();
        let pilot = |(id, name): (usize, &&str)| {
            let pilot = Pilot {
                name: name.to_string(),
                ship: 0,
                team: 0,
            };
            (id as u16, pilot)
        };
        let mut desk = Self {
            referee: Referee::new(settings),
            pilots: names.iter().enumerate().map(pilot).collect(),
            now: 1_000_000,
            asked: Vec::new(),
        };
        let out = desk.referee.engine_connected("t");
        desk.keep(&out);
        desk.answer("hello", json!({ "ok": true, "run": "run-1" }));
        let pilots = desk.pilots.clone();
        desk.referee.zone_ready(&pilots);
        desk
    }

    fn keep(&mut self, out: &[Do]) {
        self.asked.extend(out.iter().filter_map(|one| match one {
            Do::Ask(request) => Some(request.clone()),
            _ => None,
        }));
    }

    fn engine(&mut self, line: Value) -> Vec<Do> {
        let out = self.referee.engine_said(&line, &self.pilots, self.now);
        self.keep(&out);
        out
    }

    /// The last request of this kind.
    fn request(&self, what: &str) -> Value {
        let found = self
            .asked
            .iter()
            .rev()
            .find(|request| request["do"] == what);
        found
            .unwrap_or_else(|| panic!("no {what} was asked"))
            .clone()
    }

    fn answer(&mut self, what: &str, mut answer: Value) -> Vec<Do> {
        answer["id"] = self.request(what)["id"].clone();
        self.engine(answer)
    }

    fn zone(&mut self, event: ZoneEvent) -> Vec<Do> {
        let out = self.referee.zone_said(&event, &self.pilots, self.now);
        self.keep(&out);
        out
    }

    fn say(&mut self, from: u16, text: &str) -> Vec<Do> {
        // So that nobody is too fast.
        self.now += 10_000;
        self.zone(ZoneEvent::Chat {
            from,
            kind: Said::Private,
            text: text.into(),
        })
    }

    fn change(&mut self, id: u16, ship: u8, team: u16) -> Vec<Do> {
        let pilot = self.pilots.get_mut(&id).unwrap();
        let before = pilot.clone();
        (pilot.ship, pilot.team) = (ship, team);
        self.zone(ZoneEvent::Changed { id, before })
    }

    fn pass(&mut self, ms: u64) -> Vec<Do> {
        let mut all = Vec::new();
        for _ in 0..ms / 100 {
            self.now += 100;
            all.extend(self.referee.tick(&self.pilots, self.now));
        }
        self.keep(&all);
        all
    }

    fn die(&mut self, killed: u16, killer: u16) -> Vec<Do> {
        self.zone(ZoneEvent::Died { killer, killed })
    }

    fn at(&mut self, id: u16, x: u16, y: u16, is_safe: bool) -> Vec<Do> {
        let at = Spot { x, y, is_safe };
        self.zone(ZoneEvent::Moved { id, at })
    }

    /// A match from its forming to the first GO. Gives what was done for it.
    fn play(&mut self, format: &str, sides: &[&[u16]]) -> Vec<Do> {
        let name = |id: &u16| json!({ "player": self.pilots[id].name.to_lowercase() });
        let who: Vec<Vec<Value>> = sides.iter().map(|s| s.iter().map(name).collect()).collect();
        let mut out = self.engine(json!({
            "event": "match_formed", "match": "m1", "format": format, "sides": who,
            "place": { "server": "s", "arena": "public", "slot": "1" },
        }));
        out.extend(self.engine(json!({ "event": "match_ready", "match": "m1" })));
        for (side, ids) in sides.iter().enumerate() {
            for id in *ids {
                self.change(*id, 0, 10 + side as u16);
            }
        }
        out.extend(self.answer("start", json!({ "ok": true })));
        out.extend(self.pass(1_500));
        assert!(has(&out, "GO!"), "{out:?}");
        out
    }
}

fn has(out: &[Do], part: &str) -> bool {
    out.iter().any(|one| format!("{one:?}").contains(part))
}

fn is_put(out: &[Do], who: u16, x: u16, y: u16) -> bool {
    out.contains(&Do::Order(who, format!("*warpto {x} {y}")))
}

/// The private lines to this pilot.
fn lines(out: &[Do], to: u16) -> Vec<&str> {
    out.iter()
        .filter_map(|one| match one {
            Do::Answer(id, text) | Do::Tell(id, text) if *id == to => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

// Base duels ------------------------------------------------------------------

fn base_duel() -> Value {
    json!({
        "fields": { "1": { "teams": [10, 11], "bases": [
            { "name": "Canyon", "spawns": [[100, 200], [300, 200]], "waits": [[10, 20], [30, 20]] },
            { "name": "Harbor", "spawns": [[500, 600], [700, 600]], "waits": [[50, 60], [70, 60]] },
        ] } },
        "modes": [{ "format": "two", "names": ["2v2"], "win": {
            "rounds": 2, "ahead": 2, "decide_ms": 2500, "swap_sides": true,
            "safe_is_out": true, "reach_tiles": 6, "dead": "wait" } }],
        "respawn_ms": 1000,
    })
}

const TWO: &[&[u16]] = &[&[0, 1], &[2, 3]];
const NAMES: &[&str] = &["Anvil", "Basalt", "Cinder", "Dynamo"];

#[test]
fn rounds_go_from_base_to_base_and_sides_change_ends() {
    let mut desk = Desk::new(NAMES, base_duel());
    let out = desk.play("two", TWO);
    assert!(has(&out, "it begins at Canyon"));
    assert!(is_put(&out, 0, 100, 200) && is_put(&out, 3, 300, 200));
    desk.die(2, 0);
    desk.die(3, 0);
    let out = desk.pass(2_400);
    assert!(!has(&out, "round"), "the zone wants more time: {out:?}");
    let mut out = desk.pass(200);
    assert!(has(&out, "Anvil's team takes the round. 1-0. Next: Harbor"));
    out.extend(desk.pass(8_000));
    // At the other end now.
    assert!(
        is_put(&out, 0, 700, 600) && is_put(&out, 3, 500, 600),
        "{out:?}"
    );
    assert!(has(&out, "GO!"));
    let out = desk.say(2, "!teams");
    assert_eq!(lines(&out, 2)[0], "2v2 at Harbor, 1-0");
    assert_eq!(lines(&out, 2)[1], "Side 1: Anvil, Basalt");
}

/// The dead wait in their place, and a teammate brings them back.
#[test]
fn who_is_out_waits_and_comes_back_on_a_teammate() {
    let mut desk = Desk::new(NAMES, base_duel());
    desk.play("two", TWO);
    let mut out = desk.die(0, 2);
    out.extend(desk.pass(1_100));
    assert!(is_put(&out, 0, 10, 20), "{out:?}");
    assert!(!out.contains(&Do::Watch(0)));
    // Shot in there, they are put there again.
    desk.die(0, 2);
    assert!(is_put(&desk.pass(1_100), 0, 10, 20));
    let out = desk.zone(ZoneEvent::Attached { id: 0, to: 2 });
    assert!(!has(&out, "back"), "not on an opponent");
    desk.die(0, 2);
    let out = desk.zone(ZoneEvent::Attached { id: 0, to: 1 });
    assert!(has(&out, "Anvil is back in the round"));
    assert!(!is_put(&desk.pass(1_100), 0, 10, 20), "stays on that ship");
    desk.die(1, 2);
    assert!(!has(&desk.pass(5_000), "takes the round"), "Anvil flies");
}

/// Who comes back after a lost connection waits like the others.
#[test]
fn who_was_missing_waits_as_well() {
    let mut desk = Desk::new(NAMES, base_duel());
    desk.play("two", TWO);
    desk.change(0, WATCHING, 99);
    desk.pass(1_000);
    let out = desk.change(0, 0, 0);
    assert!(
        is_put(&out, 0, 10, 20) && !out.contains(&Do::Watch(0)),
        "{out:?}"
    );
    assert!(has(&out, "*setfreq 10"));
}

#[test]
fn a_safe_zone_counts_as_out_after_somebody_left_it() {
    let mut desk = Desk::new(NAMES, base_duel());
    desk.play("two", TWO);
    // The start may be a safe zone.
    for id in 0..4 {
        desk.at(id, 100, 200, true);
    }
    assert!(!has(&desk.pass(4_000), "round"));
    for id in [0, 1] {
        desk.at(id, 150, 200, false);
        desk.at(id, 100, 200, true);
    }
    let out = desk.pass(2_600);
    assert!(has(&out, "Cinder's team takes the round. 0-1"), "{out:?}");
}

/// What a zone told long ago says nothing about now.
#[test]
fn a_safe_zone_is_forgotten_without_news() {
    let mut desk = Desk::new(
        NAMES,
        json!({ "modes": [{ "format": "two", "names": ["2v2"],
        "win": { "rounds": 2, "safe_is_out": true, "decide_ms": 8000 } }] }),
    );
    desk.play("two", TWO);
    for id in [0, 1] {
        desk.at(id, 150, 200, false);
        desk.at(id, 100, 200, true);
    }
    assert!(!has(&desk.pass(60_000), "round"));
}

#[test]
fn who_gets_to_the_start_of_the_others_wins_the_round() {
    let mut desk = Desk::new(NAMES, base_duel());
    desk.play("two", TWO);
    // Still there from the round before, for this message was late.
    assert!(!has(&desk.at(0, 300, 200, false), "round"));
    desk.at(0, 200, 200, false);
    assert!(
        !has(&desk.at(2, 299, 200, false), "round"),
        "their own start"
    );
    desk.die(1, 2);
    desk.at(1, 200, 200, false);
    assert!(
        !has(&desk.at(1, 300, 200, false), "round"),
        "out of the round"
    );
    let out = desk.at(0, 296, 203, false);
    assert!(has(&out, "Anvil is at the start of the others!"));
    assert!(has(&out, "takes the round. 1-0"));
}

/// The bot looks where somebody flies, and only for rules that need it.
#[test]
fn the_bot_looks_at_everybody_who_flies() {
    let mut desk = Desk::new(NAMES, base_duel());
    desk.play("two", TWO);
    desk.at(2, 222, 211, false);
    desk.die(1, 2);
    let looks: Vec<Do> = desk.pass(3_000);
    let looked = |id| {
        looks
            .iter()
            .any(|one| matches!(one, Do::Look { id: at, .. } if *at == id))
    };
    assert!(
        looked(0) && !looked(1) && looked(2) && looked(3),
        "{looks:?}"
    );
    let place = Do::Look {
        id: 2,
        x: 222,
        y: 211,
    };
    assert!(looks.contains(&place));
    let mut plain = Desk::new(NAMES, json!({}));
    plain.play("two", TWO);
    assert!(!has(&plain.pass(3_000), "Look"));
}

/// Base duels, kills and elimination tell the arena what everybody did.
#[test]
fn the_result_has_kills_deaths_and_ratings() {
    let mut desk = Desk::new(NAMES, json!({}));
    desk.play("two", TWO);
    desk.die(3, 0);
    desk.die(2, 1);
    desk.pass(9_000);
    desk.die(3, 0);
    desk.die(2, 0);
    desk.pass(1_500);
    assert_eq!(desk.request("result")["pilots"][0]["player"], "anvil");
    let rated = |name: &str, after: i64| json!({ "player": name, "before": 1500, "after": after });
    let out = desk.engine(json!({
        "event": "match_ended", "match": "m1", "reason": "settled", "clear_needed": true,
        "ratings": [[rated("anvil", 1540), rated("basalt", 1520)],
            [rated("cinder", 1470), rated("dynamo", 1470)]],
    }));
    for line in [
        "2v2: Anvil's team wins 2-0",
        "2v2 kills-deaths (rating): Anvil 3-0 (1540), Basalt 1-0 (1520)",
        "2v2 kills-deaths (rating): Cinder 0-2 (1470), Dynamo 0-2 (1470)",
    ] {
        assert!(out.contains(&Do::Announce(line.into())), "{line}: {out:?}");
    }
}

// Other games -----------------------------------------------------------------

/// Out is out for the whole match, and then nobody has to stay.
#[test]
fn who_is_eliminated_may_leave_and_who_is_missing_plays_on() {
    let mut desk = Desk::new(
        NAMES,
        json!({ "modes": [{ "format": "two", "names": ["2v2"],
        "win": { "elimination": 1 } }] }),
    );
    desk.play("two", TWO);
    let out = desk.die(0, 2);
    assert!(has(&out, "Anvil is out. 0-1") && out.contains(&Do::Watch(0)));
    desk.pilots.remove(&0);
    let out = desk.pass(40_000);
    assert!(!has(&out, "Anvil") && !has(&out, "left_early"), "{out:?}");
    let pilot = desk.vanish(1);
    desk.pass(5_000);
    let out = desk.come(1, pilot);
    assert!(has(&out, "Play on") && is_put(&out, 1, 100, 200), "{out:?}");
    desk.die(2, 1);
    desk.die(3, 1);
    desk.pass(1_500);
    assert_eq!(desk.request("result")["ranks"], json!([1, 2]));
}

fn staff_game() -> Desk {
    let names = &["Anvil", "Basalt", "Boss", "Cinder"];
    Desk::new(
        names,
        json!({ "modes": [{ "format": "one", "names": ["race"], "win": "staff" }] }),
    )
}

#[test]
fn staff_names_the_winner_and_confirms_it() {
    let mut desk = staff_game();
    desk.play("one", &[&[0], &[1]]);
    // Whatever happens in there, it is a part of the game.
    desk.die(0, 1);
    desk.change(1, WATCHING, 99);
    assert!(!has(&desk.pass(60_000), "missing"));
    assert!(desk.say(0, "!winner Anvil").is_empty(), "not staff");
    assert!(desk.say(0, "!confirm").is_empty());
    assert!(has(&desk.say(2, "!winner Nobody"), "Name a pilot"));
    assert!(has(&desk.say(2, "!confirm"), "nothing to confirm"));
    let out = desk.say(2, "!winner basalt");
    assert!(has(&out, "race, Anvil vs Basalt: Basalt wins? !confirm"));
    desk.pass(31_000);
    assert!(
        has(&desk.say(2, "!confirm"), "nothing to confirm"),
        "too late"
    );
    desk.say(2, "!winner basalt");
    desk.say(2, "!confirm");
    assert_eq!(desk.request("result")["ranks"], json!([2, 1]));
    assert!(has(&desk.say(2, "!confirm"), "nothing to confirm"), "once");
}

#[test]
fn staff_can_say_that_it_was_a_draw() {
    let mut desk = staff_game();
    assert!(has(&desk.say(2, "!draw Anvil"), "Name a pilot"));
    desk.play("one", &[&[0], &[1]]);
    assert!(has(&desk.say(2, "!draw Anvil"), "a draw?"));
    desk.say(2, "!confirm");
    assert_eq!(desk.request("result")["ranks"], json!([1, 1]));
    let out = desk.engine(json!({
        "event": "match_ended", "match": "m1", "reason": "settled", "clear_needed": true,
        "ratings": [],
    }));
    let line = Do::Announce("race: a draw".into());
    assert!(out.contains(&line), "{out:?}");
}

#[test]
fn staff_does_not_decide_what_the_bot_can_count() {
    let mut desk = Desk::new(&["Anvil", "Basalt", "Boss"], json!({}));
    desk.play("one", &[&[0], &[1]]);
    assert!(has(
        &desk.say(2, "!winner Anvil"),
        "decides this one itself"
    ));
    assert!(has(&desk.say(2, "!confirm"), "nothing to confirm"));
}

/// The engine may put a match on any field, so all of them need the room.
#[test]
fn a_mode_that_does_not_fit_is_closed() {
    let mut desk = Desk::new(NAMES, json!({}));
    let sides = |count: usize| json!(vec![json!({ "min": 1, "max": 1 }); count]);
    desk.answer(
        "formats",
        json!({ "ok": true, "formats": [{ "format": "one", "sides": sides(8) }] }),
    );
    for mode in ["1v1", "2v2"] {
        let out = desk.say(0, &format!("!queue {mode}"));
        assert!(has(&out, "is not open at the moment"), "{out:?}");
    }
}

// Friends ---------------------------------------------------------------------

/// Anvil and Basalt are a group.
fn friends() -> Desk {
    let mut desk = Desk::new(NAMES, json!({}));
    let out = desk.say(0, "!group basalt");
    assert!(lines(&out, 1)[0].starts_with("Anvil wants to play on a side with you"));
    let out = desk.say(1, "!accept");
    assert_eq!(lines(&out, 0), ["You are a group: Anvil, Basalt"]);
    desk
}

#[test]
fn friends_queue_together() {
    let mut desk = friends();
    // Each of them can do it.
    desk.say(1, "!p 2v2");
    let join = desk.request("join");
    assert_eq!(
        join["players"],
        json!([{ "player": "basalt" }, { "player": "anvil" }])
    );
    let group = join["group"].as_str().unwrap().to_string();
    assert!(group.len() > 20, "nobody can have this name: {group}");
    let out = desk.answer("join", json!({ "ok": true }));
    assert!(lines(&out, 0)[0].starts_with("Basalt put your group in the queue for 2v2"));
    assert!(has(&desk.say(2, "!who"), "2v2 2"));
    // One of them leaves, and the engine tells it of the group.
    desk.say(0, "!leave");
    let event = json!({ "event": "left_queue", "group": group, "player": "anvil" });
    let out = desk.engine(event);
    assert_eq!(lines(&out, 1), ["Anvil took your group out of the queue."]);
    assert!(has(&desk.say(2, "!who"), "2v2 0"));
}

/// Nobody gets into a queue by what somebody else types.
#[test]
fn an_invitation_alone_does_nothing() {
    let mut desk = Desk::new(NAMES, json!({}));
    desk.say(0, "!group Basalt");
    assert!(has(&desk.say(0, "!group Basalt"), "was asked already"));
    desk.say(0, "!queue 2v2");
    assert_eq!(desk.request("join")["player"], "anvil");
    desk.answer("join", json!({ "ok": true }));
    // Not while one of them waits: the other would be in the queue at once.
    assert!(has(&desk.say(1, "!accept"), "out of the queue"));
    desk.pass(60_000);
    assert!(has(&desk.say(1, "!accept"), "Nobody asked you"), "too old");
    assert!(has(&desk.say(0, "!group"), "You are in no group"));
}

#[test]
fn a_group_ends_when_they_want_or_go() {
    let mut desk = friends();
    desk.say(0, "!queue 2v2");
    desk.answer("join", json!({ "ok": true }));
    let out = desk.say(1, "!ungroup");
    assert_eq!(desk.request("leave")["player"], "basalt");
    assert_eq!(lines(&out, 0), ["Basalt left your group."]);
    assert!(has(&desk.say(0, "!group"), "You are in no group"));

    let mut desk = friends();
    desk.pilots.remove(&1);
    assert!(has(
        &desk.say(0, "!queue 2v2"),
        "Basalt of your group is not here"
    ));
    desk.pass(61_000);
    desk.say(0, "!queue 2v2");
    assert_eq!(desk.request("join")["player"], "anvil", "alone again");
}

/// The match server was started again, and its queue is empty.
#[test]
fn a_group_is_put_back_into_the_queue_as_one() {
    let mut desk = friends();
    desk.say(0, "!queue 2v2");
    desk.answer("join", json!({ "ok": true }));
    desk.referee.engine_lost();
    desk.asked.clear();
    let out = desk.referee.engine_connected("t");
    desk.keep(&out);
    desk.answer("hello", json!({ "ok": true, "run": "run-2" }));
    let joins = desk.asked.iter().filter(|one| one["do"] == "join");
    assert_eq!(joins.count(), 1);
    assert_eq!(desk.request("join")["players"].as_array().unwrap().len(), 2);
}

#[test]
fn a_friend_who_says_no_takes_the_group_out() {
    let mut desk = friends();
    desk.say(0, "!queue 2v2");
    let group = desk.request("join")["group"].clone();
    desk.answer("join", json!({ "ok": true }));
    let out = desk.engine(json!({ "event": "dissolved", "group": group, "released": ["anvil"] }));
    assert!(lines(&out, 0)[0].contains("was not ready"));
    assert!(has(&desk.say(2, "!who"), "2v2 0"));
}

// Words -------------------------------------------------------------------------

#[test]
fn habits_of_players_are_understood() {
    let mut desk = Desk::new(NAMES, json!({}));
    for (line, what) in [
        ("!playing 2v2", "join"),
        ("!np", "leave"),
        ("!r Basalt:2v2", "rating"),
        ("!ladder 2v2:3", "top"),
        ("!even", "teams"),
    ] {
        desk.asked.clear();
        desk.say(0, line);
        desk.request(what);
    }
    desk.say(0, "!ladder 2v2:3");
    assert_eq!(desk.request("top")["count"], 15);
    let board: Vec<Value> = (0..12)
        .map(|at| json!({ "player": format!("p{at}"), "proven": 1800 - at }))
        .collect();
    let out = desk.answer("top", json!({ "ok": true, "players": board }));
    assert_eq!(lines(&out, 0), ["11. p10  1790", "12. p11  1789"]);
    // Without a mode it is the one of the last time, or the first one.
    desk.say(0, "!p");
    assert_eq!(desk.request("join")["formats"], json!(["one"]));
    desk.say(0, "!p 2v2");
    desk.answer("join", json!({ "ok": true }));
    desk.say(0, "!p");
    assert_eq!(desk.request("join")["formats"], json!(["two"]));
    assert!(has(&desk.say(0, "!teams"), "no match at the moment"));
}

#[test]
fn help_and_info_say_what_is_true() {
    let mut desk = Desk::new(&["Anvil", "Boss"], base_duel());
    let sides = json!([{ "min": 2, "max": 2 }, { "min": 2, "max": 2 }]);
    desk.answer(
        "formats",
        json!({ "ok": true, "formats": [{ "format": "two", "sides": sides, "rated": true,
            "starting_rating": 1500, "mmr": "openskill" }] }),
    );
    let out = desk.say(0, "!help");
    let help = lines(&out, 0);
    assert!(help.len() == 6 && !has(&out, "!winner"), "{help:?}");
    assert!(has(&desk.say(1, "!help"), "!winner"), "for staff");
    let out = desk.say(0, "!info");
    for part in [
        "First to 2 rounds and 2 ahead",
        "safe zone",
        "starts at 1500",
        "30 seconds",
    ] {
        assert!(has(&out, part), "{part}: {out:?}");
    }
    for line in help.iter().chain(&lines(&out, 0)) {
        assert!(line.len() <= 240, "{line}");
    }
}

/// A zone has its own words. They go the way of all chat.
#[test]
fn a_zone_can_put_its_own_words_in() {
    let texts = json!({ "texts": { "name": "Night League", "welcome": "*Hello!",
        "info": ["?One line", "Another"] } });
    let mut desk = Desk::new(NAMES, texts);
    assert!(has(&desk.say(0, "!help"), "Night League: 1v1, 2v2"));
    assert_eq!(lines(&desk.say(0, "!info"), 0), ["?One line", "Another"]);
    let out = desk.zone(ZoneEvent::Came(3));
    assert_eq!(out, [Do::Answer(3, "*Hello!".into())]);
    assert!(desk.zone(ZoneEvent::Came(3)).is_empty(), "once in an hour");
}

// Pilots who come and go --------------------------------------------------------

fn elimination() -> Value {
    json!({ "modes": [
        { "format": "two", "names": ["2v2"], "win": { "elimination": 3 } },
        { "format": "one", "names": ["1v1"], "win": { "elimination": 3 } },
    ] })
}

fn result_count(desk: &Desk) -> usize {
    let results = desk.asked.iter().filter(|one| one["do"] == "result");
    results.count()
}

impl Desk {
    fn vanish(&mut self, id: u16) -> Pilot {
        let pilot = self.pilots.remove(&id).unwrap();
        self.zone(ZoneEvent::Left(id, pilot.clone()));
        pilot
    }

    fn come(&mut self, id: u16, pilot: Pilot) -> Vec<Do> {
        self.pilots.insert(id, pilot);
        self.zone(ZoneEvent::Came(id))
    }
}

/// Into a ship and out of it, as fast as a program can.
#[test]
fn nobody_can_fill_the_chat_by_coming_and_going() {
    for changes in [base_duel(), elimination(), json!({})] {
        let mut desk = Desk::new(NAMES, changes);
        desk.play("two", TWO);
        let mut out = Vec::new();
        for _ in 0..300 {
            out.extend(desk.change(0, WATCHING, 10));
            out.extend(desk.pass(100));
            out.extend(desk.change(0, 0, 10));
            out.extend(desk.pass(100));
        }
        // A minute: one line in ten seconds, and that they are gone.
        let count = |is_it: &dyn Fn(&Do) -> bool| out.iter().filter(|one| is_it(one)).count();
        let about = |one: &Do| matches!(one, Do::Announce(text) if text.contains("Anvil"));
        assert!(count(&about) <= 8, "{} lines", count(&about));
        let private = count(&|one| matches!(one, Do::Tell(0, _)));
        assert!(private <= 14, "{private} private lines");
        let orders = count(&|one| matches!(one, Do::Order(0, _) | Do::Watch(0)));
        assert!(orders <= 150, "{orders} orders");
    }
}

/// The last thing that the arena hears is true, and it hears it soon.
#[test]
fn the_arena_hears_who_is_back() {
    let mut desk = Desk::new(NAMES, json!({}));
    desk.play("two", TWO);
    desk.change(0, WATCHING, 10);
    assert!(has(&desk.pass(100), "Anvil is missing"));
    desk.change(0, 0, 10);
    assert!(!has(&desk.pass(5_000), "Anvil is back"));
    assert!(has(&desk.pass(5_000), "Anvil is back"));
}

#[test]
fn who_comes_back_again_and_again_is_gone_at_last() {
    let mut goals = json!({ "modes": [{ "format": "two", "names": ["2v2"] }] });
    goals["modes"][0]["win"] = json!({ "goals": 5 });
    for changes in [goals, base_duel()] {
        let mut desk = Desk::new(NAMES, changes);
        desk.play("two", TWO);
        for time in 1..=4 {
            desk.change(0, WATCHING, 10);
            desk.pass(1_000);
            desk.change(0, 0, 10);
            let out = desk.pass(1_000);
            assert_eq!(has(&out, "Anvil left the match"), time == 4, "{time}");
        }
    }
}

#[test]
fn leaving_the_ship_costs_a_life() {
    let mut desk = Desk::new(NAMES, elimination());
    desk.play("one", &[&[0], &[1]]);
    desk.die(0, 1);
    desk.pass(4_000);
    desk.change(0, WATCHING, 10);
    desk.pass(1_000);
    desk.change(0, 0, 10);
    assert_eq!(lines(&desk.say(0, "!teams"), 0)[0], "1v1, 0-2");
    // At the last life there is no way out either.
    let out = desk.change(0, WATCHING, 10);
    assert!(has(&out, "Anvil is out. 0-3"), "{out:?}");
    desk.pass(1_500);
    assert_eq!(desk.request("result")["ranks"], json!([2, 1]));
}

/// Shot already, and not in a ship again yet: that was one death.
#[test]
fn nobody_dies_twice_by_leaving() {
    let mut desk = Desk::new(NAMES, elimination());
    desk.play("one", &[&[0], &[1]]);
    desk.die(0, 1);
    desk.change(0, WATCHING, 10);
    assert_eq!(lines(&desk.say(0, "!teams"), 0)[0], "1v1, 0-1");
}

#[test]
fn leaving_gives_the_others_a_kill() {
    let mut desk = Desk::new(
        NAMES,
        json!({ "modes": [{ "format": "one", "names": ["1v1"],
        "win": { "kills": 2 } }] }),
    );
    desk.play("one", &[&[0], &[1]]);
    desk.change(0, WATCHING, 10);
    desk.pass(1_000);
    desk.change(0, 0, 10);
    assert_eq!(lines(&desk.say(0, "!teams"), 0)[0], "1v1, 0-1");
    desk.change(0, WATCHING, 10);
    assert_eq!(desk.request("result")["ranks"], json!([2, 1]));
}

#[test]
fn one_lost_connection_is_forgiven() {
    let mut desk = Desk::new(NAMES, elimination());
    desk.play("one", &[&[0], &[1]]);
    for score in ["1v1, 0-0", "1v1, 0-1", "1v1, 0-2"] {
        let pilot = desk.vanish(0);
        desk.pass(2_000);
        desk.come(0, pilot);
        assert_eq!(lines(&desk.say(0, "!teams"), 0)[0], score);
    }
}

/// Zones send somebody to watch who is still loading the arena. That is not
/// their doing, and they get their ship again.
#[test]
fn the_zone_may_take_the_ship_of_who_just_came() {
    let mut desk = Desk::new(NAMES, elimination());
    desk.play("one", &[&[0], &[1]]);
    let pilot = desk.vanish(0);
    desk.pass(2_000);
    desk.come(0, pilot);
    desk.change(0, 0, 10);
    desk.pass(700);
    desk.change(0, WATCHING, 8025);
    let out = desk.pass(3_000);
    assert!(out.contains(&Do::Order(0, "*setship 1".into())), "{out:?}");
    desk.change(0, 0, 10);
    assert_eq!(lines(&desk.say(0, "!teams"), 0)[0], "1v1, 0-0");
    // Later it is their doing.
    desk.change(0, WATCHING, 8025);
    assert_eq!(lines(&desk.say(0, "!teams"), 0)[0], "1v1, 0-1");
}

#[test]
fn nobody_wins_when_both_are_gone() {
    for order in [[0, 1], [1, 0]] {
        for between in [0, 2_000] {
            let mut desk = Desk::new(NAMES, json!({}));
            desk.play("one", &[&[0], &[1]]);
            desk.vanish(order[0]);
            desk.pass(between);
            desk.vanish(order[1]);
            let out = desk.pass(40_000);
            assert!(has(&out, "does not count"), "{order:?} {between}: {out:?}");
            assert_eq!(result_count(&desk), 0);
            assert_eq!(desk.request("cancel")["match"], "m1");
        }
    }
}

#[test]
fn who_is_missing_wins_only_by_coming_back() {
    let mut desk = Desk::new(NAMES, json!({}));
    desk.play("one", &[&[0], &[1]]);
    desk.vanish(0);
    desk.pass(20_000);
    let pilot = desk.vanish(1);
    assert!(has(&desk.pass(15_000), "Anvil left the match"));
    assert_eq!(result_count(&desk), 0, "nobody is there");
    desk.come(1, pilot);
    desk.pass(200);
    assert_eq!(desk.request("result")["ranks"], json!([2, 1]));
}

/// Out at the last life is a result, whoever goes then.
#[test]
fn a_decided_score_stays() {
    let mut changes = elimination();
    changes["missing_ms"] = json!(0);
    let mut desk = Desk::new(NAMES, changes);
    desk.play("one", &[&[0], &[1]]);
    for _ in 0..3 {
        desk.die(0, 1);
        desk.pass(200);
    }
    desk.vanish(0);
    desk.vanish(1);
    desk.pass(2_000);
    assert_eq!(desk.request("result")["ranks"], json!([2, 1]));
}

#[test]
fn every_base_is_played_from_both_ends() {
    for count in 1..=4_u16 {
        let base = |at: u16| json!({ "spawns": [[100 + at, 200], [300 + at, 200]] });
        let bases: Vec<Value> = (0..count).map(base).collect();
        let mut desk = Desk::new(
            NAMES,
            json!({
                "fields": { "1": { "teams": [10, 11], "bases": bases } },
                "modes": [{ "format": "two", "names": ["2v2"],
                    "win": { "rounds": 20, "swap_sides": true } }],
            }),
        );
        let mut out = desk.play("two", TWO);
        let mut seen = Vec::new();
        for round in 0..count * 2 {
            let at = round % count;
            let ends = [100 + at, 300 + at].map(|x| is_put(&out, 0, x, 200));
            assert!(ends[0] != ends[1], "{count} bases, round {round}: {out:?}");
            seen.push((at, ends[0]));
            desk.die(2, 0);
            desk.die(3, 0);
            out = desk.pass(10_000);
        }
        seen.sort();
        seen.dedup();
        assert_eq!(
            seen.len(),
            usize::from(count) * 2,
            "{count} bases: {seen:?}"
        );
    }
}

/// Who waits is in a ship and can shoot. It changes nothing.
#[test]
fn who_waits_cannot_shoot_anybody_out() {
    let mut desk = Desk::new(NAMES, base_duel());
    desk.play("two", TWO);
    desk.die(0, 2);
    // That shot was fired before they died.
    desk.die(3, 0);
    desk.pass(1_500);
    desk.die(2, 0);
    let out = desk.pass(3_000);
    assert!(!has(&out, "takes the round"), "{out:?}");
    assert!(is_put(&out, 2, 300, 200), "back to their start");
    desk.die(2, 1);
    assert!(has(&desk.pass(3_000), "Anvil's team takes the round"));
}

#[test]
fn who_ungroups_during_the_ready_check_is_not_queued_again() {
    let mut desk = friends();
    desk.say(0, "!queue 2v2");
    let group = desk.request("join")["group"].clone();
    desk.answer("join", json!({ "ok": true }));
    let one = |name: &str| json!({ "player": name });
    desk.engine(json!({
        "event": "match_formed", "match": "m1", "format": "two",
        "sides": [[one("anvil"), one("basalt")], [one("cinder"), one("dynamo")]],
        "place": { "server": "s", "arena": "public", "slot": "1" },
    }));
    desk.say(1, "!ungroup");
    desk.asked.clear();
    desk.engine(json!({ "event": "match_ended", "match": "m1", "reason": "ready_check_failed" }));
    let out = desk.engine(json!({ "event": "requeued", "group": group }));
    desk.request("leave");
    for id in [0, 1] {
        assert!(lines(&out, id)[0].contains("out of the queue"), "{out:?}");
    }
    assert!(has(&desk.say(1, "!who"), "2v2 0"));
}

#[test]
fn who_is_refused_after_a_new_start_is_not_in_the_queue() {
    let mut desk = friends();
    desk.say(0, "!queue 2v2");
    desk.answer("join", json!({ "ok": true }));
    desk.referee.engine_lost();
    let out = desk.referee.engine_connected("t");
    desk.keep(&out);
    desk.answer("hello", json!({ "ok": true, "run": "run-2" }));
    let no = json!({ "ok": false, "error": { "code": "queue_full" } });
    let out = desk.answer("join", no);
    for id in [0, 1] {
        assert!(lines(&out, id)[0].contains("queue is full"), "{out:?}");
    }
    assert!(has(&desk.say(0, "!who"), "2v2 0"));
}

// Out, and the last ones vanish --------------------------------------------------

/// Everybody for themselves, with one life.
fn free_for_all() -> Desk {
    let mut desk = Desk::new(
        NAMES,
        json!({
            "fields": { "1": { "teams": [10, 11, 12],
                "spawns": [[100, 200], [300, 400], [500, 600]] } },
            "modes": [{ "format": "ffa", "names": ["ffa"], "win": { "elimination": 1 } }],
        }),
    );
    desk.play("ffa", &[&[0], &[1], &[2]]);
    desk
}

fn has_no_result(desk: &Desk) -> bool {
    result_count(desk) == 0 && desk.asked.iter().any(|one| one["do"] == "cancel")
}

#[test]
fn who_was_shot_out_does_not_win_when_the_last_ones_vanish() {
    for (has_left, between) in [(true, 0), (true, 3_000), (false, 0), (false, 3_000)] {
        let mut desk = free_for_all();
        desk.die(2, 0);
        desk.pass(2_000);
        if has_left {
            desk.vanish(2);
        }
        desk.vanish(0);
        desk.pass(between);
        desk.vanish(1);
        desk.pass(70_000);
        assert!(
            has_no_result(&desk),
            "{has_left} {between}: {:?}",
            desk.asked
        );
    }
}

#[test]
fn the_last_one_flying_wins_by_coming_back() {
    let mut desk = free_for_all();
    desk.die(2, 0);
    desk.pass(2_000);
    desk.vanish(0);
    desk.pass(5_000);
    let pilot = desk.vanish(1);
    desk.pass(26_000);
    assert_eq!(result_count(&desk), 0);
    desk.come(1, pilot);
    desk.pass(200);
    assert_eq!(desk.request("result")["ranks"], json!([3, 1, 2]));
}

#[test]
fn nobody_wins_an_elimination_that_everybody_left() {
    for between in [0, 3_000] {
        let mut desk = Desk::new(
            NAMES,
            json!({ "modes": [{ "format": "two", "names": ["2v2"], "win": { "elimination": 1 } }] }),
        );
        desk.play("two", TWO);
        desk.die(1, 2);
        desk.die(3, 0);
        desk.pass(2_000);
        for id in [1, 3, 0] {
            desk.vanish(id);
        }
        desk.pass(between);
        desk.vanish(2);
        desk.pass(70_000);
        assert!(has_no_result(&desk), "{between}: {:?}", desk.asked);
    }
}

/// Every way to win, with both orders, at once and one after the other.
#[test]
fn in_no_game_does_an_absent_side_win() {
    for win in [
        json!({ "rounds": 3 }),
        json!({ "goals": 3 }),
        json!({ "kills": 9 }),
        json!({ "elimination": 9 }),
        json!("staff"),
    ] {
        for (order, between) in [([0, 1], 0), ([1, 0], 0), ([0, 1], 3_000), ([1, 0], 3_000)] {
            let game = || {
                let modes = json!({ "modes": [{ "format": "one", "names": ["1v1"], "win": win }] });
                let mut desk = Desk::new(NAMES, modes);
                desk.play("one", &[&[0], &[1]]);
                // One of them is ahead. That decides nothing yet.
                desk.die(1, 0);
                desk.pass(4_000);
                desk
            };
            let mut desk = game();
            desk.vanish(order[0]);
            desk.pass(between);
            desk.vanish(order[1]);
            desk.pass(70_000);
            assert!(has_no_result(&desk), "{win} {order:?} {between}");
            // And who is there wins.
            let mut desk = game();
            desk.vanish(order[0]);
            desk.pass(70_000);
            let ranks = if order[0] == 0 { [2, 1] } else { [1, 2] };
            assert_eq!(desk.request("result")["ranks"], json!(ranks), "{win}");
        }
    }
}

// Holding a match up --------------------------------------------------------------

/// How long until the result, in ms, if these pilots are away for `away_ms`
/// and then there for `there_ms`, one group after the other, again and again.
fn held(desk: &mut Desk, groups: &[&[u16]], away_ms: u64, there_ms: u64) -> u64 {
    let began = desk.now;
    let is_open = |desk: &Desk| result_count(desk) == 0 && desk.now < began + 3_600_000;
    for who in groups.iter().cycle() {
        for (ship, time) in [(WATCHING, away_ms), (0, there_ms)] {
            for id in *who {
                let team = desk.pilots[id].team;
                desk.change(*id, ship, team);
            }
            // A moment that is shorter than our steps is possible as well.
            desk.now += time % 100;
            let pilots = desk.pilots.clone();
            let out = desk.referee.tick(&pilots, desk.now);
            desk.keep(&out);
            for _ in 0..time / 100 {
                if is_open(desk) {
                    desk.pass(100);
                }
            }
            if !is_open(desk) {
                return desk.now - began;
            }
        }
    }
    unreachable!()
}

const AWAY_MS: [u64; 5] = [10, 100, 1_000, 9_000, 29_000];
const THERE_MS: [u64; 5] = [10, 100, 2_300, 3_900, 7_100];

/// They can be away for 30 seconds in all. After each of three returns there
/// may be four seconds to count, or the time that they were there.
#[test]
fn one_pilot_cannot_hold_up_a_match() {
    for away_ms in AWAY_MS {
        for there_ms in THERE_MS {
            let rounds = json!({ "modes": [{ "format": "one", "names": ["1v1"],
                "win": { "rounds": 9 } }] });
            let mut desk = Desk::new(NAMES, rounds);
            desk.play("one", &[&[0], &[1]]);
            let time = held(&mut desk, &[&[1]], away_ms, there_ms);
            let most = 30_000 + 4 * there_ms.max(4_000);
            assert!(time <= most, "{away_ms}, {there_ms}: {time} ms");
            assert_eq!(desk.request("result")["ranks"], json!([1, 2]));
        }
    }
}

/// The same for each of them, whether they go together or take turns.
#[test]
fn a_whole_side_cannot_hold_up_a_match() {
    for away_ms in AWAY_MS {
        for there_ms in THERE_MS {
            for groups in [&[&[2, 3][..]][..], &[&[2], &[3]], &[&[2], &[3], &[2, 3]]] {
                let mut changes = base_duel();
                changes["modes"][0]["win"]["rounds"] = json!(20);
                let mut desk = Desk::new(NAMES, changes);
                desk.play("two", TWO);
                let time = held(&mut desk, groups, away_ms, there_ms);
                // In turns, one waits here until the other would be back.
                let most = 2 * (30_000 + 4 * there_ms.max(4_000)) + away_ms;
                assert!(time <= most, "{away_ms}, {there_ms}, {groups:?}: {time} ms");
                assert_eq!(desk.request("result")["ranks"], json!([1, 2]));
            }
        }
    }
}

// Orders that the zone does not carry out, or late --------------------------------

/// The zone leaves them where they are. The others do not wait for ever, and
/// the zone does not get the same order without end.
#[test]
fn who_never_gets_a_ship_is_missing() {
    for changes in [elimination(), json!({})] {
        let mut desk = Desk::new(NAMES, changes);
        desk.play("one", &[&[0], &[1]]);
        let mut pilot = desk.vanish(0);
        (pilot.ship, pilot.team) = (WATCHING, 8025);
        desk.pass(1_000);
        desk.come(0, pilot);
        let mut out = desk.pass(9_000);
        assert_eq!(result_count(&desk), 0);
        out.extend(desk.pass(60_000));
        let order = Do::Order(0, "*setship 1".into());
        let count = out.iter().filter(|one| **one == order).count();
        assert!((1..=6).contains(&count), "{count} orders");
        assert!(has(&out, "You left your match. Come back"), "{out:?}");
        assert_eq!(desk.request("result")["ranks"], json!([2, 1]));
    }
}

/// Out of the round and into a ship, just before the next one. Our order to
/// watch is on its way when everybody gets their ship.
#[test]
fn an_order_to_watch_does_not_last_into_the_next_round() {
    let mut desk = Desk::new(NAMES, json!({}));
    desk.play("two", TWO);
    desk.die(0, 2);
    desk.change(0, WATCHING, 10);
    desk.pass(4_000);
    desk.die(1, 2);
    desk.pass(1_100);
    desk.pass(2_800);
    assert!(desk.change(0, 0, 10).contains(&Do::Watch(0)));
    let out = desk.pass(400);
    assert!(is_put(&out, 0, 100, 200), "{out:?}");
    assert!(out.contains(&Do::Order(0, "*setship 1".into())), "{out:?}");
    // Now the zone does it, one after the other.
    let mut out = desk.change(0, WATCHING, 8025);
    out.extend(desk.change(0, 0, 10));
    out.extend(desk.pass(4_000));
    assert!(!has(&out, "You left") && !has(&out, "missing"), "{out:?}");
    assert!(has(&out, "GO!"));
}

#[test]
fn who_is_out_for_leaving_hears_why() {
    let goals = json!({ "goals": 5 });
    let modes = json!({ "modes": [{ "format": "two", "names": ["2v2"], "win": goals }] });
    let mut desk = Desk::new(NAMES, modes);
    desk.play("two", TWO);
    for time in 1..=4 {
        desk.change(0, WATCHING, 10);
        desk.pass(1_000);
        desk.change(0, 0, 10);
        let out = desk.pass(1_000);
        let count = lines(&out, 0)
            .iter()
            .filter(|l| l.contains("four times"))
            .count();
        assert_eq!(count, usize::from(time == 4), "{out:?}");
    }
    // Or for being away for too long.
    desk.change(1, WATCHING, 10);
    assert!(has(&desk.pass(31_000), "You were away for too long"));
}
