// SPDX-License-Identifier: MIT

//! The course of one match: who flies, the score, the time and who won. It
//! knows sides and seats, and nothing of zones, chat or ratings.
//!
//! What decides a match is a [`Way`], each in a file of its own. A new one is
//! a new file here and a line in `WAYS`.

pub mod elimination;
pub mod goals;
pub mod kills;
pub mod rounds;
pub mod staff;

use serde_json::{Map, Value};

use crate::settings::{Fields, Problem};

/// After the shot that decides something, how long another one still counts.
/// Two ships that hit each other both die, but the zone tells one after the
/// other.
pub const TRADE_MS: u64 = 1_000;

/// A side, and a seat in it.
pub type At = (usize, usize);

/// What can happen in a match. The [`Table`] is up to date when it is told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A round begins, or the match if it has none.
    Began,
    Died {
        killed: At,
        killer: Option<At>,
    },
    Goal(usize),
    /// Somebody left alive, in a way to win where that is a death.
    Fled(At),
    /// Somebody is missing, back, gone for good, or went in or out of a safe
    /// zone.
    Changed,
    /// This side is at the start of another one.
    Reached(usize),
    /// Somebody went on the ship of a teammate.
    Attached {
        who: At,
        to: At,
    },
    /// Staff said who won, or that nobody did.
    Named(Option<usize>),
    Tick,
}

/// What follows from it.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// This pilot is out until the next round, or for good if there is none.
    Out {
        side: usize,
        seat: usize,
    },
    /// This pilot lost a life and comes back.
    Again {
        side: usize,
        seat: usize,
    },
    /// A round is over. `None`: nobody won it.
    Round {
        winner: Option<usize>,
    },
    /// Another goal.
    Goal {
        side: usize,
    },
    Over,
    /// Nobody is there any more, and nobody won.
    Void,
}

/// What a way to win needs to know, and how pilots are treated in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
    /// The zone does not say on which field it was.
    pub one_field: bool,
    /// Who watches is missing.
    pub ships: bool,
    /// Who was missing plays on at once, not from the next round.
    pub returns: bool,
    /// Kills and deaths say something about a pilot.
    pub kills: bool,
    /// Who leaves alive dies by it, or leaving would save them.
    pub stays: bool,
    /// Sides change ends after each round.
    pub swaps: bool,
    /// Who is out waits in a ship, and not as a spectator.
    pub waits: bool,
    /// Who is in a safe zone.
    pub safe: bool,
    /// Who is so near to the start of another side, in tiles.
    pub reach: Option<u16>,
    /// Staff names the winner.
    pub staff: bool,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            one_field: false,
            ships: true,
            returns: true,
            kills: true,
            stays: false,
            swaps: false,
            waits: false,
            safe: false,
            reach: None,
            staff: false,
        }
    }
}

/// A way to win: events and the time go in, and steps come out.
pub trait Way: std::fmt::Debug + Send {
    /// A fresh one with the same settings, for another match.
    fn fresh(&self) -> Box<dyn Way>;

    fn needs(&self) -> Needs {
        Needs::default()
    }

    /// For pilots who ask how to win.
    fn rules(&self) -> String;

    /// Of each pilot, in a round or in the match.
    fn lives(&self) -> u32 {
        1
    }

    fn happened(&mut self, event: Event, table: &mut Table, now_ms: u64) -> Vec<Step>;

    /// The time of the round or of the match is over.
    fn late(&mut self, _table: &mut Table) -> Vec<Step> {
        vec![Step::Over]
    }

    /// Whether it is clear who wins, whoever leaves now.
    fn is_decided(&self) -> bool {
        false
    }

    /// Whether this pilot can still win something for their side.
    fn is_in(&self, seat: &Seat) -> bool {
        !seat.is_gone
    }

    /// How good each side is. The highest is first, and the same is a tie.
    fn standing(&self, table: &Table) -> Vec<(u64, u32)> {
        table.score.iter().map(|score| (0, *score)).collect()
    }

    /// How clearly it was won, for two sides: from 0 for close to 1 for a rout.
    fn margin(&self, table: &Table) -> f64 {
        match table.score[..] {
            [a, b] => clearness(a, b),
            _ => 0.0,
        }
    }
}

