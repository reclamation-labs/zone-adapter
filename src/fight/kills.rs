// SPDX-License-Identifier: MIT

//! First side to so many kills, and ahead by so many. Everybody always comes
//! back.

use super::{Event, Needs, Step, Table, Way, lead};
use crate::settings::{Fields, Problem};

#[derive(Debug, Clone, PartialEq)]
pub struct Kills {
    pub to: u32,
    pub ahead: u32,
}

pub(super) fn read(win: &mut Fields) -> Result<Box<dyn Way>, Problem> {
    Ok(Box::new(Kills {
        to: win.number("kills", 1, 999)? as u32,
        ahead: win.number_or("ahead", 1, 1, 99)? as u32,
    }))
}

impl Way for Kills {
    fn fresh(&self) -> Box<dyn Way> {
        Box::new(self.clone())
    }

    fn rules(&self) -> String {
        format!("First side to {} kills{}.", self.to, lead(self.ahead))
    }

    fn needs(&self) -> Needs {
        Needs {
            stays: true,
            ..Needs::default()
        }
    }

    fn happened(&mut self, event: Event, table: &mut Table, _now_ms: u64) -> Vec<Step> {
        // Who left gives the kill to all of the others.
        let (killed, by) = match event {
            Event::Died { killed, killer } => (killed, killer.into_iter().map(|k| k.0).collect()),
            Event::Fled(who) => (
                who,
                (0..table.score.len()).filter(|s| *s != who.0).collect(),
            ),
            _ => return Vec::new(),
        };
        let by: Vec<usize> = by;
        let (side, seat) = killed;
        let mut steps = vec![Step::Again { side, seat }];
        for side in &by {
            table.score[*side] += 1;
        }
        let has_won =
            |side: &usize| table.score[*side] >= self.to && table.is_ahead(*side, self.ahead);
        if by.iter().any(has_won) {
            steps.push(Step::Over);
        }
        steps
    }
}
