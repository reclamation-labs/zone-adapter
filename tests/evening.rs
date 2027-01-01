// SPDX-License-Identifier: MIT

//! Whole matches: a zone for tests, the real Match Engine Server, the real
//! program and pilots that the tests fly.

mod common;

use common::{Adapter, Kind, Matches, TestZone, Tester, folder, settings};
use serde_json::json;
use zone_adapter::zone::{WATCHING, ZoneEvent};

struct Evening {
    _adapter: Adapter,
    matches: Matches,
    zone: TestZone,
}

fn evening(changes: serde_json::Value) -> Evening {
    evening_on(Kind::New, changes)
}

fn evening_on(kind: Kind, changes: serde_json::Value) -> Evening {
    let zone = TestZone::start_at("127.0.0.1:0", kind);
    let matches = Matches::start(folder(), "127.0.0.1:0");
    let adapter = Adapter::start(settings(zone.address, matches.address, changes));
    Evening {
        _adapter: adapter,
        matches,
        zone,
    }
}

/// Two pilots in a duel that has begun.
fn duel(evening: &Evening) -> (Tester, Tester) {
    let mut a = Tester::enter(evening.zone.address, "Anvil", 0);
    let mut b = Tester::enter(evening.zone.address, "Basalt", 4);
    queue(&mut a, "1v1");
    queue(&mut b, "1v1");
    for one in [&mut a, &mut b] {
        one.hear("Type !yes");
        one.say("!yes");
    }
    a.hear("GO!");
    b.hear("GO!");
    (a, b)
}

