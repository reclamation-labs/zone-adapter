// SPDX-License-Identifier: MIT

//! Everything between a zone and Match Engine Server: takes `!queue`, asks who
//! is ready, brings the pilots to their corners, counts rounds and tells the
//! engine who won.
//!
//! It gets what happened and the time, and says what to do. No network here.

mod commands;
mod course;
mod engine;
mod group;
mod places;
mod texts;
mod zone;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Value, json};

use crate::fight::{At, Fight, Step};
use crate::settings::{Base, Field, Settings, Tile};
use crate::zone::{Pilot, Said, WATCHING, ZoneEvent};

type Pilots = BTreeMap<u16, Pilot>;

/// What to do, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    /// To everybody in the arena.
    Announce(String),
    /// To a pilot about their match, which cannot wait.
    Tell(u16, String),
    /// To a pilot who asked something. May be dropped if too many ask.
    Answer(u16, String),
    /// To everybody on the frequency of this pilot.
    TellSide(u16, String),
    /// A command about a pilot, such as `*setship 1`.
    Order(u16, String),
    /// Out of the ship, until the next round or for good.
    Watch(u16),
    /// Look at this pilot, whom we expect at this tile.
    Look { id: u16, x: u16, y: u16 },
    /// A request for Match Engine Server. The `id` is in it.
    Ask(Value),
}

/// What a request was about, for its answer.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    Hello,
    Quiet,
    Join {
        /// Who asked for it, and the others of the group.
        names: Vec<String>,
        mode: usize,
        again: bool,
    },
    Leave {
        name: String,
    },
    Rank {
        to: String,
        about: String,
        mode: usize,
    },
    Top {
        to: String,
        mode: usize,
        page: usize,
    },
    Teams {
        to: String,
        mode: usize,
    },
    Matches,
    Formats,
    Start {
        reference: String,
    },
    Result {
        reference: String,
    },
    Cancel {
        reference: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    /// Waiting for `!yes`.
    Asking {
        yes: BTreeSet<String>,
    },
    /// The engine is asked whether the match may start.
    Starting,
    Countdown {
        begins_ms: u64,
        /// The number that was last, if there was one.
        said: Option<u32>,
    },
    Playing,
    /// Between two rounds.
    Pause {
        until_ms: u64,
    },
    /// The result is on its way.
    Reporting,
}

#[derive(Debug, Clone)]
struct Player {
    name: String,
    /// Where they were and what they flew before the match.
    home: Option<(u8, u16)>,
    ship: u8,
    /// Sent to watch by us until the next round.
    is_benched: bool,
    missing_since: Option<u64>,
    /// How long they were missing before, in the whole match.
    away_ms: u64,
    respawn_ms: Option<u64>,
    /// When we saw them on a wrong frequency first.
    astray_since: Option<u64>,
    /// Where they were last, and when we heard of it.
    spot: Option<Tile>,
    heard_ms: u64,
    /// Whether they were out of safe zones, and away from the start of the
    /// others, in this round.
    was_outside: bool,
    was_away: bool,
    /// How often they came back, and lost the connection, in this match.
    returns: u32,
    drops: u32,
    /// Whether the arena thinks that they are missing, and since when.
    said_missing: bool,
    said_ms: Option<u64>,
    /// When we told them that they left, and that they are back.
    left_ms: Option<u64>,
    welcome_ms: Option<u64>,
    /// When we sent them out of their ship.
    watch_ms: Option<u64>,
    /// Since when they watch and should fly.
    idle_ms: Option<u64>,
    /// When they came into the arena, during this match.
    came_ms: Option<u64>,
    /// The first of the last orders to them, and how many there were.
    orders: (u64, u32),
}

impl Player {
    fn new(name: String) -> Self {
        Self {
            name,
            home: None,
            ship: 0,
            is_benched: false,
            missing_since: None,
            away_ms: 0,
            respawn_ms: None,
            astray_since: None,
            spot: None,
            heard_ms: 0,
            was_outside: false,
            was_away: false,
            returns: 0,
            drops: 0,
            said_missing: false,
            said_ms: None,
            left_ms: None,
            welcome_ms: None,
            watch_ms: None,
            idle_ms: None,
            came_ms: None,
            orders: (0, 0),
        }
    }

