// SPDX-License-Identifier: MIT

//! What pilots type.

use super::engine::CALLED_OFF;
use super::*;

impl Referee {
    pub(super) fn command(&mut self, name: &str, command: &str, pilots: &Pilots, now_ms: u64) {
        let mut words = command.split_whitespace();
        let first = words.next().unwrap_or("").to_lowercase();
        // A match may hang on these, and in a match they say something once.
        match first.as_str() {
            "yes" | "y" | "ready" if self.match_of(name).is_some() => {
                return self.answer_check(name, true, pilots);
            }
            "no" | "n" if self.match_of(name).is_some() => {
                return self.answer_check(name, false, pilots);
            }
            "back" => return self.is_back(name, pilots, now_ms),
            _ => {}
        }
        // Five in ten seconds are enough for anybody.
        let recent = self.recent.entry(name.to_lowercase()).or_default();
        recent.retain(|at| at + 10_000 > now_ms);
        match recent.len() {
            0..5 => recent.push_back(now_ms),
            5 => {
                recent.push_back(now_ms);
                self.reply(pilots, name, "Slowly, please. Wait a few seconds.");
                return;
            }
            _ => return,
        }
        if self.recent.len() > 1_000 {
            self.recent
                .retain(|_, times| times.back().is_some_and(|at| at + 10_000 > now_ms));
        }
        let rest: Vec<&str> = words.collect();
        match first.as_str() {
            "queue" | "q" | "next" => {
                if let Some(mode) = self.mode_for(name, rest.first().copied(), pilots) {
                    if self.match_of(name).is_some() {
                        self.reply(pilots, name, "You are in a match.");
                    } else if self.check_engine(name, pilots) {
                        self.join(name, mode, false);
                    }
                }
            }
            "leave" | "l" | "cancel" => {
                if self.check_engine(name, pilots) {
                    let request = json!({ "do": "leave", "player": key(name) });
                    let name = name.to_string();
                    self.ask(request, Asked::Leave { name });
                }
            }
            "yes" | "y" | "ready" | "no" | "n" => {
                self.reply(pilots, name, "There is no match that waits for you.");
            }
            "rank" | "rating" | "stats" => {
                // The last word may be a mode, and names may have spaces.
                let (mode, about) = match rest.split_last() {
                    Some((last, others)) if self.settings.mode(last).is_some() => {
                        (self.settings.mode(last), others.join(" "))
                    }
                    _ => (Some(0), rest.join(" ")),
                };
                let about = if about.is_empty() {
                    name.to_string()
                } else {
                    about
                };
                if self.check_engine(name, pilots) && about.len() <= 32 {
                    let mode = mode.unwrap_or(0);
                    let format = &self.settings.modes[mode].format;
                    let request =
                        json!({ "do": "rating", "player": key(&about), "format": format });
                    let to = name.to_string();
                    self.ask(request, Asked::Rank { to, about, mode });
                }
            }
            "top" => {
                let mode = rest
                    .first()
                    .and_then(|m| self.settings.mode(m))
                    .unwrap_or(0);
                if self.check_engine(name, pilots) {
                    let format = &self.settings.modes[mode].format;
                    let request = json!({ "do": "top", "format": format, "count": 5 });
                    let to = name.to_string();
                    self.ask(request, Asked::Top { to, mode });
                }
            }
            "teams" => {
                let mode = rest
                    .first()
                    .and_then(|m| self.settings.mode(m))
                    .unwrap_or(0);
                let free: Vec<String> = pilots
                    .values()
                    .filter(|p| p.ship < WATCHING && self.match_of(&p.name).is_none())
                    .map(|p| key(&p.name))
                    .collect();
                if !(2..=64).contains(&free.len()) {
                    let line = "Even teams need from 2 to 64 pilots in ships.";
                    self.reply(pilots, name, line);
                } else if self.check_engine(name, pilots) {
                    let format = &self.settings.modes[mode].format;
                    let request = json!({ "do": "teams", "format": format, "players": free });
                    let to = name.to_string();
                    self.ask(request, Asked::Teams { to, mode });
                }
            }
            "who" | "status" => {
                let modes = self.settings.modes.iter().enumerate();
                let counts: Vec<String> = modes
                    .map(|(at, m)| {
                        let count = self.queued.values().filter(|q| **q == at).count();
                        format!("{} {count}", m.names[0])
                    })
                    .collect();
                let mut lines = vec![format!("In the queue: {}", counts.join(", "))];
                for one in self.matches.values().filter(|m| m.is_playing()) {
                    let sides: Vec<String> =
                        (0..one.players.len()).map(|s| one.side_name(s)).collect();
                    let shown = &self.settings.modes[one.mode].names[0];
                    lines.push(format!("{shown}: {} {}", sides.join(" vs "), one.score()));
                }
                for line in lines {
                    self.reply(pilots, name, line);
                }
            }
            "stop" => self.stop(name, &rest.join(" "), pilots),
            "help" | "commands" => {
                let names: Vec<&str> = self
                    .settings
                    .modes
                    .iter()
                    .map(|m| m.names[0].as_str())
                    .collect();
                let line = format!(
                    "!queue [{}] !leave !who !rank [name] !top !teams. In a match: !yes !no !back",
                    names.join("|")
                );
                self.reply(pilots, name, line);
            }
            _ => {}
        }
    }

