// SPDX-License-Identifier: MIT

//! The course of a match, from its forming to everybody being home again.

use super::engine::shown_name;
use super::zone::MOST_RETURNS;
use super::*;

/// From lining up to the next round.
const AGAIN_MS: u64 = 4_000;
/// How long we try to get somebody into a ship.
const IDLE_MS: u64 = 10_000;

impl Referee {
    pub(super) fn formed(&mut self, line: &Value, pilots: &Pilots) {
        let reference = text(line, "match").to_string();
        let format = text(line, "format");
        let slot = text(&line["place"], "slot").to_string();
        let mode = self.settings.modes.iter().position(|m| m.format == format);
        let empty = Vec::new();
        let sides: Vec<Vec<Player>> = line["sides"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .map(|side| {
                let players = side.as_array().unwrap_or(&empty);
                let one = |p: &Value| Player::new(shown_name(pilots, text(p, "player")));
                players.iter().map(one).collect()
            })
            .collect();
        let field = self.settings.fields.get(&slot);
        let (Some(mode), true) = (mode, field.is_some_and(|f| f.teams.len() >= sides.len())) else {
            eprintln!(
                "zone-adapter: there is no field {slot} with enough teams, or no mode for {format}"
            );
            self.cancel(&reference);
            return;
        };
        let rules = &self.settings.modes[mode];
        let sizes: Vec<usize> = sides.iter().map(Vec::len).collect();
        let fight = Fight::new(rules.win.fresh(), &sizes, rules.round_ms, rules.match_ms);
        let shown = rules.names[0].clone();
        let one = Match {
            reference: reference.clone(),
            mode,
            slot,
            phase: Phase::Asking {
                yes: BTreeSet::new(),
            },
            players: sides,
            fight,
            result: None,
            base: 0,
            turn: 0,
            began_ms: None,
            has_places: false,
        };
        let names: Vec<String> = one.all().map(|p| p.name.clone()).collect();
        let versus = |name: &dyn Fn(usize) -> String| -> String {
            let sides: Vec<String> = (0..one.players.len()).map(name).collect();
            sides.join(" vs ")
        };
        let mut who = versus(&|side| {
            let names: Vec<&str> = one.players[side].iter().map(|p| p.name.as_str()).collect();
            names.join(", ")
        });
        if who.len() > 160 {
            who = versus(&|side| one.side_name(side));
        }
        self.matches.insert(reference.clone(), one);
        for name in &names {
            self.queued.remove(&key(name));
        }
        if self.settings.ready_check {
            let wait = line["answer_before_ms"]
                .as_u64()
                .zip(line["formed_ms"].as_u64());
            let wait = wait.map_or(15, |(end, begin)| seconds(end.saturating_sub(begin)));
            let question = format!("Type !yes within {wait} seconds, or !no. {shown}: {who}");
            self.tell_match(pilots, &reference, &question);
        } else {
            self.tell_match(pilots, &reference, &format!("Here we go! {shown}: {who}"));
        }
        for name in &names {
            if find(pilots, name).is_none() {
                self.respond(&reference, name, "disconnected");
            } else if !self.settings.ready_check {
                self.accept(&reference, name);
            }
        }
    }

    pub(super) fn respond(&mut self, reference: &str, name: &str, answer: &str) {
        let request =
            json!({ "do": "answer", "match": reference, "player": key(name), "answer": answer });
        self.ask(request, Asked::Quiet);
    }

    /// Everybody is ready. Nobody is moved before the engine agrees, because
    /// the place may be somebody else's by now.
    pub(super) fn start(&mut self, reference: &str, pilots: &Pilots) {
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        one.phase = Phase::Starting;
        for player in one.players.iter_mut().flatten() {
            player.remember(pilots);
        }
        let about = Asked::Start {
            reference: reference.to_string(),
        };
        self.ask(json!({ "do": "start", "match": reference }), about);
    }

    /// Ship, team and corner for everybody who is there, or for one.
    pub(super) fn line_up(
        &mut self,
        reference: &str,
        pilots: &Pilots,
        only: Option<&str>,
        now_ms: u64,
    ) {
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let field = &self.settings.fields[&one.slot];
        let fixed = self.settings.modes[one.mode].ship;
        let corners: Vec<Vec<Tile>> = (0..one.players.len())
            .map(|side| {
                let seats = 0..one.players[side].len();
                seats.map(|seat| one.corner(field, (side, seat))).collect()
            })
            .collect();
        for (side, players) in one.players.iter_mut().enumerate() {
            for (seat, player) in players.iter_mut().enumerate() {
                let state = one.fight.seat((side, seat));
                let Some(id) = find(pilots, &player.name) else {
                    continue;
                };
                let is_other = only.is_some_and(|name| !same(name, &player.name));
                if state.is_gone || state.is_missing || is_other {
                    continue;
                }
                let pilot = &pilots[&id];
                player.remember(pilots);
                if let Some(ship) = fixed {
                    player.ship = ship - 1;
                }
                player.is_benched = false;
                player.respawn_ms = None;
                // Some zones count changes of ships and throw out who has many.
                // Who still flies may have our order to watch before them.
                let needs_ship = pilot.ship != player.ship || player.is_sent_out(now_ms);
                if needs_ship {
                    self.out
                        .push(Do::Order(id, format!("*setship {}", player.ship + 1)));
                }
                if needs_ship || pilot.team != field.teams[side] {
                    self.out
                        .push(Do::Order(id, format!("*setfreq {}", field.teams[side])));
                }
                let (x, y) = corners[side][seat];
                self.out.push(Do::Order(id, format!("*warpto {x} {y}")));
                self.out.push(Do::Order(id, "*shipreset".to_string()));
            }
        }
    }

    /// The match is on: everybody to their corners, and count.
    pub(super) fn begin(&mut self, reference: &str, pilots: &Pilots, now_ms: u64) {
        let count = self.settings.countdown_s;
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        one.phase = Phase::Countdown {
            begins_ms: now_ms + u64::from(count) * 1000,
            said: None,
        };
        one.base = self.next_base.get(&one.slot).copied().unwrap_or(0);
        let field = &self.settings.fields[&one.slot];
        if let Some(base) = one.base_name(field, 0) {
            self.report_on(reference, &format!("it begins at {base}."));
        }
        self.line_up(reference, pilots, None, now_ms);
        self.look_for_everybody(reference, pilots, now_ms);
    }

    /// Who is not there is missing, whether the zone said that they left or
    /// not.
    fn look_for_everybody(&mut self, reference: &str, pilots: &Pilots, now_ms: u64) {
        let Some(one) = self.matches.get(reference) else {
            return;
        };
        let absent: Vec<String> = one
            .all()
            .filter(|p| p.missing_since.is_none() && find(pilots, &p.name).is_none())
            .map(|p| p.name.clone())
            .collect();
        for name in absent {
            self.missing(reference, &name, pilots, now_ms);
        }
    }

    /// Do what the course of the match asks for.
    pub(super) fn follow(
        &mut self,
        reference: &str,
        steps: Vec<Step>,
        pilots: &Pilots,
        now_ms: u64,
    ) {
        let is_last = steps.contains(&Step::Over);
        for step in steps {
            let Some(one) = self.matches.get_mut(reference) else {
                return;
            };
            match step {
                Step::Out { side, seat } if one.is_waiting((side, seat)) => {
                    one.players[side][seat].respawn_ms = Some(now_ms + self.settings.respawn_ms);
                }
                Step::Out { side, seat } => {
                    let score = one.score();
                    let is_for_good = one.fight.needs().returns;
                    let player = &mut one.players[side][seat];
                    player.is_benched = true;
                    player.respawn_ms = None;
                    let line = format!("{} is out. {score}", player.name);
                    if let Some(id) = find(pilots, &player.name)
                        && pilots[&id].ship != WATCHING
                    {
                        player.watch_ms = Some(now_ms);
                        self.out.push(Do::Watch(id));
                    }
                    if is_for_good {
                        self.report_on(reference, &line);
                    }
                }
                Step::Again { side, seat } => {
                    one.players[side][seat].respawn_ms = Some(now_ms + self.settings.respawn_ms);
                }
                Step::Round { winner } => {
                    let mut line = match winner {
                        Some(side) => {
                            format!("{} takes the round. {}", one.side_name(side), one.score())
                        }
                        None => format!("Nobody takes this round. {}", one.score()),
                    };
                    let field = &self.settings.fields[&one.slot];
                    if !is_last && let Some(base) = one.base_name(field, 1) {
                        line.push_str(&format!(". Next: {base}"));
                    }
                    one.phase = Phase::Pause {
                        until_ms: now_ms + self.settings.pause_ms,
                    };
                    self.report_on(reference, &line);
                }
                Step::Goal { side } => {
                    let line = format!("{} scores! {}", one.side_name(side), one.score());
                    self.report_on(reference, &line);
                }
                Step::Over => self.report(reference),
                Step::Void => {
                    self.report_on(reference, "nobody is left, so this match does not count.");
                    self.dismiss(reference, pilots, "");
                }
            }
        }
    }

    pub(super) fn report(&mut self, reference: &str) {
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let outcome = one.fight.outcome();
        let mut result = json!({
            "do": "result", "match": reference, "ranks": outcome.ranks, "margin": outcome.margin,
        });
        if one.fight.needs().kills && one.players.iter().any(|side| side.len() > 1) {
            let did = |(who, player): (At, &Player)| {
                let did = one.fight.performance(who);
                json!({ "player": key(&player.name), "performance": did })
            };
            result["pilots"] = one.all_seats().map(did).collect();
        }
        one.result = Some(result.clone());
        one.phase = Phase::Reporting;
        if self.is_engine_ready {
            let about = Asked::Result {
                reference: reference.to_string(),
            };
            self.ask(result, about);
        }
    }

    pub(super) fn ended(&mut self, reference: &str, line: &Value, pilots: &Pilots) {
        let needs_clearing = line["clear_needed"] == json!(true);
        match text(line, "reason") {
            "settled" => {
                self.settled(reference, line, pilots);
                return;
            }
            "ready_check_failed" => {
                let no = "Somebody was not ready. If you were, you are still in the queue.";
                self.tell_match(pilots, reference, no);
            }
            _ => self.tell_match(
                pilots,
                reference,
                "This match was called off. No rating changes.",
            ),
        }
        self.finish(reference, pilots, needs_clearing);
    }

    pub(super) fn settled(&mut self, reference: &str, line: &Value, pilots: &Pilots) {
        let Some(one) = self.matches.get(reference) else {
            return;
        };
        let shown = &self.settings.modes[one.mode].names[0];
        let ranks = one.fight.outcome().ranks;
        let first: Vec<usize> = (0..ranks.len()).filter(|s| ranks[*s] == 1).collect();
        // Where staff names the winner there is nothing to count.
        let is_counted = !one.fight.needs().staff;
        let headline = match first[..] {
            [side] if !is_counted => format!("{shown}: {} wins", one.side_name(side)),
            _ if !is_counted => format!("{shown}: a draw"),
            [side] => {
                // The winner first, as people say it.
                let mut score = one.fight.score().to_vec();
                score.swap(0, side);
                score[1..].sort_by(|a, b| b.cmp(a));
                let score: Vec<String> = score.iter().map(u32::to_string).collect();
                let score = score.join("-");
                format!("{shown}: {} wins {score}", one.side_name(side))
            }
            _ => format!("{shown}: a draw, {}", one.score()),
        };
        let mut lines = Vec::new();
        let mut ratings = BTreeMap::new();
        let empty = Vec::new();
        for change in line["ratings"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .flat_map(|s| s.as_array())
            .flatten()
        {
            let (before, after) = (change["before"].as_i64(), change["after"].as_i64());
            if let (Some(before), Some(after)) = (before, after) {
                let name = text(change, "player").to_string();
                let line = format!("Your rating: {before} -> {after} ({:+}).", after - before);
                ratings.insert(name.clone(), after);
                lines.push((name, line));
            }
        }
        let table = result_lines(one, shown, &ratings);
        self.announce(headline);
        for line in table {
            self.announce(line);
        }
        for (name, line) in lines {
            self.tell(pilots, &name, line);
        }
        self.finish(reference, pilots, true);
    }

    /// Everybody goes back to where they came from, and the place is free.
    pub(super) fn finish(&mut self, reference: &str, pilots: &Pilots, needs_clearing: bool) {
        let Some(one) = self.matches.remove(reference) else {
            return;
        };
        let field = &self.settings.fields[&one.slot];
        let teams = field.teams.clone();
        if one.began_ms.is_some() {
            // The next match goes on with the next base.
            let next = (one.base + one.turn + 1) % field.bases.len();
            self.next_base.insert(one.slot.clone(), next);
        }
        for (who, player) in one.all_seats() {
            let Some(home) = player.home else {
                continue;
            };
            let found = find(pilots, &player.name);
            if !self.is_open {
                self.strays.push(Stray {
                    name: player.name.clone(),
                    home,
                    is_benched: player.is_benched,
                });
            }
            // Who left for good went their own way.
            if let Some(id) = found
                && (!one.fight.seat(who).is_gone || teams.contains(&pilots[&id].team))
            {
                self.send_home(id, home, player.is_benched);
            }
        }
        if needs_clearing {
            self.clear(reference);
        }
    }

    /// End a match here, because the engine does not have it any more.
    pub(super) fn call_off(&mut self, reference: &str, pilots: &Pilots, why: &str) {
        if !why.is_empty() {
            self.tell_match(pilots, reference, why);
        }
        self.finish(reference, pilots, false);
    }

    fn send_home(&mut self, id: u16, (ship, team): (u8, u16), is_benched: bool) {
        if ship == WATCHING {
            self.out.push(Do::Watch(id));
            return;
        }
        if is_benched {
            self.out
                .push(Do::Order(id, format!("*setship {}", ship + 1)));
        }
        self.out.push(Do::Order(id, format!("*setfreq {team}")));
        self.out.push(Do::Order(id, "*shipreset".to_string()));
    }

    /// The bot is back in the zone. Whoever still stands where their match
    /// was goes home now.
    pub(super) fn send_strays_home(&mut self, pilots: &Pilots) {
        for stray in std::mem::take(&mut self.strays) {
            let Some(id) = find(pilots, &stray.name) else {
                continue;
            };
            let pilot = &pilots[&id];
            let mut fields = self.settings.fields.values();
            let is_there = fields.any(|f| f.teams.contains(&pilot.team))
                || stray.is_benched && pilot.ship == WATCHING;
            if is_there {
                self.send_home(id, stray.home, stray.is_benched);
                let why =
                    "The bot was away, and your match is over. Without a result no rating changes.";
                self.out.push(Do::Tell(id, why.to_string()));
            }
        }
    }

    pub fn tick(&mut self, pilots: &Pilots, now_ms: u64) -> Vec<Do> {
        if self.is_engine_ready && now_ms.saturating_sub(self.last_ping_ms) >= 60_000 {
            self.last_ping_ms = now_ms;
            self.ask(json!({ "do": "ping" }), Asked::Quiet);
            let seats: Vec<String> = self
                .matches
                .values()
                .flat_map(|m| m.all().map(|p| key(&p.name)))
                .collect();
            self.last_mode
                .retain(|name, _| seats.contains(name) || find(pilots, name).is_some());
            self.parties
                .retain(|_, names| names.iter().any(|name| self.last_mode.contains_key(name)));
            self.tidy_groups(pilots);
        }
        if self.is_open {
            let gone: Vec<String> = self
                .queued
                .keys()
                .filter(|n| find(pilots, n).is_none())
                .cloned()
                .collect();
            for name in gone {
                self.leave_queue(&name);
            }
        }
        for reference in self.matches.keys().cloned().collect::<Vec<_>>() {
            self.tick_match(&reference, pilots, now_ms);
        }
        self.look_around(pilots, now_ms);
        self.done()
    }

    /// Who should fly for a side and has been elsewhere, or in another ship
    /// than everybody has to fly, for two seconds. Zones
    /// drop orders about somebody who is still loading the arena. Who does not
    /// get a ship in ten seconds is missing.
    pub(super) fn astray(&mut self, reference: &str, pilots: &Pilots, now_ms: u64) -> Vec<String> {
        let Some(one) = self.matches.get_mut(reference) else {
            return Vec::new();
        };
        let teams = &self.settings.fields[&one.slot].teams;
        let may_watch = !one.fight.needs().ships;
        let fixed = self.settings.modes[one.mode].ship;
        let is_right = |p: &Pilot| p.ship != WATCHING && fixed.is_none_or(|s| p.ship == s - 1);
        let mut names = Vec::new();
        let mut idle = Vec::new();
        for (players, team) in one.players.iter_mut().zip(teams) {
            for player in players {
                let pilot = find(pilots, &player.name).map(|id| &pilots[&id]);
                let is_astray = pilot.is_some_and(|p| {
                    !(p.team == *team && is_right(p) || may_watch && p.ship == WATCHING)
                }) && !player.is_benched
                    && player.missing_since.is_none();
                let is_idle = is_astray && pilot.is_some_and(|p| p.ship == WATCHING);
                if !is_idle {
                    player.idle_ms = None;
                } else if *player.idle_ms.get_or_insert(now_ms) + IDLE_MS <= now_ms {
                    idle.push(player.name.clone());
                    continue;
                }
                if !is_astray {
                    player.astray_since = None;
                } else if *player.astray_since.get_or_insert(now_ms) + 2_000 <= now_ms {
                    player.astray_since = Some(now_ms);
                    names.push(player.name.clone());
                }
            }
        }
        for name in idle {
            self.missing(reference, &name, pilots, now_ms);
        }
        names
    }

    pub(super) fn tick_match(&mut self, reference: &str, pilots: &Pilots, now_ms: u64) {
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        if !one.is_playing() {
            return;
        }
        self.look_for_everybody(reference, pilots, now_ms);
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        // Who has been missing for too long is gone.
        let limit = self.settings.missing_ms;
        let mut gone = Vec::new();
        let mut returning = Vec::new();
        for (side, players) in one.players.iter_mut().enumerate() {
            for (seat, player) in players.iter_mut().enumerate() {
                if player
                    .missing_since
                    .is_some_and(|since| since + limit <= now_ms + player.away_ms)
                {
                    player.missing_since = None;
                    let why = if player.returns >= MOST_RETURNS {
                        "You left this match four times, so you are out of it."
                    } else {
                        "You were away for too long, so you are out of this match."
                    };
                    gone.push(((side, seat), player.name.clone(), why));
                }
                if player.respawn_ms.is_some_and(|at| at <= now_ms) {
                    player.respawn_ms = None;
                    if let Some(id) = find(pilots, &player.name) {
                        returning.push((id, (side, seat)));
                    }
                }
            }
        }
        for (id, who) in returning {
            let (x, y) = one.corner(&self.settings.fields[&one.slot], who);
            self.out.push(Do::Order(id, format!("*warpto {x} {y}")));
        }
        // First all of them, and then who won. Or the order of the list would
        // decide it.
        if !gone.is_empty() {
            let seats: Vec<At> = gone.iter().map(|(who, ..)| *who).collect();
            one.fight.gone(&seats, now_ms);
        }
        for name in self.astray(reference, pilots, now_ms) {
            self.line_up(reference, pilots, Some(&name), now_ms);
        }
        for (_, name, why) in gone {
            let request = json!({ "do": "left_early", "match": reference, "player": key(&name) });
            self.ask(request, Asked::Quiet);
            self.report_on(reference, &format!("{name} left the match."));
            self.tell(pilots, &name, why);
        }
        self.report_missing(reference, now_ms);
        self.keep_out(reference, pilots, now_ms);
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let steps = one.fight.judge(now_ms);
        if !steps.is_empty() {
            self.follow(reference, steps, pilots, now_ms);
            return;
        }
        match &mut one.phase {
            Phase::Countdown { begins_ms, said } => {
                // Without an opponent there is nothing to begin. They come
                // back, or they are gone for good soon.
                if !one.fight.can_begin() {
                    (*begins_ms, *said) = (now_ms + AGAIN_MS, None);
                    return;
                }
                let left = seconds(begins_ms.saturating_sub(now_ms)) as u32;
                if left == 0 {
                    one.fight.begin(now_ms);
                    one.began_ms.get_or_insert(now_ms);
                    for player in one.players.iter_mut().flatten() {
                        player.spot = None;
                        (player.was_outside, player.was_away) = (false, false);
                    }
                    one.phase = Phase::Playing;
                    self.tell_sides(pilots, reference, "GO!");
                } else if said.is_none_or(|last| left < last) {
                    // The first one is not said, because everybody is on
                    // their way to their frequency. Then one line for each
                    // side is enough.
                    let is_first = said.replace(left).is_none();
                    if left <= 3 && !is_first {
                        self.tell_sides(pilots, reference, &left.to_string());
                    }
                }
            }
            Phase::Pause { until_ms } if *until_ms <= now_ms => {
                let begins_ms = now_ms + AGAIN_MS;
                one.turn += 1;
                one.phase = Phase::Countdown {
                    begins_ms,
                    said: None,
                };
                self.line_up(reference, pilots, None, now_ms);
            }
            Phase::Playing => {
                let steps = one.fight.tick(now_ms);
                self.follow(reference, steps, pilots, now_ms);
            }
            _ => {}
        }
    }
}

/// What everybody did, and their new ratings, for the arena.
fn result_lines(one: &Match, shown: &str, ratings: &BTreeMap<String, i64>) -> Vec<String> {
    let has_kills = one.fight.needs().kills;
    let pilot = |(who, player): (At, &Player)| {
        let seat = one.fight.seat(who);
        let mut line = player.name.clone();
        if has_kills {
            line.push_str(&format!(" {}-{}", seat.kills, seat.deaths));
        }
        if let Some(rating) = ratings.get(&key(&player.name)) {
            line.push_str(&format!(" ({rating})"));
        }
        (who.0, line)
    };
    let all: Vec<(usize, String)> = one.all_seats().map(pilot).collect();
    // Teams have lines of their own, and single pilots share one.
    let is_single = one.players.iter().all(|side| side.len() == 1);
    let what = if has_kills {
        "kills-deaths (rating)"
    } else {
        "new ratings"
    };
    let rows = all.chunk_by(|a, b| is_single || a.0 == b.0);
    let lines = rows.flat_map(|row| row.chunks(5));
    lines
        .map(|part| {
            let names: Vec<&str> = part.iter().map(|(_, line)| line.as_str()).collect();
            format!("{shown} {what}: {}", names.join(", "))
        })
        .collect()
}
