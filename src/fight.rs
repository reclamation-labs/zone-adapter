// SPDX-License-Identifier: MIT

//! The course of one match: rounds, lives, goals and who won. It knows sides
//! and seats, and nothing of zones, chat or ratings.

use crate::settings::Win;

/// After the shot that ends a round, how long another one still counts. Two
/// ships that hit each other both die, but the zone tells one after the other.
pub const TRADE_MS: u64 = 1_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seat {
    pub lives: u32,
    pub kills: u32,
    pub deaths: u32,
    /// Not there at the moment, so out of the round.
    pub is_missing: bool,
    /// Left for good.
    pub is_gone: bool,
    flown_ms: u64,
}

impl Seat {
    pub fn is_flying(&self) -> bool {
        self.lives > 0 && !self.is_missing && !self.is_gone
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// This pilot is out until the next round.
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
    win: Win,
    round_ms: Option<u64>,
    match_ms: Option<u64>,
    pub sides: Vec<Vec<Seat>>,
    pub score: Vec<u32>,
    /// While a round is on, since when.
    since_ms: Option<u64>,
    last_ms: u64,
    ends_ms: Option<u64>,
    decided_ms: Option<u64>,
    played_ms: u64,
    is_over: bool,
}

impl Fight {
    pub fn new(win: Win, sizes: &[usize], round_ms: Option<u64>, match_ms: Option<u64>) -> Self {
        Self {
            win,
            round_ms,
            match_ms,
            sides: sizes.iter().map(|&n| vec![Seat::default(); n]).collect(),
            score: vec![0; sizes.len()],
            since_ms: None,
            last_ms: 0,
            ends_ms: None,
            decided_ms: None,
            played_ms: 0,
            is_over: false,
        }
    }

    pub fn is_on(&self) -> bool {
        self.since_ms.is_some()
    }

    /// Whether two sides are there to fight.
    pub fn can_begin(&self) -> bool {
        let is_there = |s: &Seat| !s.is_missing && !s.is_gone;
        let sides = self.sides.iter();
        sides.filter(|side| side.iter().any(is_there)).count() >= 2
    }

    /// Begin a round, or the match if it goes by goals.
    pub fn begin(&mut self, now_ms: u64) {
        let lives = match self.win {
            Win::Rounds { lives, .. } => lives,
            Win::Goals { .. } => 1,
        };
        for seat in self.sides.iter_mut().flatten() {
            seat.lives = lives;
        }
        self.since_ms = Some(now_ms);
        self.last_ms = now_ms;
        self.decided_ms = None;
        if self.ends_ms.is_none() {
            self.ends_ms = self.match_ms.map(|ms| now_ms + ms);
        }
    }

    /// Somebody was shot. Ships of the same side can shoot each other in some
    /// zones; that costs a life and is no kill.
    pub fn died(
        &mut self,
        killed: (usize, usize),
        killer: Option<(usize, usize)>,
        now_ms: u64,
    ) -> Vec<Step> {
        if !self.is_on() || !self.sides[killed.0][killed.1].is_flying() {
            return Vec::new();
        }
        self.count_time(now_ms);
        let (side, seat) = killed;
        self.sides[side][seat].deaths += 1;
        if let Some((by, with)) = killer
            && by != side
        {
            self.sides[by][with].kills += 1;
        }
        if matches!(self.win, Win::Goals { .. }) {
            return Vec::new();
        }
        let dead = &mut self.sides[side][seat];
        dead.lives -= 1;
        if dead.lives > 0 {
            return vec![Step::Again { side, seat }];
        }
        self.look(now_ms);
        vec![Step::Out { side, seat }]
    }

    pub fn missing(&mut self, (side, seat): (usize, usize), is_missing: bool, now_ms: u64) {
        self.count_time(now_ms);
        self.sides[side][seat].is_missing = is_missing;
        self.look(now_ms);
    }

    /// Left for good. The others play on, unless nobody of a side is left.
    pub fn gone(&mut self, (side, seat): (usize, usize), now_ms: u64) -> Vec<Step> {
        self.count_time(now_ms);
        self.sides[side][seat].is_gone = true;
        if self.sides_left().len() < 2 {
            return self.finish();
        }
        self.look(now_ms);
        Vec::new()
    }

    fn sides_left(&self) -> Vec<usize> {
        let has = |side: &usize| self.sides[*side].iter().any(|s| !s.is_gone);
        (0..self.sides.len()).filter(has).collect()
    }

    fn flying(&self) -> Vec<usize> {
        let has = |side: &usize| self.sides[*side].iter().any(Seat::is_flying);
        (0..self.sides.len()).filter(has).collect()
    }

    /// Whether the round is decided. It ends a moment later.
    fn look(&mut self, now_ms: u64) {
        if self.is_on() && matches!(self.win, Win::Rounds { .. }) {
            if self.flying().len() < 2 {
                self.decided_ms.get_or_insert(now_ms + TRADE_MS);
            } else {
                self.decided_ms = None;
            }
        }
    }