    /// Staff call off the match of a pilot.
    pub(super) fn stop(&mut self, by: &str, whose: &str, pilots: &Pilots) {
        if !self.settings.staff.iter().any(|s| same(s, by)) {
            return;
        }
        let Some(reference) = self.match_of(whose) else {
            self.reply(pilots, by, "Name a pilot who is in a match: !stop name");
            return;
        };
        self.dismiss(&reference, pilots, CALLED_OFF);
    }

    pub(super) fn check_engine(&mut self, name: &str, pilots: &Pilots) -> bool {
        if !self.is_engine_ready {
            let line = "The match server is not there at the moment. Please try again soon.";
            self.reply(pilots, name, line);
        }
        self.is_engine_ready
    }

    pub(super) fn mode_for(
        &mut self,
        name: &str,
        word: Option<&str>,
        pilots: &Pilots,
    ) -> Option<usize> {
        let found = match word {
            Some(word) => self.settings.mode(word),
            None if self.settings.modes.len() == 1 => Some(0),
            None => None,
        };
        if found.is_none() {
            let names: Vec<&str> = self
                .settings
                .modes
                .iter()
                .map(|m| m.names[0].as_str())
                .collect();
            let line = format!("Which one? !queue {}", names.join(", !queue "));
            self.reply(pilots, name, line);
        }
        found
    }

    pub(super) fn join(&mut self, name: &str, mode: usize, again: bool) {
        let format = &self.settings.modes[mode].format;
        let request = json!({ "do": "join", "player": key(name), "formats": [format] });
        let name = name.to_string();
        self.ask(request, Asked::Join { name, mode, again });
    }

    pub(super) fn answer_check(&mut self, name: &str, is_yes: bool, pilots: &Pilots) {
        let Some(reference) = self.match_of(name) else {
            return;
        };
        let own = key(name);
        let one = &self.matches[&reference];
        let total = one.all().count();
        let Phase::Asking { yes } = &one.phase else {
            return;
        };
        if yes.contains(&own) {
            return;
        }
        if is_yes {
            let ready = yes.len() + 1;
            self.accept(&reference, name);
            self.reply(pilots, name, format!("Ready: {ready} of {total}."));
        } else {
            self.respond(&reference, &own, "decline");
        }
    }

    pub(super) fn accept(&mut self, reference: &str, name: &str) {
        if let Some(one) = self.matches.get_mut(reference)
            && let Phase::Asking { yes } = &mut one.phase
        {
            yes.insert(key(name));
        }
        self.respond(reference, name, "accept");
    }
}