impl Clone for Box<dyn Way> {
    fn clone(&self) -> Self {
        self.fresh()
    }
}

type Read = fn(&mut Fields) -> Result<Box<dyn Way>, Problem>;

/// By the field of `win` that chooses them.
const WAYS: [(&str, Read); 5] = [
    ("rounds", rounds::read),
    ("goals", goals::read),
    ("kills", kills::read),
    ("elimination", elimination::read),
    ("staff", staff::read),
];

/// Read `win` of a mode. A name alone is a way without settings.
pub(crate) fn read(value: Value, path: &str) -> Result<Box<dyn Way>, Problem> {
    let value = match value {
        Value::String(name) => Value::Object(Map::from_iter([(name, Value::Bool(true))])),
        other => other,
    };
    let mut fields = Fields::new(value, path)?;
    let mut found = WAYS.iter().filter(|(name, _)| fields.has(name));
    let (Some((_, read)), None) = (found.next(), found.next()) else {
        let names: Vec<String> = WAYS.iter().map(|(name, _)| format!("{name:?}")).collect();
        let text = format!("must have one of {}", names.join(", "));
        return Err(Problem::new(path, text));
    };
    let way = read(&mut fields)?;
    fields.end()?;
    Ok(way)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seat {
    pub lives: u32,
    pub kills: u32,
    pub deaths: u32,
    /// Not there at the moment, so out of the round.
    pub is_missing: bool,
    /// Left for good.
    pub is_gone: bool,
    /// In a safe zone, where that counts.
    pub is_safe: bool,
    flown_ms: u64,
}

impl Seat {
    pub fn is_flying(&self) -> bool {
        self.lives > 0 && !self.is_missing && !self.is_gone
    }
}

/// Who plays, and how it stands.
#[derive(Debug, Clone)]
pub struct Table {
    pub sides: Vec<Vec<Seat>>,
    pub score: Vec<u32>,
    /// Rounds that somebody won.
    pub rounds: u32,
}

impl Table {
    pub fn seat(&mut self, (side, seat): At) -> &mut Seat {
        &mut self.sides[side][seat]
    }

    /// The sides with somebody of whom this is true.
    pub fn sides_with(&self, is_so: impl Fn(&Seat) -> bool) -> Vec<usize> {
        let has = |side: &usize| self.sides[*side].iter().any(&is_so);
        (0..self.sides.len()).filter(has).collect()
    }

    /// How far ahead of the best of the others.
    fn is_ahead(&self, side: usize, by: u32) -> bool {
        let others = self.score.iter().enumerate().filter(|(at, _)| *at != side);
        let best = others.map(|(_, score)| *score).max().unwrap_or(0);
        self.score[side] >= best + by
    }
}

/// How a match ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// A place for each side, from 1. The same place is a tie.
    pub ranks: Vec<u32>,
    /// From 0 for close to 1 for a rout.
    pub margin: f64,
}

#[derive(Debug, Clone)]
pub struct Fight {
    way: Box<dyn Way>,
    pub table: Table,
    round_ms: Option<u64>,
    match_ms: Option<u64>,
    /// While a round is on, since when.
    since_ms: Option<u64>,
    last_ms: u64,
    ends_ms: Option<u64>,
    played_ms: u64,
    is_over: bool,
}

impl Fight {
    pub fn new(
        way: Box<dyn Way>,
        sizes: &[usize],
        round_ms: Option<u64>,
        match_ms: Option<u64>,
    ) -> Self {
        Self {
            way,
            table: Table {
                sides: sizes.iter().map(|&n| vec![Seat::default(); n]).collect(),
                score: vec![0; sizes.len()],
                rounds: 0,
            },
            round_ms,
            match_ms,
            since_ms: None,
            last_ms: 0,
            ends_ms: None,
            played_ms: 0,
            is_over: false,
        }
    }

    pub fn needs(&self) -> Needs {
        self.way.needs()
    }

    pub fn score(&self) -> &[u32] {
        &self.table.score
    }

    pub fn seat(&self, (side, seat): At) -> &Seat {
        &self.table.sides[side][seat]
    }

    pub fn is_on(&self) -> bool {
        self.since_ms.is_some()
    }

