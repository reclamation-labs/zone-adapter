// SPDX-License-Identifier: MIT

//! Everybody is out after so many deaths, and the last side with somebody left
//! wins. With two sides the score is the deaths of the other one, and with
//! more it is the kills.

use super::{Event, Needs, Seat, Step, TRADE_MS, Table, Way};
use crate::settings::{Fields, Problem};

#[derive(Debug, Clone, PartialEq)]
pub struct Elimination {
    pub deaths: u32,
    /// When each side was out. It may be earlier than it was by a moment: who
    /// shoot each other are out together.
    out_ms: Vec<Option<u64>>,
    decided_ms: Option<u64>,
}

impl Elimination {
    pub fn new(deaths: u32) -> Self {
        Self {
            deaths,
            out_ms: Vec::new(),
            decided_ms: None,
        }
    }

    /// Who is missing may come back, so their side is not out yet. Who goes
    /// when it is decided changes nothing.
    fn look(&mut self, table: &Table, now_ms: u64) {
        let is_decided = self.is_decided();
        let left = table.sides_with(|seat| seat.lives > 0 && (is_decided || !seat.is_gone));
        let last = self.out_ms.iter().flatten().max().copied();
        let together = last.filter(|at| at + TRADE_MS > now_ms);
        for (side, out) in self.out_ms.iter_mut().enumerate() {
            if !left.contains(&side) {
                out.get_or_insert(together.unwrap_or(now_ms));
            }
        }
    }

    /// The last death decides it, if somebody is there who lives.
    fn decide(&mut self, table: &Table, now_ms: u64) {
        let lives = |seat: &Seat| self.is_in(seat);
        let is_last = table.sides_with(lives).len() == 1;
        if is_last && !table.sides_with(|s| lives(s) && !s.is_missing).is_empty() {
            self.decided_ms.get_or_insert(now_ms + TRADE_MS);
        }
    }
}

pub(super) fn read(win: &mut Fields) -> Result<Box<dyn Way>, Problem> {
    let deaths = win.number("elimination", 1, 99)? as u32;
    Ok(Box::new(Elimination::new(deaths)))
}

impl Way for Elimination {
    fn fresh(&self) -> Box<dyn Way> {
        Box::new(Self::new(self.deaths))
    }

    fn needs(&self) -> Needs {
        Needs {
            stays: true,
            ..Needs::default()
        }
    }

    fn rules(&self) -> String {
        let deaths = self.deaths;
        format!("Everybody is out at {deaths} deaths. The last side with somebody left wins.")
    }

    fn lives(&self) -> u32 {
        self.deaths
    }

    fn happened(&mut self, event: Event, table: &mut Table, now_ms: u64) -> Vec<Step> {
        match event {
            Event::Began => self.out_ms = vec![None; table.sides.len()],
            Event::Fled(killed) => {
                let killer = None;
                return self.happened(Event::Died { killed, killer }, table, now_ms);
            }
            Event::Died { killed, killer } => {
                let (side, seat) = killed;
                if let [a, b] = &mut table.score[..] {
                    *(if side == 0 { b } else { a }) += 1;
                } else if let Some((by, _)) = killer {
                    table.score[by] += 1;
                }
                let dead = table.seat(killed);
                dead.lives -= 1;
                if dead.lives > 0 {
                    return vec![Step::Again { side, seat }];
                }
                self.look(table, now_ms);
                self.decide(table, now_ms);
                return vec![Step::Out { side, seat }];
            }
            Event::Changed => self.look(table, now_ms),
            Event::Tick if self.decided_ms.is_some_and(|at| at <= now_ms) => {
                return vec![Step::Over];
            }
            _ => {}
        }
        Vec::new()
    }

    fn is_decided(&self) -> bool {
        self.decided_ms.is_some()
    }

    /// Nobody has lives before the match begins.
    fn is_in(&self, seat: &Seat) -> bool {
        !seat.is_gone && (seat.lives > 0 || self.out_ms.is_empty())
    }

    /// Whoever is left, by the score. Then the others, the last one out first.
    fn standing(&self, table: &Table) -> Vec<(u64, u32)> {
        let value = |(side, score): (usize, &u32)| match self.out_ms.get(side) {
            Some(Some(out)) => (*out, 0),
            _ => (u64::MAX, *score),
        };
        table.score.iter().enumerate().map(value).collect()
    }
}
