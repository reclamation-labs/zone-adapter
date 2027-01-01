// SPDX-License-Identifier: MIT

//! What pilots type.

use super::engine::{CALLED_OFF, LADDER_PAGE};
use super::*;

/// How long staff has to say it again.
const CONFIRM_MS: u64 = 30_000;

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
        if !self.has_patience(name, &first, pilots, now_ms) {
            return;
        }
        // `!rating Name:4v4` is a habit of many.
        let text = words.collect::<Vec<_>>().join(" ");
        let is_rating = matches!(
            first.as_str(),
            "rank" | "rating" | "r" | "stats" | "top" | "ladder"
        );
        let text = if is_rating {
            text.replace(':', " ")
        } else {
            text
        };
        let rest: Vec<&str> = text.split_whitespace().collect();
        let all = rest.join(" ");
        match first.as_str() {
            "queue" | "q" | "next" | "playing" | "p" => {
                if let Some(mode) = self.mode_for(name, rest.first().copied(), pilots) {
                    self.queue(name, mode, pilots);
                }
            }
            "leave" | "l" | "cancel" | "cancelnext" | "notplaying" | "np" => {
                if self.check_engine(name, pilots) {
                    let request = json!({ "do": "leave", "player": key(name) });
                    let name = name.to_string();
                    self.ask(request, Asked::Leave { name });
                }
            }
            "yes" | "y" | "ready" | "no" | "n" => {
                self.reply(pilots, name, "There is no match that waits for you.");
            }
            "group" => self.invite(name, &all, pilots, now_ms),
            "accept" => self.join_group(name, &all, pilots, now_ms),
            "ungroup" => self.leave_group(name, pilots),
            "rank" | "rating" | "r" | "stats" => {
                // The last word may be a mode, and names may have spaces.
                let (mode, about) = match rest.split_last() {
                    Some((last, others)) if self.settings.mode(last).is_some() => {
                        (self.settings.mode(last), others.join(" "))
                    }
                    _ => (None, all),
                };
                let mode = mode.unwrap_or_else(|| self.usual_mode(name));
                let about = if about.is_empty() {
                    name.to_string()
                } else {
                    about
                };
                if self.check_engine(name, pilots) && about.len() <= 32 {
                    let format = &self.settings.modes[mode].format;
                    let request =
                        json!({ "do": "rating", "player": key(&about), "format": format });
                    let to = name.to_string();
                    self.ask(request, Asked::Rank { to, about, mode });
                }
            }
            "top" | "ladder" => {
                let mode = self.mode_or_usual(name, rest.first());
                let page = rest.last().and_then(|word| word.parse().ok());
                let page = page.unwrap_or(1).clamp(1, 100 / LADDER_PAGE);
                if self.check_engine(name, pilots) {
                    let format = &self.settings.modes[mode].format;
                    let request =
                        json!({ "do": "top", "format": format, "count": page * LADDER_PAGE });
                    let to = name.to_string();
                    self.ask(request, Asked::Top { to, mode, page });
                }
            }
            "even" => self.even(name, rest.first(), pilots),
            "teams" | "t" => self.show_teams(name, &all, pilots),
            "who" | "status" | "listplaying" | "lp" => self.show_queue(name, pilots),
            "stop" => self.stop(name, &all, pilots),
            "winner" => self.decide(name, &all, true, pilots, now_ms),
            "draw" => self.decide(name, &all, false, pilots, now_ms),
            "confirm" => self.confirm(name, pilots, now_ms),
            "help" | "commands" => self.help(name, pilots),
            "info" => {
                let mode = self.mode_or_usual(name, rest.first());
                self.info(name, mode, pilots);
            }
            _ => {}
        }
    }

    /// Five commands in ten seconds are enough for anybody, and two of those
    /// with a long answer.
    fn has_patience(&mut self, name: &str, command: &str, pilots: &Pilots, now_ms: u64) -> bool {
        let what = match command {
            "help" | "commands" | "info" => Used::Long,
            _ => Used::Short,
        };
        let recent = self.recent.entry(name.to_lowercase()).or_default();
        recent.retain(|(at, _)| at + 10_000 > now_ms);
        let count = |what: Used| recent.iter().filter(|(_, one)| *one == what).count();
        let (long, short) = (count(Used::Long), count(Used::Short));
        let is_fine = long + short < 5 && (what == Used::Short || long < 2);
        if is_fine {
            recent.push_back((now_ms, what));
        } else if count(Used::Warned) == 0 {
            recent.push_back((now_ms, Used::Warned));
            self.reply(pilots, name, "Slowly, please. Wait a few seconds.");
        }
        if self.recent.len() > 1_000 {
            self.recent
                .retain(|_, used| used.back().is_some_and(|(at, _)| at + 10_000 > now_ms));
        }
        is_fine
    }

    fn queue(&mut self, name: &str, mode: usize, pilots: &Pilots) {
        let group = self.group_of(name);
        let friend = |is_it: &dyn Fn(&str) -> bool| group.iter().find(|one| is_it(one)).cloned();
        let busy = friend(&|one| self.match_of(one).is_some());
        let away = friend(&|one| find(pilots, one).is_none());
        if self.match_of(name).is_some() {
            self.reply(pilots, name, "You are in a match.");
        } else if let Some(busy) = busy {
            self.reply(pilots, name, format!("{busy} of your group is in a match."));
        } else if let Some(away) = away {
            let line = format!("{away} of your group is not here. !ungroup leaves the group.");
            self.reply(pilots, name, line);
        } else if self.closed.contains(&mode) {
            let shown = &self.settings.modes[mode].names[0];
            let line = format!("{shown} is not open at the moment.");
            self.reply(pilots, name, line);
        } else if self.check_engine(name, pilots) {
            let mut names = group;
            names.retain(|one| !same(one, name));
            names.insert(0, name.to_string());
            self.join(names, mode, false);
        }
    }

    /// Two even teams out of everybody in a ship.
    fn even(&mut self, name: &str, word: Option<&&str>, pilots: &Pilots) {
        let mode = self.mode_or_usual(name, word);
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

    /// Who waits, and what is played.
    fn show_queue(&mut self, name: &str, pilots: &Pilots) {
        let modes = self.settings.modes.iter().enumerate();
        let counts: Vec<String> = modes
            .map(|(at, m)| {
                let count = self.queued.values().filter(|q| **q == at).count();
                format!("{} {count}", m.names[0])
            })
            .collect();
        let mut lines = vec![format!("In the queue: {}", counts.join(", "))];
        lines.extend(self.match_lines());
        if let Some(mode) = self.queued.get(&key(name)) {
            lines.push(format!(
                "You wait for {}.",
                self.settings.modes[*mode].names[0]
            ));
        }
        for line in lines {
            self.reply(pilots, name, line);
        }
    }

    /// One line for each match that is on.
    fn match_lines(&self) -> Vec<String> {
        let playing = self.matches.values().filter(|m| m.is_playing());
        playing
            .map(|one| {
                let sides = (0..one.players.len()).map(|s| one.side_name(s));
                let sides = sides.collect::<Vec<_>>().join(" vs ");
                let shown = &self.settings.modes[one.mode].names[0];
                format!("{shown}: {sides} {}", one.score())
            })
            .collect()
    }

    /// Everybody in the match of this pilot, or in the only one.
    fn show_teams(&mut self, name: &str, whose: &str, pilots: &Pilots) {
        let whose = if whose.is_empty() { name } else { whose };
        let playing: Vec<&Match> = self.matches.values().filter(|m| m.is_playing()).collect();
        let own = playing.iter().find(|m| m.seat_of(whose).is_some());
        let lines = match (own, &playing[..]) {
            (Some(one), _) | (None, [one]) => self.team_lines(one),
            (None, []) => vec!["There is no match at the moment. !who shows who waits.".into()],
            _ => {
                let mut lines = self.match_lines();
                lines.push("!teams Name shows the match of this pilot.".to_string());
                lines
            }
        };
        for line in lines {
            self.reply(pilots, name, line);
        }
    }

    fn team_lines(&self, one: &Match) -> Vec<String> {
        let shown = &self.settings.modes[one.mode].names[0];
        let base = one.base_name(&self.settings.fields[&one.slot], 0);
        let place = base.map_or(String::new(), |base| format!(" at {base}"));
        let mut lines = vec![format!("{shown}{place}, {}", one.score())];
        for (side, players) in one.players.iter().enumerate() {
            let names: Vec<&str> = players.iter().map(|p| p.name.as_str()).collect();
            for part in names.chunks(9) {
                lines.push(format!("Side {}: {}", side + 1, part.join(", ")));
            }
        }
        // Many sides of one are a line, and not a page.
        if one.players.len() > 4 {
            let names: Vec<&str> = one.all().map(|p| p.name.as_str()).collect();
            lines.truncate(1);
            lines.extend(names.chunks(9).map(|part| part.join(", ")));
        }
        lines
    }

    /// Staff call off the match of a pilot.
    pub(super) fn stop(&mut self, by: &str, whose: &str, pilots: &Pilots) {
        if !self.is_staff(by) {
            return;
        }
        let Some(reference) = self.match_of(whose) else {
            self.reply(pilots, by, "Name a pilot who is in a match: !stop name");
            return;
        };
        self.dismiss(&reference, pilots, CALLED_OFF);
    }

    /// Staff say who won, where the bot cannot know. It counts when they say
    /// it a second time.
    fn decide(&mut self, by: &str, whose: &str, is_won: bool, pilots: &Pilots, now_ms: u64) {
        if !self.is_staff(by) {
            return;
        }
        let found = self
            .match_of(whose)
            .map(|reference| &self.matches[&reference]);
        let line = match found {
            None => "Name a pilot who is in a match: !winner Name, or !draw Name".to_string(),
            Some(one) if !one.fight.needs().staff => "The bot decides this one itself.".to_string(),
            Some(one) if !one.fight.is_on() => "This match has not begun.".to_string(),
            Some(one) => {
                let side = one.seat_of(whose).map(|(side, _)| side);
                let shown = &self.settings.modes[one.mode].names[0];
                let sides = (0..one.players.len()).map(|side| one.side_name(side));
                let sides = sides.collect::<Vec<_>>().join(" vs ");
                let result = match side.filter(|_| is_won) {
                    Some(side) => format!("{} wins", one.side_name(side)),
                    None => "a draw".to_string(),
                };
                let line = format!("{shown}, {sides}: {result}? !confirm within 30 seconds.");
                let decision = Decision {
                    reference: one.reference.clone(),
                    winner: side.filter(|_| is_won),
                    until_ms: now_ms + CONFIRM_MS,
                };
                self.decisions.insert(key(by), decision);
                line
            }
        };
        self.reply(pilots, by, line);
    }

    fn confirm(&mut self, by: &str, pilots: &Pilots, now_ms: u64) {
        if !self.is_staff(by) {
            return;
        }
        let decision = self.decisions.remove(&key(by));
        let Some(decision) = decision.filter(|one| one.until_ms > now_ms) else {
            self.reply(pilots, by, "There is nothing to confirm.");
            return;
        };
        let one = self.matches.get_mut(&decision.reference);
        let steps = one.map_or(Vec::new(), |one| one.fight.named(decision.winner, now_ms));
        if steps.is_empty() {
            self.reply(pilots, by, "This match is over already.");
        }
        self.follow(&decision.reference, steps, pilots, now_ms);
    }

    pub(super) fn check_engine(&mut self, name: &str, pilots: &Pilots) -> bool {
        if !self.is_engine_ready {
            let line = "The match server is not there at the moment. Please try again soon.";
            self.reply(pilots, name, line);
        }
        self.is_engine_ready
    }

    /// What they queued for last, or else the first mode.
    fn usual_mode(&self, name: &str) -> usize {
        self.last_mode.get(&key(name)).copied().unwrap_or(0)
    }

    fn mode_or_usual(&self, name: &str, word: Option<&&str>) -> usize {
        let named = word.and_then(|word| self.settings.mode(word));
        named.unwrap_or_else(|| self.usual_mode(name))
    }

    pub(super) fn mode_for(
        &mut self,
        name: &str,
        word: Option<&str>,
        pilots: &Pilots,
    ) -> Option<usize> {
        let Some(word) = word else {
            return Some(self.usual_mode(name));
        };
        let found = self.settings.mode(word);
        if found.is_none() {
            let names = self.settings.modes.iter().map(|m| m.names[0].as_str());
            let names = names.collect::<Vec<_>>().join(", !queue ");
            self.reply(pilots, name, format!("Which one? !queue {names}"));
        }
        found
    }

    /// The first name is who asked for it.
    pub(super) fn join(&mut self, names: Vec<String>, mode: usize, again: bool) {
        let format = &self.settings.modes[mode].format;
        let request = if let [one] = &names[..] {
            json!({ "do": "join", "player": key(one), "formats": [format] })
        } else {
            let players: Vec<Value> = names.iter().map(|n| json!({ "player": key(n) })).collect();
            let group = Self::group_name(&names);
            json!({ "do": "join", "group": group, "players": players, "formats": [format] })
        };
        self.ask(request, Asked::Join { names, mode, again });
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
