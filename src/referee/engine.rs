// SPDX-License-Identifier: MIT

//! What Match Engine Server says: answers and events.

use super::*;

pub(super) const CALLED_OFF: &str = "This match was called off. No rating changes.";

impl Referee {
    /// There is a connection to Match Engine Server. The first thing to send.
    pub fn engine_connected(&mut self, token: &str) -> Vec<Do> {
        self.asked.clear();
        self.is_engine_ready = false;
        let hello = json!({ "do": "hello", "protocol": 1, "token": token });
        self.ask(hello, Asked::Hello);
        self.done()
    }

    pub fn engine_lost(&mut self) {
        self.asked.clear();
        self.is_engine_ready = false;
    }

    pub fn engine_said(&mut self, line: &Value, pilots: &Pilots, now_ms: u64) -> Vec<Do> {
        if line["event"].is_string() {
            self.event(line, pilots);
        } else if let Some(asked) = line["id"].as_u64().and_then(|id| self.asked.remove(&id)) {
            self.answer(asked, line, pilots, now_ms);
        }
        self.done()
    }

    pub(super) fn answer(&mut self, asked: Asked, line: &Value, pilots: &Pilots, now_ms: u64) {
        let is_ok = line["ok"] == json!(true);
        let code = text(&line["error"], "code").to_string();
        match asked {
            Asked::Hello if is_ok => self.greeted(text(line, "run").to_string(), pilots),
            Asked::Hello | Asked::Quiet => {}
            Asked::Formats => {
                let known = line["formats"].as_array().cloned().unwrap_or_default();
                for mode in &self.settings.modes {
                    if !known.iter().any(|f| text(f, "format") == mode.format) {
                        eprintln!(
                            "zone-adapter: Match Engine Server has no format {}",
                            mode.format
                        );
                    }
                }
            }
            Asked::Join { name, mode, again } => {
                if is_ok {
                    self.queued.insert(key(&name), mode);
                    self.last_mode.insert(key(&name), mode);
                    // Somebody may have left while the answer was on its way.
                    if find(pilots, &name).is_none() {
                        self.leave_queue(&name);
                        return;
                    }
                    let shown = self.settings.modes[mode].names[0].clone();
                    if !again {
                        let waiting = self.queued.values().filter(|m| **m == mode).count();
                        let line = format!(
                            "You are in the queue for {shown}. Waiting here: {waiting}. !leave takes you out."
                        );
                        // In one row with the question that may follow at once.
                        self.tell(pilots, &name, line);
                    }
                } else if !again || code != "already_queued" {
                    let line = self.refusal(&code, line);
                    self.reply(pilots, &name, line);
                }
            }
            Asked::Leave { name } => {
                self.queued.remove(&key(&name));
                let line = if is_ok {
                    "You are out of the queue."
                } else {
                    "You are not in the queue."
                };
                self.reply(pilots, &name, line);
            }
            Asked::Rank { to, about, mode } => {
                let shown = self.settings.modes[mode].names[0].clone();
                let line = if !is_ok {
                    format!("There is no rating for {shown}.")
                } else if line["stored"] != json!(true) {
                    format!("{about} has no matches of {shown} yet.")
                } else {
                    rank_line(&about, &shown, line)
                };
                self.reply(pilots, &to, line);
            }
            Asked::Top { to, mode } => {
                let shown = self.settings.modes[mode].names[0].clone();
                let players = line["players"].as_array().cloned().unwrap_or_default();
                if players.is_empty() {
                    let line = format!("Nobody has finished the placement matches of {shown} yet.");
                    self.reply(pilots, &to, line);
                }
                for (at, player) in players.iter().enumerate() {
                    let value = player["proven"].as_i64().or(player["rating"].as_i64());
                    let line = format!(
                        "{}. {}  {}",
                        at + 1,
                        shown_name(pilots, text(player, "player")),
                        value.unwrap_or(0)
                    );
                    self.reply(pilots, &to, line);
                }
            }
            Asked::Teams { to, mode } => self.even_teams(&to, mode, line, pilots, now_ms),
            Asked::Matches => self.compare(line, pilots, now_ms),
            Asked::Start { reference } => {
                // The answer to an earlier try may have been lost.
                if is_ok || text(&line["error"], "state") == "active" {
                    self.begin(&reference, pilots, now_ms);
                } else {
                    self.call_off(&reference, pilots, CALLED_OFF);
                }
            }
            Asked::Cancel { reference } => {
                // If it worked, the event does the rest.
                if !is_ok {
                    self.call_off(&reference, pilots, CALLED_OFF);
                }
            }
            Asked::Result { reference } => {
                if is_ok {
                    // The ratings come with the event, unless it was counted
                    // before and there is none.
                    if text(line, "result") == "already_counted" {
                        self.settled(&reference, line, pilots);
                    }
                    return;
                }
                let why = match code.as_str() {
                    "match_lost" | "match_too_old" | "unknown_match" => {
                        "The match server was started again in the meantime, so this match does not count. Sorry!"
                    }
                    // It says so and stops. The next run gets the result again.
                    "storage_failed" => return,
                    _ => {
                        "The match server did not accept this result, so the match does not count."
                    }
                };
                eprintln!("zone-adapter: the result of {reference} was refused: {code}");
                self.call_off(&reference, pilots, why);
            }
        }
    }