    /// Whether two sides are there to fight.
    pub fn can_begin(&self) -> bool {
        let there = self.table.sides_with(|s| !s.is_missing && !s.is_gone);
        there.len() >= 2
    }

    /// Begin a round, or the match if it has none.
    pub fn begin(&mut self, now_ms: u64) {
        let lives = self.way.lives();
        for seat in self.table.sides.iter_mut().flatten() {
            seat.lives = lives;
            seat.is_safe = false;
        }
        self.since_ms = Some(now_ms);
        self.last_ms = now_ms;
        if self.ends_ms.is_none() {
            self.ends_ms = self.match_ms.map(|ms| now_ms + ms);
        }
        self.tell(Event::Began, now_ms);
    }

    /// Somebody was shot. Ships of the same side can shoot each other in some
    /// zones; that costs a life and is no kill.
    pub fn died(&mut self, killed: At, killer: Option<At>, now_ms: u64) -> Vec<Step> {
        if !self.is_on() || !self.seat(killed).is_flying() {
            return Vec::new();
        }
        self.count_time(now_ms);
        let seat = self.table.seat(killed);
        seat.deaths += 1;
        seat.is_safe = false;
        let killer = killer.filter(|by| by.0 != killed.0);
        if let Some(by) = killer {
            self.table.seat(by).kills += 1;
        }
        self.tell(Event::Died { killed, killer }, now_ms)
    }

    /// Somebody left alive. Empty if that costs nothing here.
    pub fn fled(&mut self, who: At, now_ms: u64) -> Vec<Step> {
        if !self.needs().stays || !self.is_on() || !self.seat(who).is_flying() {
            return Vec::new();
        }
        self.count_time(now_ms);
        let seat = self.table.seat(who);
        seat.deaths += 1;
        seat.is_safe = false;
        self.tell(Event::Fled(who), now_ms)
    }

    pub fn missing(&mut self, who: At, is_missing: bool, now_ms: u64) {
        self.count_time(now_ms);
        self.table.seat(who).is_missing = is_missing;
        self.tell(Event::Changed, now_ms);
    }

    /// Back after they were missing, and out of the round that is on.
    pub fn sit_out(&mut self, who: At) {
        self.table.seat(who).lives = 0;
    }

    /// These left for good, all in one moment. The others play on, unless
    /// nobody of a side is left.
    pub fn gone(&mut self, all: &[At], now_ms: u64) {
        self.count_time(now_ms);
        for who in all {
            self.table.seat(*who).is_gone = true;
        }
        self.tell(Event::Changed, now_ms);
    }

    /// The sides that can still win.
    fn running(&self) -> Vec<usize> {
        self.table.sides_with(|s| self.way.is_in(s))
    }

    /// Whether all of the others left, so that there is nothing to play for.
    fn is_deserted(&self) -> bool {
        self.running().len() < 2 && !self.way.is_decided()
    }

    /// The side that is left wins, if somebody of it is there. Who is missing
    /// has to come back for that, or is gone as well soon.
    pub fn judge(&mut self, now_ms: u64) -> Vec<Step> {
        if self.is_over || !self.is_deserted() {
            return Vec::new();
        }
        let there = self
            .table
            .sides_with(|s| self.way.is_in(s) && !s.is_missing);
        if !there.is_empty() {
            return self.close(vec![Step::Over], now_ms);
        }
        if self.running().is_empty() {
            return vec![Step::Void];
        }
        Vec::new()
    }

    pub fn safe(&mut self, who: At, is_safe: bool, now_ms: u64) {
        if self.seat(who).is_safe != is_safe {
            self.table.seat(who).is_safe = is_safe;
            self.tell(Event::Changed, now_ms);
        }
    }

    /// Whether they are back in the round by it.
    pub fn attached(&mut self, who: At, to: At, now_ms: u64) -> bool {
        let was_flying = self.seat(who).is_flying();
        self.count_time(now_ms);
        self.tell(Event::Attached { who, to }, now_ms);
        !was_flying && self.seat(who).is_flying()
    }

    pub fn goal(&mut self, side: usize, now_ms: u64) -> Vec<Step> {
        self.tell(Event::Goal(side), now_ms)
    }