/// The bot may need a moment until it has both connections.
fn queue(pilot: &mut Tester, mode: &str) {
    pilot.until("the bot", |p| p.zone.find("MatchBot").is_some());
    loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        pilot.say(&format!("!queue {mode}"));
        pilot.until("an answer", |p| {
            p.lines()
                .any(|l| l.contains("You are in the queue") || l.contains("not there"))
        });
        if pilot.lines().any(|l| l.contains("You are in the queue")) {
            pilot.hear("You are in the queue");
            return;
        }
        pilot.events.clear();
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

#[test]
fn a_duel_from_the_queue_to_the_rating() {
    a_duel_on(Kind::New);
}

#[test]
fn a_duel_on_subgame_has_the_same_end() {
    a_duel_on(Kind::Subgame);
}

fn a_duel_on(kind: Kind) {
    let chat_limit = if kind == Kind::Subgame { 8 } else { 200 };
    let evening = evening_on(kind, json!({ "chat_limit": chat_limit }));
    let (mut a, mut b) = duel(&evening);
    // Everybody is in their corner, in the ship they had.
    assert!(a.events.is_empty() || !a.events.contains(&ZoneEvent::Entered));
    a.until("the side", |a| a.me() == (0, 10));
    b.until("the side", |b| b.me() == (4, 11));
    b.die_by("Anvil");
    assert_eq!(a.hear("takes the round"), "1v1: Anvil takes the round. 1-0");
    // Out until the next round, and back for it.
    b.until("to watch", |b| b.me().0 == WATCHING);
    b.hear("GO!");
    assert_eq!(b.me(), (4, 11));
    a.die_by("Basalt");
    a.hear("1-1");
    a.hear("GO!");
    b.hear("GO!");
    b.die_by("Anvil");
    assert_eq!(a.hear("wins"), "1v1: Anvil wins 2-1");
    assert!(a.hear("Your rating").starts_with("Your rating: 1500 -> 16"));
    assert!(b.hear("Your rating").contains("(-"));
    // Back to where they came from.
    a.until("to be home", |a| a.me() == (0, 9_999));
    b.until("to be home", |b| b.me() == (4, 9_999));

    a.say("!rank");
    assert!(
        a.hear("Anvil, 1v1")
            .ends_with("still in the placement matches, 1 matches.")
    );
    a.say("!rank Basalt 1v1");
    a.hear("Basalt, 1v1: 13");
    a.say("!top 1v1");
    a.hear("Nobody has finished the placement matches");
    // Nobody is left locked out of their ship.
    b.zone.take_ship(WATCHING);
    b.until("to watch", |b| b.me().0 == WATCHING);
    b.zone.take_ship(5);
    b.until("to fly", |b| b.me().0 == 5);
    // The place is free again.
    queue(&mut a, "1v1");
    queue(&mut b, "1v1");
    a.hear("Type !yes");
}

#[test]
fn four_against_four_in_one_ship() {
    four_against_four_on(Kind::New, json!({ "ready_check": false }));
}

/// With the limit for chat that subgame has without a setting.
#[test]
fn eight_pilots_on_subgame_do_not_get_the_bot_thrown_out() {
    four_against_four_on(
        Kind::Subgame,
        json!({ "ready_check": false, "chat_limit": 8, "lines_per_s": 30 }),
    );
}

fn four_against_four_on(kind: Kind, changes: serde_json::Value) {
    let evening = evening_on(kind, changes);
    let names = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let mut pilots: Vec<Tester> = names
        .iter()
        .map(|n| Tester::enter(evening.zone.address, n, 0))
        .collect();
    for pilot in &mut pilots {
        queue(pilot, "bd");
    }
    for pilot in &mut pilots {
        pilot.hear("GO!");
        assert_eq!(pilot.me().0, 2, "everybody flies the Spider");
    }
    for round in 1..=2 {
        let teams: Vec<u16> = pilots.iter().map(|p| p.me().1).collect();
        assert_eq!(teams.iter().filter(|t| **t == 10).count(), 4);
        let killer = names[teams.iter().position(|t| *t == 10).unwrap()];
        for (pilot, team) in pilots.iter_mut().zip(teams) {
            if team == 11 {
                pilot.die_by(killer);
            }
        }
        for pilot in &mut pilots {
            pilot.hear(&format!("takes the round. {round}-0"));
            if round == 1 {
                pilot.hear("GO!");
            }
        }
    }
    for pilot in &mut pilots {
        pilot.hear("wins 2-0");
        pilot.hear("Your rating");
    }
    // The one who shot them all gained more than the others of the side.
    pilots[0].say("!even 4v4");
    pilots[0].hear("Even teams for 4v4");
}

#[test]
fn goals_decide_powerball() {
    let evening = evening(json!({}));
    let mut a = Tester::enter(evening.zone.address, "Anvil", 0);
    let mut b = Tester::enter(evening.zone.address, "Basalt", 0);
    queue(&mut a, "pb");
    queue(&mut b, "pb");
    for one in [&mut a, &mut b] {
        one.hear("Type !yes");
        one.say("!yes");
    }
    a.hear("GO!");
    // Being shot costs nothing here.
    b.die_by("Anvil");
    b.turn();
    assert_eq!(b.me().0, 0);
    a.say("!who");
    a.hear("pb: Anvil vs Basalt 0-0");
    b.say("GOAL");
    a.hear("0-1");
    for score in ["1-1", "2-1"] {
        a.say("GOAL");
        a.hear(score);
    }
    a.hear("pb: Anvil wins 2-1");
}

#[test]
fn who_walks_out_loses_and_who_comes_back_plays_on() {
    let evening = evening(json!({ "missing_ms": 4000 }));
    let (mut a, b) = duel(&evening);
    b.leave();
    a.hear("Basalt is missing");
    let mut b = Tester::enter(evening.zone.address, "Basalt", 4);
    b.hear("Welcome back");
    a.hear("1-0");
    a.hear("GO!");
    b.hear("GO!");
    // Watching is as good as leaving.
    b.zone.take_ship(WATCHING);
    b.hear("You left your match");
    a.hear("Anvil wins 2-0");
    a.hear("Your rating");
}

/// The others stand in their corners by then.
#[test]
fn who_comes_back_during_the_countdown_gets_to_the_corner_as_well() {
    let evening = evening_on(
        Kind::Subgame,
        json!({ "missing_ms": 20_000, "chat_limit": 8 }),
    );
    let (mut a, b) = duel(&evening);
    b.leave();
    a.hear("1-0");
    // Lined up for the next round, which waits for the other one.
    a.events.clear();
    a.until("the corner", |a| {
        a.events.contains(&ZoneEvent::Warped(100, 200))
    });
    let mut b = Tester::enter(evening.zone.address, "Basalt", 4);
    b.until("the corner", |b| {
        b.events.contains(&ZoneEvent::Warped(300, 400)) && b.me() == (4, 11)
    });
    b.hear("GO!");
    a.hear("GO!");
    a.die_by("Basalt");
    a.hear("1-1");
}

#[test]
fn a_pilot_who_is_gone_for_good_gives_the_match_away() {
    let evening = evening(json!({ "missing_ms": 0, "modes": [
        { "format": "svs-1v1", "names": ["1v1"], "win": { "rounds": 9 } } ] }));
    let (mut a, b) = duel(&evening);
    b.leave();
    a.hear("Basalt left the match");
    a.hear("Anvil wins");
    a.hear("Your rating");
}

#[test]
fn nobody_is_forced_to_play() {
    let evening = evening(json!({}));
    let mut a = Tester::enter(evening.zone.address, "Anvil", 0);
    let mut b = Tester::enter(evening.zone.address, "Basalt", 0);
    queue(&mut a, "1v1");
    a.say("!leave");
    a.hear("out of the queue");
    queue(&mut a, "1v1");
    queue(&mut b, "1v1");
    a.hear("Type !yes");
    b.hear("Type !yes");
    a.say("!yes");
    a.hear("Ready: 1 of 2");
    b.say("!no");
    a.hear("Somebody was not ready");
    a.say("!who");
    a.hear("1v1 1");
    // Leaving the arena leaves the queue.
    a.leave();
    let mut is_empty = false;
    while !is_empty {
        std::thread::sleep(std::time::Duration::from_millis(2_100));
        b.say("!who");
        is_empty = b.hear("In the queue").contains("1v1 0");
    }
}

#[test]
fn staff_can_call_a_match_off_and_nobody_else() {
    let evening = evening(json!({}));
    let (mut a, mut b) = duel(&evening);
    let mut boss = Tester::enter(evening.zone.address, "Boss", WATCHING);
    b.say("!stop Anvil");
    boss.until("the bot", |b| b.zone.find("MatchBot").is_some());
    boss.say("!stop nobody");
    boss.hear("Name a pilot");
    assert!(!a.lines().any(|l| l.contains("called off")));
    boss.say("!stop anvil");
    a.hear("called off");
    b.hear("called off");
    a.until("to be home", |a| a.me() == (0, 9_999));
}

/// The queue and the matches of the engine are gone after its restart. Pilots
/// need not do anything about it.
#[test]
fn the_match_server_starts_again_and_the_queue_is_still_there() {
    let mut evening = evening(json!({}));
    let mut a = Tester::enter(evening.zone.address, "Anvil", 0);
    let mut b = Tester::enter(evening.zone.address, "Basalt", 0);
    queue(&mut a, "1v1");
    let (folder, address) = (evening.matches.folder.clone(), evening.matches.address);
    evening.matches.stop();
    a.until("the end of the server", |a| {
        a.events.clear();
        a.say("!top");
        std::thread::sleep(std::time::Duration::from_millis(2_500));
        a.turn();
        a.lines().any(|l| l.contains("not there at the moment"))
    });
    evening.matches = Matches::start(folder, &address.to_string());
    queue(&mut b, "1v1");
    a.hear("Type !yes");
    b.hear("Type !yes");
}

#[test]
fn a_match_goes_on_while_the_match_server_is_away_and_does_not_count() {
    let mut evening = evening(json!({}));
    let (mut a, mut b) = duel(&evening);
    let (folder, address) = (evening.matches.folder.clone(), evening.matches.address);
    evening.matches.stop();
    b.die_by("Anvil");
    a.hear("1-0");
    b.hear("GO!");
    b.die_by("Anvil");
    a.hear("2-0");
    evening.matches = Matches::start(folder, &address.to_string());
    a.hear("does not count");
    a.until("to be home", |a| a.me() == (0, 9_999));
}

#[test]
fn the_zone_starts_again_and_the_bot_comes_back() {
    let mut evening = evening(json!({}));
    let (a, b) = duel(&evening);
    drop((a, b));
    let address = evening.zone.address;
    evening.zone.stop();
    evening.zone = TestZone::start_at(&address.to_string(), Kind::New);
    let mut a = Tester::enter(address, "Anvil", 0);
    let mut b = Tester::enter(address, "Basalt", 0);
    // The place of the match that was called off is free again.
    queue(&mut a, "1v1");
    queue(&mut b, "1v1");
    a.hear("Type !yes");
}

#[test]
fn a_bot_that_is_not_wanted_goes_away() {
    let zone = TestZone::start();
    let matches = Matches::start(folder(), "127.0.0.1:0");
    let mut settings = settings(zone.address, matches.address, json!({}));
    settings.name = "Banned".to_string();
    let why = Adapter::start(settings).wait().unwrap_err();
    assert_eq!(why, "the bot is locked out of the zone");
}

/// Anybody can type anything. The bot answers only what it knows, only so
/// often, and nobody can make it give orders.
#[test]
fn chat_cannot_hurt_the_bot() {
    let evening = evening(json!({}));
    let mut a = Tester::enter(evening.zone.address, "Anvil", 0);
    queue(&mut a, "1v1");
    a.say("!leave");
    a.hear("out of the queue");
    let long = format!("!rank {}", "x".repeat(300));
    let lines = [
        "!",
        "! ",
        "!!",
        "!queue nothing",
        "!queue 1v1\n*arena I own you",
        "!rank *shutdown",
        long.as_str(),
        "!stop",
        "!queue \u{1F600}",
        "*arena hello",
        "!top 9999",
    ];
    for line in lines {
        a.say(line);
        std::thread::sleep(std::time::Duration::from_millis(1_100));
    }
    // Let its patience for this pilot come back.
    std::thread::sleep(std::time::Duration::from_secs(11));
    a.turn();
    a.events.clear();
    for _ in 0..50 {
        a.say("!help");
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    a.turn();
    assert!(a.lines().count() <= 5 * 3 + 1, "{:?}", a.events);
    assert!(evening.zone.orders.try_iter().next().is_none());
}

/// What we repeat of a pilot's words must never reach the zone as a command.
#[test]
fn only_an_order_is_a_command() {
    let zone = TestZone::start();
    let mut bot = Tester::enter(zone.address, "MatchBot", WATCHING);
    let mut pilot = Tester::enter(zone.address, "Anvil", 0);
    bot.until("the pilot", |b| b.zone.find("Anvil").is_some());
    let id = bot.zone.find("Anvil").unwrap();
    for text in ["*sysop", " *sysop", "?quit", "", "\u{e9}*sysop"] {
        bot.zone.tell(id, text);
        bot.turn();
        assert_eq!(pilot.hear(""), format!("- {text}").trim_end());
    }
    assert!(zone.orders.try_iter().next().is_none());
    bot.zone.order(id, "*setfreq 7");
    bot.turn();
    pilot.until("the order", |p| p.me().1 == 7);
}

/// Four pilots, two of them friends, at two bases: the rules of a base duel
/// with what a zone tells of places and of who goes on whose ship.
#[test]
fn a_base_duel_with_places_and_friends() {
    for kind in [Kind::New, Kind::Subgame] {
        a_base_duel_on(kind);
    }
}

fn a_base_duel_on(kind: Kind) {
    let evening = evening_on(
        kind,
        json!({
            "fields": { "1": { "teams": [10, 11], "bases": [
                { "spawns": [[100, 200], [300, 200]], "waits": [[10, 20], [30, 20]] },
                { "spawns": [[500, 600], [700, 600]], "waits": [[50, 60], [70, 60]] },
            ] } },
            "modes": [{ "format": "eg-baseduel-2v2", "names": ["2v2"], "win": {
                "rounds": 3, "decide_ms": 1500, "swap_sides": true, "safe_is_out": true,
                "reach_tiles": 6, "dead": "wait" } }],
            "chat_limit": if kind == Kind::Subgame { 8 } else { 200 },
        }),
    );
    let mut pilots: Vec<Tester> = ["Anvil", "Basalt", "Cinder", "Dynamo"]
        .iter()
        .map(|name| Tester::enter(evening.zone.address, name, 0))
        .collect();
    for pilot in &mut pilots {
        pilot.until("the bot", |p| p.zone.find("MatchBot").is_some());
    }
    std::thread::sleep(std::time::Duration::from_secs(3));
    pilots[0].say("!group Dynamo");
    pilots[3].hear("wants to play on a side with you");
    pilots[3].say("!accept");
    pilots[0].hear("You are a group");
    pilots[0].say("!p");
    pilots[3].hear("put your group in the queue");
    pilots[1].say("!p");
    pilots[2].say("!p");
    for pilot in &mut pilots {
        pilot.hear("Type !yes");
        pilot.say("!yes");
    }
    for pilot in &mut pilots {
        pilot.hear("GO!");
    }
    let team = pilots[0].me().1;
    assert_eq!(pilots[3].me().1, team, "friends are on one side");
    let (us, them) = if team == 10 { (0, 1) } else { (1, 0) };
    let (own, other) = ([100, 300][us], [100, 300][them]);
    let moment = std::time::Duration::from_millis(1_500);

    // The first round: shot, back on a friend, and then at the other end.
    pilots[0].die_by("Basalt");
    let wait = ZoneEvent::Warped([10, 30][us], 20);
    pilots[0].until("the place to wait", |p| p.events.contains(&wait));
    let friend = pilots[0].zone.find("Dynamo").unwrap();
    pilots[0].zone.attach(friend);
    pilots[0].turn();
    pilots[1].hear("Anvil is back in the round");
    pilots[0].fly(200, 200, false, moment);
    pilots[0].fly(other, 200, false, moment);
    pilots[1].hear("Anvil is at the start of the others!");
    pilots[1].hear("takes the round");

    // The second one is at the other base, from the other end.
    let start = ZoneEvent::Warped([500, 700][them], 600);
    pilots[0].until("the other base", |p| p.events.contains(&start));
    for pilot in &mut pilots {
        pilot.hear("GO!");
    }
    // One is shot and the other hides.
    pilots[0].die_by("Basalt");
    pilots[3].fly(600, 600, false, moment);
    pilots[3].fly(own, 200, true, moment * 2);
    pilots[1].hear("takes the round. 1-1");
}