    fn even_teams(&mut self, to: &str, mode: usize, line: &Value, pilots: &Pilots, now_ms: u64) {
        let empty = Vec::new();
        let sides = line["sides"].as_array().unwrap_or(&empty);
        if sides.is_empty() {
            self.reply(pilots, to, "These pilots cannot be split into teams.");
            return;
        }
        // Everybody wants to hear it, but not again and again.
        let is_public = self.teams_ms.is_none_or(|at| at + 15_000 <= now_ms);
        if is_public {
            self.teams_ms = Some(now_ms);
        }
        let shown = self.settings.modes[mode].names[0].clone();
        for (at, side) in sides.iter().enumerate() {
            let chance = line["chances"][at].as_f64().unwrap_or(0.0) * 100.0;
            let names: Vec<String> = side
                .as_array()
                .unwrap_or(&empty)
                .iter()
                .filter_map(Value::as_str)
                .map(|name| shown_name(pilots, name))
                .collect();
            // Names have up to 19 letters, and a line has room for nine.
            for part in names.chunks(9) {
                let names = part.join(", ");
                let line = format!("Even teams for {shown}, {} ({chance:.0}%): {names}", at + 1);
                if is_public {
                    self.announce(line);
                } else {
                    self.reply(pilots, to, line);
                }
            }
        }
    }

    fn greeted(&mut self, run: String, pilots: &Pilots) {
        let is_new = self.run.replace(run.clone()) != Some(run);
        self.is_engine_ready = true;
        self.ask(json!({ "do": "subscribe" }), Asked::Quiet);
        self.ask(json!({ "do": "formats" }), Asked::Formats);
        // A result may have been saved just before the engine stopped, and
        // the new run knows. Places are free only after the answers.
        let results: Vec<(String, Value)> = self
            .matches
            .values()
            .filter_map(|m| Some((m.reference.clone(), m.result.clone()?)))
            .collect();
        for (reference, result) in results {
            self.ask(result, Asked::Result { reference });
        }
        if is_new {
            // The new run knows nothing of these matches and gives their
            // places to others.
            for reference in self.without_result() {
                let why = "The match server was started again, so this match does not count. Please queue again.";
                self.call_off(&reference, pilots, why);
            }
            // The queue is gone too, but we know who was in it.
            for (name, mode) in self.queued.clone() {
                self.join(&name, mode, true);
            }
        }
        self.ask(json!({ "do": "matches" }), Asked::Matches);
    }

    pub(super) fn without_result(&self) -> Vec<String> {
        let open = self.matches.values().filter(|m| m.result.is_none());
        open.map(|m| m.reference.clone()).collect()
    }

    /// Events may have been lost with a connection, and this program may have
    /// been started again. What the engine has is what counts.
    fn compare(&mut self, line: &Value, pilots: &Pilots, now_ms: u64) {
        let empty = Vec::new();
        let ours = |field: &str| -> BTreeMap<String, String> {
            let list = line[field].as_array().unwrap_or(&empty).iter();
            list.filter(|one| self.is_ours(one))
                .map(|one| (text(one, "match").into(), text(one, "state").into()))
                .collect()
        };
        let (theirs, to_clear) = (ours("matches"), ours("to_clear"));
        for reference in to_clear.keys() {
            if !self.matches.contains_key(reference) {
                self.clear(reference);
            }
        }
        for reference in theirs.keys() {
            if !self.matches.contains_key(reference) {
                self.cancel(reference);
                self.clear(reference);
            }
        }
        for reference in self.without_result() {
            let phase = self.matches[&reference].phase.clone();
            match (theirs.get(&reference).map(String::as_str), phase) {
                (None, _) => {
                    self.call_off(&reference, pilots, CALLED_OFF);
                    self.clear(&reference);
                }
                (Some("ready_check"), Phase::Asking { yes }) => {
                    // The answers may have been lost.
                    for name in yes {
                        self.respond(&reference, &name, "accept");
                    }
                }
                (Some("ready"), Phase::Asking { .. } | Phase::Starting) => {
                    self.start(&reference, pilots);
                }
                (Some("active"), Phase::Asking { .. } | Phase::Starting) => {
                    self.begin(&reference, pilots, now_ms);
                }
                _ => {}
            }
        }
    }