    /// Whether an order can go out now. Who changes ships without a pause
    /// has to wait until we look for those who are astray.
    fn may_order(&mut self, now_ms: u64) -> bool {
        let (since, count) = self.orders;
        self.orders = if since + 2_000 <= now_ms {
            (now_ms, 1)
        } else {
            (since, count + 1)
        };
        self.orders.1 <= 3
    }

    /// The same for an order to watch. The zone needs a moment for it.
    fn may_watch(&mut self, now_ms: u64) -> bool {
        let may = self.watch_ms.is_none_or(|at| at + 2_000 <= now_ms);
        if may {
            self.watch_ms = Some(now_ms);
        }
        may
    }

    /// Whether our last order to watch may still be on its way.
    fn is_sent_out(&self, now_ms: u64) -> bool {
        self.watch_ms.is_some_and(|at| at + 3_000 > now_ms)
    }

    /// Where they are before the match moves them.
    fn remember(&mut self, pilots: &Pilots) {
        if self.home.is_none()
            && let Some(pilot) = find(pilots, &self.name).map(|id| &pilots[&id])
        {
            self.home = Some((pilot.ship, pilot.team));
            self.ship = if pilot.ship < WATCHING { pilot.ship } else { 0 };
        }
    }
}

struct Match {
    reference: String,
    mode: usize,
    slot: String,
    phase: Phase,
    players: Vec<Vec<Player>>,
    fight: Fight,
    result: Option<Value>,
    /// The base of the first round, and how many rounds came after it.
    base: usize,
    turn: usize,
    began_ms: Option<u64>,
    /// Whether the zone said where anybody is.
    has_places: bool,
}

impl Match {
    fn seat_of(&self, name: &str) -> Option<At> {
        self.players.iter().enumerate().find_map(|(side, players)| {
            let seat = players.iter().position(|p| same(&p.name, name))?;
            Some((side, seat))
        })
    }

    fn all(&self) -> impl Iterator<Item = &Player> {
        self.players.iter().flatten()
    }

    fn all_seats(&self) -> impl Iterator<Item = (At, &Player)> {
        self.players.iter().enumerate().flat_map(|(side, players)| {
            let seats = players.iter().enumerate();
            seats.map(move |(seat, player)| ((side, seat), player))
        })
    }

    fn is_playing(&self) -> bool {
        matches!(
            self.phase,
            Phase::Countdown { .. } | Phase::Playing | Phase::Pause { .. }
        )
    }

    /// A side goes by the name of its first pilot.
    fn side_name(&self, side: usize) -> String {
        match self.players[side].as_slice() {
            [one] => one.name.clone(),
            [first, ..] => format!("{}'s team", first.name),
            [] => format!("Team {}", side + 1),
        }
    }

    fn score(&self) -> String {
        let score: Vec<String> = self.fight.score().iter().map(u32::to_string).collect();
        score.join("-")
    }
}

/// Somebody whose match ended while the bot was out of the zone.
struct Stray {
    name: String,
    home: (u8, u16),
    is_benched: bool,
}

/// What a pilot had of the patience of the bot.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Used {
    Short,
    Long,
    Warned,
}

/// What a member of the staff said about a match, until they say it again.
struct Decision {
    reference: String,
    winner: Option<usize>,
    until_ms: u64,
}

pub struct Referee {
    settings: Settings,
    matches: BTreeMap<String, Match>,
    strays: Vec<Stray>,
    /// Who queued through us, and for what. These are the names of the engine.
    queued: BTreeMap<String, usize>,
    /// What they queued for last, for the engine may put them back.
    last_mode: BTreeMap<String, usize>,
    /// Friends who queue together, by the names of the zone.
    groups: Vec<Vec<String>>,
    invitations: Vec<group::Invitation>,
    /// Who queued under the name of a group, for what the engine says of it.
    parties: BTreeMap<String, Vec<String>>,
    /// What the engine says about our modes.
    formats: BTreeMap<usize, Value>,
    /// Modes that the engine does not have, or that do not fit our fields.
    closed: BTreeSet<usize>,
    decisions: BTreeMap<String, Decision>,
    /// The base of each field that is next.
    next_base: BTreeMap<String, usize>,
    looks: usize,
    look_ms: u64,
    is_deaf: bool,
    /// Who heard our welcome, and when.
    welcomed: BTreeMap<String, u64>,
    asked: BTreeMap<u64, Asked>,
    next_ask: u64,
    /// The run of the engine, while it is connected.
    run: Option<String>,
    is_engine_ready: bool,
    is_open: bool,
    last_ping_ms: u64,
    /// When pilots gave their last commands, so nobody can make the bot shout.
    recent: BTreeMap<String, VecDeque<(u64, Used)>>,
    /// When everybody heard of even teams last.
    teams_ms: Option<u64>,
    out: Vec<Do>,
}

