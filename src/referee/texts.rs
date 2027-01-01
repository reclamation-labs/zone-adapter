// SPDX-License-Identifier: MIT

//! Help, and how everything works. A zone can put its own lines in.

use super::*;

impl Referee {
    fn mode_names(&self) -> String {
        let names = self.settings.modes.iter().map(|m| m.names[0].as_str());
        names.collect::<Vec<_>>().join(", ")
    }

    pub(super) fn open_line(&self) -> String {
        let texts = &self.settings.texts;
        texts.greeting.clone().unwrap_or_else(|| {
            let names = self.mode_names();
            format!("{} are open: {names}. Type !queue, or !help.", texts.name)
        })
    }

    pub(super) fn help(&mut self, name: &str, pilots: &Pilots) {
        let shown = &self.settings.modes[0].names[0];
        let mut lines = vec![
            format!("{}: {}", self.settings.texts.name, self.mode_names()),
            format!("Play     !queue {shown} (!p), !leave (!np), !who (!lp)"),
            "Friends  !group Name, !accept, !ungroup: one side, one queue".to_string(),
            "Match    !yes, !no, !back after a lost connection, !teams (!t)".to_string(),
            format!("Ratings  !rating Name {shown} (!r), !ladder {shown} 2"),
            format!("More     !info {shown}, !even {shown} for even teams of all in ships"),
        ];
        if self.is_staff(name) {
            lines.push("Staff    !stop Name, !winner Name, !draw Name".to_string());
        }
        for line in lines {
            self.reply(pilots, name, line);
        }
    }

    /// Only what is true for this mode, as the engine told it.
    pub(super) fn info(&mut self, name: &str, mode: usize, pilots: &Pilots) {
        let mut lines = self.settings.texts.info.clone();
        if lines.is_empty() {
            let rules = &self.settings.modes[mode];
            let shown = &rules.names[0];
            lines.push(format!("{}: how {shown} works", self.settings.texts.name));
            lines.push(format!(
                "Queue    !queue {shown}. The fairest teams among those who wait play. Friends in a group stay on one side."
            ));
            lines.push(format!("Winning  {}", rules.win.rules()));
            if let Some(format) = self.formats.get(&mode)
                && format["rated"] == json!(true)
            {
                let start = format["starting_rating"].as_i64().unwrap_or(1500);
                let pace = if format["mmr"].is_string() && format["mmr"] != "elo" {
                    "The first matches move it most, until it knows you."
                } else {
                    "Beating a stronger side moves it more."
                };
                lines.push(format!("Rating   Everybody starts at {start}. {pace}"));
                lines.push(format!(
                    "Ladder   !ladder {shown} has the best, once they have played enough."
                ));
            }
            let wait = seconds(self.settings.missing_ms);
            lines.push(format!(
                "Leaving  You have {wait} seconds in a match to come back. Then your side goes on without you."
            ));
        }
        for line in lines {
            self.reply(pilots, name, line);
        }
    }
}