    pub fn goal(&mut self, side: usize) -> Vec<Step> {
        let Win::Goals { to, ahead } = self.win else {
            return Vec::new();
        };
        if !self.is_on() || side >= self.score.len() {
            return Vec::new();
        }
        self.score[side] += 1;
        let own = self.score[side];
        let others = self.score.iter().enumerate().filter(|(at, _)| *at != side);
        let best = others.map(|(_, s)| *s).max().unwrap_or(0);
        let mut steps = vec![Step::Goal { side }];
        if own >= to && own >= best + ahead {
            steps.extend(self.finish());
        }
        steps
    }

    pub fn tick(&mut self, now_ms: u64) -> Vec<Step> {
        let Some(since) = self.since_ms else {
            return Vec::new();
        };
        if self.decided_ms.is_some_and(|at| at <= now_ms) {
            let flying = self.flying();
            return self.round(
                if let [one] = flying[..] {
                    Some(one)
                } else {
                    None
                },
                now_ms,
            );
        }
        let is_match_late = self.ends_ms.is_some_and(|at| at <= now_ms);
        let is_round_late = self.round_ms.is_some_and(|ms| since + ms <= now_ms);
        match self.win {
            Win::Goals { .. } if is_match_late => {
                self.count_time(now_ms);
                self.finish()
            }
            Win::Rounds { .. } if is_match_late || is_round_late => {
                // Whoever has more lives left takes it.
                let lives = |side: &Vec<Seat>| -> u32 {
                    side.iter().filter(|s| s.is_flying()).map(|s| s.lives).sum()
                };
                let left: Vec<u32> = self.sides.iter().map(lives).collect();
                let most = left.iter().copied().max().unwrap_or(0);
                let leaders: Vec<usize> = (0..left.len()).filter(|&s| left[s] == most).collect();
                self.round(
                    if let [one] = leaders[..] {
                        Some(one)
                    } else {
                        None
                    },
                    now_ms,
                )
            }
            _ => Vec::new(),
        }
    }

    fn round(&mut self, winner: Option<usize>, now_ms: u64) -> Vec<Step> {
        self.count_time(now_ms);
        self.since_ms = None;
        self.decided_ms = None;
        if let Some(side) = winner {
            self.score[side] += 1;
        }
        let mut steps = vec![Step::Round { winner }];
        let is_won = matches!(self.win, Win::Rounds { to, .. }
            if winner.is_some_and(|side| self.score[side] >= to));
        if is_won || self.ends_ms.is_some_and(|at| at <= now_ms) {
            steps.extend(self.finish());
        }
        steps
    }

    fn finish(&mut self) -> Vec<Step> {
        if self.is_over {
            return Vec::new();
        }
        self.is_over = true;
        self.since_ms = None;
        self.decided_ms = None;
        vec![Step::Over]
    }

    fn count_time(&mut self, now_ms: u64) {
        if !self.is_on() {
            return;
        }
        let passed = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        self.played_ms += passed;
        for seat in self.sides.iter_mut().flatten().filter(|s| s.is_flying()) {
            seat.flown_ms += passed;
        }
    }

    pub fn outcome(&self) -> Outcome {
        let left = self.sides_left();
        // A side that left comes last, whatever the score was.
        let value = |side: usize| (left.contains(&side), self.score[side]);
        let rank = |side: usize| {
            let better = (0..self.score.len()).filter(|&other| value(other) > value(side));
            better.count() as u32 + 1
        };
        let ranks: Vec<u32> = (0..self.score.len()).map(rank).collect();
        let is_forfeit = left.len() < 2;
        let margin = match self.score[..] {
            [a, b] if !is_forfeit => match self.win {
                // One long round has no score, but it has deaths.
                Win::Rounds { to: 1, .. } => {
                    let deaths = |s: usize| self.sides[s].iter().map(|x| x.deaths).sum();
                    clearness(deaths(0), deaths(1))
                }
                _ => clearness(a, b),
            },
            _ => 0.0,
        };
        Outcome { ranks, margin }
    }

    /// What a pilot did: opponents shot, and a little for the time in flight.
    pub fn performance(&self, side: usize, seat: usize) -> f64 {
        let seat = &self.sides[side][seat];
        let part = seat.flown_ms as f64 / self.played_ms.max(1) as f64;
        let rounds = f64::from(self.score.iter().sum::<u32>().max(1));
        let value = f64::from(seat.kills) + 0.5 * rounds * part;
        (value * 100.0).round() / 100.0
    }
}

fn clearness(a: u32, b: u32) -> f64 {
    let (high, low) = (a.max(b), a.min(b));
    if high == 0 {
        0.0
    } else {
        let value = f64::from(high - low) / f64::from(high);
        (value * 1000.0).round() / 1000.0
    }
}
