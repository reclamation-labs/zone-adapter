// SPDX-License-Identifier: MIT

//! Rounds: each goes to the last side with somebody flying. Base duels are
//! rounds with more of these settings.

use super::{Event, Needs, Seat, Step, TRADE_MS, Table, Way, clearness, lead};
use crate::settings::{Fields, Problem};

#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    /// First to so many, and ahead by so many.
    pub to: u32,
    pub ahead: u32,
    /// Of everybody in a round.
    pub lives: u32,
    /// From the moment in which one side is out to the end of the round.
    pub decide_ms: u64,
    pub swap_sides: bool,
    /// Who is in a safe zone is as good as shot while they are in there.
    pub safe_is_out: bool,
    /// Who gets so near to the start of the other side wins the round.
    pub reach_tiles: Option<u16>,
    /// Who is out waits for a teammate to come back on, and does not watch.
    pub waits: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            to: 1,
            ahead: 1,
            lives: 1,
            decide_ms: TRADE_MS,
            swap_sides: false,
            safe_is_out: false,
            reach_tiles: None,
            waits: false,
        }
    }
}

pub(super) fn read(win: &mut Fields) -> Result<Box<dyn Way>, Problem> {
    let waits = match win.text_or("dead", "watch")?.as_str() {
        "watch" => false,
        "wait" => true,
        _ => {
            let text = "must be \"watch\" or \"wait\"";
            return Err(Problem::new(win.path("dead"), text));
        }
    };
    Ok(Box::new(Rounds::new(Rules {
        to: win.number("rounds", 1, 99)? as u32,
        ahead: win.number_or("ahead", 1, 1, 99)? as u32,
        lives: win.number_or("lives", 1, 1, 99)? as u32,
        decide_ms: win.number_or("decide_ms", TRADE_MS, 0, 10_000)?,
        swap_sides: win.flag_or("swap_sides", false)?,
        safe_is_out: win.flag_or("safe_is_out", false)?,
        reach_tiles: win
            .has("reach_tiles")
            .then(|| win.number("reach_tiles", 1, 100))
            .transpose()?
            .map(|tiles| tiles as u16),
        waits,
    })))
}

#[derive(Debug, Clone)]
pub struct Rounds {
    rules: Rules,
    decided_ms: Option<u64>,
}

impl Rounds {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            decided_ms: None,
        }
    }

    /// Whether the round is decided. It ends a moment later.
    fn look(&mut self, table: &Table, now_ms: u64) {
        if fighting(table).len() < 2 {
            self.decided_ms.get_or_insert(now_ms + self.rules.decide_ms);
        } else {
            self.decided_ms = None;
        }
    }

    fn end(&self, winner: Option<usize>, table: &mut Table) -> Vec<Step> {
        let mut steps = vec![Step::Round { winner }];
        if let Some(side) = winner {
            table.score[side] += 1;
            if table.score[side] >= self.rules.to && table.is_ahead(side, self.rules.ahead) {
                steps.push(Step::Over);
            }
        }
        steps
    }
}

fn is_fighting(seat: &Seat) -> bool {
    seat.is_flying() && !seat.is_safe
}

fn fighting(table: &Table) -> Vec<usize> {
    table.sides_with(is_fighting)
}

fn only(sides: &[usize]) -> Option<usize> {
    match sides {
        [one] => Some(*one),
        _ => None,
    }
}

impl Way for Rounds {
    fn fresh(&self) -> Box<dyn Way> {
        Box::new(Self::new(self.rules.clone()))
    }

    fn needs(&self) -> Needs {
        Needs {
            returns: false,
            swaps: self.rules.swap_sides,
            waits: self.rules.waits,
            safe: self.rules.safe_is_out,
            reach: self.rules.reach_tiles,
            ..Needs::default()
        }
    }

    fn rules(&self) -> String {
        let mut text = match self.rules.to {
            1 => "One round.".to_string(),
            to => format!("First to {to} rounds{}.", lead(self.rules.ahead)),
        };
        if self.rules.lives > 1 {
            text.push_str(&format!(" Everybody has {} lives.", self.rules.lives));
        }
        let mut add = |is_on: bool, more: &str| {
            if is_on {
                text.push_str(more);
            }
        };
        add(true, " The last side flying takes the round.");
        add(
            self.rules.reach_tiles.is_some(),
            " Reaching the start of the others takes it as well.",
        );
        add(self.rules.safe_is_out, " In a safe zone you count as out.");
        add(
            self.rules.waits,
            " Who is out comes back on the ship of a teammate.",
        );
        add(self.rules.swap_sides, " Sides change ends.");
        text
    }

    fn lives(&self) -> u32 {
        self.rules.lives
    }

    fn happened(&mut self, event: Event, table: &mut Table, now_ms: u64) -> Vec<Step> {
        match event {
            Event::Began => self.decided_ms = None,
            Event::Died { killed, .. } => {
                let (side, seat) = killed;
                let dead = table.seat(killed);
                dead.lives -= 1;
                if dead.lives > 0 {
                    return vec![Step::Again { side, seat }];
                }
                self.look(table, now_ms);
                return vec![Step::Out { side, seat }];
            }
            Event::Changed => self.look(table, now_ms),
            Event::Attached { who, to } if self.rules.waits => {
                let friend = table.seat(to).clone();
                let seat = table.seat(who);
                let can = seat.lives == 0 && !seat.is_missing && !seat.is_gone;
                if can && friend.is_flying() {
                    (seat.lives, seat.is_safe) = (1, friend.is_safe);
                    self.look(table, now_ms);
                }
            }
            Event::Reached(side) if self.rules.reach_tiles.is_some() => {
                return self.end(Some(side), table);
            }
            Event::Tick if self.decided_ms.is_some_and(|at| at <= now_ms) => {
                return self.end(only(&fighting(table)), table);
            }
            _ => {}
        }
        Vec::new()
    }

    /// Whoever has more lives left takes it.
    fn late(&mut self, table: &mut Table) -> Vec<Step> {
        let lives = |side: &Vec<Seat>| -> u32 {
            let fighting = side.iter().filter(|s| is_fighting(s));
            fighting.map(|s| s.lives).sum()
        };
        let left: Vec<u32> = table.sides.iter().map(lives).collect();
        let most = left.iter().copied().max().unwrap_or(0);
        let leaders: Vec<usize> = (0..left.len()).filter(|&s| left[s] == most).collect();
        self.end(only(&leaders), table)
    }

    fn margin(&self, table: &Table) -> f64 {
        let deaths = |side: &Vec<Seat>| side.iter().map(|seat| seat.deaths).sum();
        match (&table.score[..], &table.sides[..]) {
            // One long round has no score, but it has deaths.
            (_, [a, b]) if self.rules.to == 1 => clearness(deaths(a), deaths(b)),
            ([a, b], _) => clearness(*a, *b),
            _ => 0.0,
        }
    }
}
