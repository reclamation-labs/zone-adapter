// SPDX-License-Identifier: MIT

//! Staff says who won. For every game that the bot knows nothing about.

use super::{Event, Needs, Step, Table, Way};
use crate::settings::{Fields, Problem};

#[derive(Debug, Clone, PartialEq)]
pub struct Staff;

pub(super) fn read(win: &mut Fields) -> Result<Box<dyn Way>, Problem> {
    if win.flag_or("staff", false)? {
        Ok(Box::new(Staff))
    } else {
        Err(Problem::new(win.path("staff"), "must be true"))
    }
}

impl Way for Staff {
    fn fresh(&self) -> Box<dyn Way> {
        Box::new(Self)
    }

    fn rules(&self) -> String {
        "Staff says who won.".to_string()
    }

    /// Watching may be a part of the game.
    fn needs(&self) -> Needs {
        Needs {
            ships: false,
            kills: false,
            staff: true,
            ..Needs::default()
        }
    }

    fn happened(&mut self, event: Event, table: &mut Table, _now_ms: u64) -> Vec<Step> {
        let Event::Named(winner) = event else {
            return Vec::new();
        };
        if let Some(side) = winner {
            table.score[side] = 1;
        }
        vec![Step::Over]
    }

    /// Nobody told us how clear it was.
    fn margin(&self, _table: &Table) -> f64 {
        0.0
    }
}