    pub(super) fn cancel(&mut self, reference: &str) {
        let request = json!({ "do": "cancel", "match": reference });
        let reference = reference.to_string();
        self.ask(request, Asked::Cancel { reference });
    }

    /// End a match for good. A cancel before the start puts everybody back
    /// into the queue, where the same match would form again at once. With
    /// one of them gone it cannot, and then the others leave as well.
    pub(super) fn dismiss(&mut self, reference: &str, pilots: &Pilots, why: &str) {
        let Some(one) = self.matches.get(reference) else {
            return;
        };
        if one.is_playing() {
            self.cancel(reference);
        } else {
            let names: Vec<String> = one.all().map(|p| key(&p.name)).collect();
            if let Some(first) = names.first() {
                self.respond(reference, first, "disconnected");
            }
            // If it has started in this moment, that came too late.
            self.cancel(reference);
            for name in &names {
                self.leave_queue(name);
            }
        }
        self.call_off(reference, pilots, why);
        self.clear(reference);
    }

    pub(super) fn clear(&mut self, reference: &str) {
        self.ask(json!({ "do": "clear", "match": reference }), Asked::Quiet);
    }

    pub(super) fn is_ours(&self, one: &Value) -> bool {
        let place = &one["place"];
        text(place, "server") == self.settings.place.0
            && text(place, "arena") == self.settings.place.1
    }

    pub(super) fn refusal(&self, code: &str, line: &Value) -> String {
        match code {
            "already_queued" => "You are in the queue already. !leave takes you out.".to_string(),
            "in_match" => "You are in a match.".to_string(),
            "queue_full" => "The queue is full. Try again soon.".to_string(),
            "blocked" => {
                "You left or declined matches, so you have to wait before you can queue again."
                    .to_string()
            }
            _ => {
                eprintln!(
                    "zone-adapter: Match Engine Server refused a player: {}",
                    line["error"]
                );
                "That did not work. Please tell the staff.".to_string()
            }
        }
    }

    pub(super) fn event(&mut self, line: &Value, pilots: &Pilots) {
        let reference = text(line, "match").to_string();
        match text(line, "event") {
            // Everybody queues alone here, and is a group with their own name.
            "left_queue" | "dissolved" => {
                self.queued.remove(text(line, "group"));
            }
            "requeued" => {
                let name = text(line, "group");
                if let Some(mode) = self.last_mode.get(name) {
                    self.queued.insert(name.to_string(), *mode);
                }
            }
            "match_formed" if self.is_ours(line) => self.formed(line, pilots),
            "match_ready" if self.matches.contains_key(&reference) => {
                self.start(&reference, pilots);
            }
            "match_ended" if self.matches.contains_key(&reference) => {
                self.ended(&reference, line, pilots);
            }
            _ => {}
        }
    }
}

/// The engine knows names in small letters. This is how the zone shows them.
pub(super) fn shown_name(pilots: &Pilots, name: &str) -> String {
    let pilot = find(pilots, name).map(|id| &pilots[&id]);
    pilot.map_or(name, |p| &p.name).to_string()
}

fn rank_line(about: &str, shown: &str, line: &Value) -> String {
    let rating = line["rating"].as_i64().unwrap_or(0);
    match (line["proven"].as_i64(), line["matches"].as_u64()) {
        (Some(proven), Some(matches)) => {
            let state = if line["placed"] == json!(true) {
                format!("proven {proven}")
            } else {
                "still in the placement matches".to_string()
            };
            format!("{about}, {shown}: {rating}, {state}, {matches} matches.")
        }
        _ => format!("{about}, {shown}: {rating}."),
    }
}
