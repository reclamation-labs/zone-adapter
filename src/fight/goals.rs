// SPDX-License-Identifier: MIT

//! First to so many goals, and ahead by so many.

use super::{Event, Needs, Step, Table, Way, lead};
use crate::settings::{Fields, Problem};

#[derive(Debug, Clone, PartialEq)]
pub struct Goals {
    pub to: u32,
    pub ahead: u32,
}

pub(super) fn read(win: &mut Fields) -> Result<Box<dyn Way>, Problem> {
    Ok(Box::new(Goals {
        to: win.number("goals", 1, 99)? as u32,
        ahead: win.number_or("ahead", 1, 1, 99)? as u32,
    }))
}

impl Way for Goals {
    fn fresh(&self) -> Box<dyn Way> {
        Box::new(self.clone())
    }

    fn rules(&self) -> String {
        format!("First to {} goals{}.", self.to, lead(self.ahead))
    }

    /// We do not know who scored, and kills are not the point.
    fn needs(&self) -> Needs {
        Needs {
            one_field: true,
            kills: false,
            ..Needs::default()
        }
    }

    fn happened(&mut self, event: Event, table: &mut Table, _now_ms: u64) -> Vec<Step> {
        let Event::Goal(side) = event else {
            return Vec::new();
        };
        if side >= table.score.len() {
            return Vec::new();
        }
        table.score[side] += 1;
        let mut steps = vec![Step::Goal { side }];
        if table.score[side] >= self.to && table.is_ahead(side, self.ahead) {
            steps.push(Step::Over);
        }
        steps
    }
}
