// SPDX-License-Identifier: MIT

//! Everything between a zone and Match Engine Server: takes `!queue`, asks who
//! is ready, brings the pilots to their corners, counts rounds and tells the
//! engine who won.
//!
//! It gets what happened and the time, and says what to do. No network here.

mod commands;
mod course;
mod engine;
mod zone;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Value, json};

use crate::fight::{Fight, Step};
use crate::settings::{Settings, Win};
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
    /// A request for Match Engine Server. The `id` is in it.
    Ask(Value),
}

/// What a request was about, for its answer.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    Hello,
    Quiet,
    Join {
        name: String,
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
}

impl Player {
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
}

impl Match {
    fn seat_of(&self, name: &str) -> Option<(usize, usize)> {
        self.players.iter().enumerate().find_map(|(side, players)| {
            let seat = players.iter().position(|p| same(&p.name, name))?;
            Some((side, seat))
        })
    }

    fn all(&self) -> impl Iterator<Item = &Player> {
        self.players.iter().flatten()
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
        let score: Vec<String> = self.fight.score.iter().map(u32::to_string).collect();
        score.join("-")
    }
}

/// Somebody whose match ended while the bot was out of the zone.
struct Stray {
    name: String,
    home: (u8, u16),
    is_benched: bool,
}

pub struct Referee {
    settings: Settings,
    matches: BTreeMap<String, Match>,
    strays: Vec<Stray>,
    /// Who queued through us, and for what. These are the names of the engine.
    queued: BTreeMap<String, usize>,
    /// What they queued for last, for the engine may put them back.
    last_mode: BTreeMap<String, usize>,
    asked: BTreeMap<u64, Asked>,
    next_ask: u64,
    /// The run of the engine, while it is connected.
    run: Option<String>,
    is_engine_ready: bool,
    is_open: bool,
    last_ping_ms: u64,
    /// When pilots gave their last commands, so nobody can make the bot shout.
    recent: BTreeMap<String, VecDeque<u64>>,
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