    pub fn reached(&mut self, side: usize, now_ms: u64) -> Vec<Step> {
        self.tell(Event::Reached(side), now_ms)
    }

    pub fn named(&mut self, winner: Option<usize>, now_ms: u64) -> Vec<Step> {
        self.tell(Event::Named(winner), now_ms)
    }

    pub fn tick(&mut self, now_ms: u64) -> Vec<Step> {
        let Some(since) = self.since_ms else {
            return Vec::new();
        };
        if self.is_deserted() {
            return Vec::new();
        }
        let steps = self.tell(Event::Tick, now_ms);
        // A way with lives for the whole match has no rounds.
        let is_round_late =
            !self.needs().returns && self.round_ms.is_some_and(|ms| since + ms <= now_ms);
        if steps.is_empty() && (is_round_late || self.is_late(now_ms)) {
            let steps = self.way.late(&mut self.table);
            return self.close(steps, now_ms);
        }
        steps
    }

    fn is_late(&self, now_ms: u64) -> bool {
        self.ends_ms.is_some_and(|at| at <= now_ms)
    }

    fn tell(&mut self, event: Event, now_ms: u64) -> Vec<Step> {
        if !self.is_on() || self.is_deserted() {
            return Vec::new();
        }
        let steps = self.way.happened(event, &mut self.table, now_ms);
        self.close(steps, now_ms)
    }

    /// Ends what the steps end.
    fn close(&mut self, mut steps: Vec<Step>, now_ms: u64) -> Vec<Step> {
        let winner = steps.iter().find_map(|step| match step {
            Step::Round { winner } => Some(*winner),
            _ => None,
        });
        if let Some(winner) = winner {
            self.table.rounds += u32::from(winner.is_some());
            if self.is_late(now_ms) && !steps.contains(&Step::Over) {
                steps.push(Step::Over);
            }
        }
        let is_end = steps.contains(&Step::Over);
        if winner.is_some() || is_end {
            self.count_time(now_ms);
            self.since_ms = None;
        }
        if is_end && std::mem::replace(&mut self.is_over, true) {
            steps.retain(|step| *step != Step::Over);
        }
        steps
    }

    fn count_time(&mut self, now_ms: u64) {
        if !self.is_on() {
            return;
        }
        let passed = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        self.played_ms += passed;
        let seats = self.table.sides.iter_mut().flatten();
        for seat in seats.filter(|s| s.is_flying()) {
            seat.flown_ms += passed;
        }
    }

    pub fn outcome(&self) -> Outcome {
        let left = self.table.sides_with(|s| !s.is_gone);
        let standing = self.way.standing(&self.table);
        // A side that left comes last, unless the match was decided before.
        let is_decided = self.way.is_decided();
        let value = |side: usize| (is_decided || left.contains(&side), standing[side]);
        let rank = |side: usize| {
            let better = (0..standing.len()).filter(|&other| value(other) > value(side));
            better.count() as u32 + 1
        };
        // Nobody won clearly by the other walking out.
        let is_forfeit = left.len() < 2 && !is_decided;
        Outcome {
            ranks: (0..standing.len()).map(rank).collect(),
            margin: if is_forfeit {
                0.0
            } else {
                self.way.margin(&self.table)
            },
        }
    }

    /// What a pilot did: opponents shot, and a little for the time in flight.
    pub fn performance(&self, who: At) -> f64 {
        let seat = self.seat(who);
        let part = seat.flown_ms as f64 / self.played_ms.max(1) as f64;
        let rounds = f64::from(self.table.rounds.max(1));
        let value = f64::from(seat.kills) + 0.5 * rounds * part;
        (value * 100.0).round() / 100.0
    }
}

/// How far ahead, for people.
fn lead(ahead: u32) -> String {
    if ahead > 1 {
        format!(" and {ahead} ahead")
    } else {
        String::new()
    }
}

/// The difference, as a part of the higher number.
pub(crate) fn clearness(a: u32, b: u32) -> f64 {
    let (high, low) = (a.max(b), a.min(b));
    if high == 0 {
        0.0
    } else {
        let value = f64::from(high - low) / f64::from(high);
        (value * 1000.0).round() / 1000.0
    }
}