/// The name of a pilot for the engine. Zones do not care about the case of
/// names, and the engine does.
fn key(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// Names mean the same in any case.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value[field].as_str().unwrap_or("")
}

fn seconds(ms: u64) -> u64 {
    ms.div_ceil(1000)
}

impl Referee {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            matches: BTreeMap::new(),
            strays: Vec::new(),
            queued: BTreeMap::new(),
            last_mode: BTreeMap::new(),
            groups: Vec::new(),
            invitations: Vec::new(),
            parties: BTreeMap::new(),
            formats: BTreeMap::new(),
            closed: BTreeSet::new(),
            decisions: BTreeMap::new(),
            next_base: BTreeMap::new(),
            looks: 0,
            look_ms: 0,
            is_deaf: false,
            welcomed: BTreeMap::new(),
            asked: BTreeMap::new(),
            next_ask: 1,
            run: None,
            is_engine_ready: false,
            is_open: false,
            last_ping_ms: 0,
            recent: BTreeMap::new(),
            teams_ms: None,
            out: Vec::new(),
        }
    }

    fn done(&mut self) -> Vec<Do> {
        std::mem::take(&mut self.out)
    }

    fn ask(&mut self, mut request: Value, about: Asked) {
        let id = self.next_ask;
        self.next_ask += 1;
        request["id"] = json!(id);
        self.asked.insert(id, about);
        self.out.push(Do::Ask(request));
    }

    fn announce(&mut self, line: impl Into<String>) {
        self.out.push(Do::Announce(line.into()));
    }

    fn tell(&mut self, pilots: &Pilots, name: &str, line: impl Into<String>) {
        if let Some(id) = find(pilots, name) {
            self.out.push(Do::Tell(id, line.into()));
        }
    }

    fn reply(&mut self, pilots: &Pilots, name: &str, line: impl Into<String>) {
        if let Some(id) = find(pilots, name) {
            self.out.push(Do::Answer(id, line.into()));
        }
    }

    /// One line for each side, where everybody is on their frequency: zones
    /// throw out who says too much.
    fn tell_sides(&mut self, pilots: &Pilots, reference: &str, line: &str) {
        let Some(one) = self.matches.get(reference) else {
            return;
        };
        let teams = &self.settings.fields[&one.slot].teams;
        for (players, team) in one.players.iter().zip(teams) {
            let ids = players.iter().filter_map(|p| find(pilots, &p.name));
            let (there, elsewhere): (Vec<u16>, Vec<u16>) =
                ids.partition(|id| pilots[id].team == *team);
            if let Some(id) = there.first() {
                self.out.push(Do::TellSide(*id, line.to_string()));
            }
            for id in elsewhere {
                self.out.push(Do::Tell(id, line.to_string()));
            }
        }
    }

    /// The arena hears how a match goes. So do those who are out and watch.
    fn report_on(&mut self, reference: &str, line: &str) {
        if let Some(one) = self.matches.get(reference) {
            let shown = &self.settings.modes[one.mode].names[0];
            self.out.push(Do::Announce(format!("{shown}: {line}")));
        }
    }

    fn tell_match(&mut self, pilots: &Pilots, reference: &str, line: &str) {
        let Some(one) = self.matches.get(reference) else {
            return;
        };
        for player in one.all() {
            if let Some(id) = find(pilots, &player.name) {
                self.out.push(Do::Tell(id, line.to_string()));
            }
        }
    }
}

fn find(pilots: &Pilots, name: &str) -> Option<u16> {
    pilots
        .iter()
        .find(|(_, p)| same(&p.name, name))
        .map(|(id, _)| *id)
}
