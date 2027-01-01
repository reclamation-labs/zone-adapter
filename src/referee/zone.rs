// SPDX-License-Identifier: MIT

//! What happens in the zone: who comes, leaves, is shot or changes ships.

use super::*;

/// How often somebody can come back in one match. Each time the others may
/// have to wait for a countdown again.
pub(super) const MOST_RETURNS: u32 = 3;
/// Who just came is still loading the arena, and zones send them to watch
/// until they have it.
const LOADING_MS: u64 = 5_000;
/// Between two lines about the same pilot coming and going.
const QUIET_MS: u64 = 10_000;

/// Whether the last line of a kind was long enough ago. Then this is the last.
fn is_time(last_ms: &mut Option<u64>, now_ms: u64) -> bool {
    let is_time = last_ms.is_none_or(|at| at + QUIET_MS <= now_ms);
    if is_time {
        *last_ms = Some(now_ms);
    }
    is_time
}

impl Referee {
    /// The bot is in its arena and ready.
    pub fn zone_ready(&mut self, pilots: &Pilots) -> Vec<Do> {
        if !std::mem::replace(&mut self.is_open, true) {
            self.send_strays_home(pilots);
            let line = self.open_line();
            self.announce(line);
        }
        self.done()
    }

    /// The bot is out of the zone. It cannot see who shoots whom, so running
    /// matches are called off.
    pub fn zone_lost(&mut self) -> Vec<Do> {
        self.is_open = false;
        self.end_everything(&Pilots::new());
        self.done()
    }

    /// The program stops. Nobody stays behind in a base.
    pub fn close(&mut self, pilots: &Pilots) -> Vec<Do> {
        self.send_strays_home(pilots);
        if !self.without_result().is_empty() {
            self.announce("The bot is leaving. Matches are called off, and no rating changes.");
        }
        self.end_everything(pilots);
        self.done()
    }

    fn end_everything(&mut self, pilots: &Pilots) {
        for name in self.queued.clone().into_keys() {
            self.leave_queue(&name);
        }
        for reference in self.without_result() {
            self.dismiss(&reference, pilots, "");
        }
    }

    pub(super) fn leave_queue(&mut self, name: &str) {
        self.queued.remove(name);
        self.ask(json!({ "do": "leave", "player": name }), Asked::Quiet);
    }

    pub fn zone_said(&mut self, event: &ZoneEvent, pilots: &Pilots, now_ms: u64) -> Vec<Do> {
        match event {
            ZoneEvent::Chat { from, kind, text } => {
                let is_for_us = matches!(kind, Said::Public | Said::Private | Said::Team);
                if is_for_us
                    && let Some(pilot) = pilots.get(from)
                    && let Some(command) = text.trim().strip_prefix('!')
                {
                    self.command(&pilot.name.clone(), command, pilots, now_ms);
                }
            }
            ZoneEvent::Left(_, pilot) => self.left(&pilot.name, pilots, now_ms),
            ZoneEvent::Came(id) => {
                if let Some(pilot) = pilots.get(id) {
                    self.welcome(&pilot.name, pilots, now_ms);
                    self.came(&pilot.name, now_ms);
                    self.is_back(&pilot.name.clone(), pilots, now_ms);
                }
            }
            ZoneEvent::Changed { id, .. } => {
                if let Some(pilot) = pilots.get(id).cloned() {
                    self.changed(*id, &pilot, pilots, now_ms);
                }
            }
            ZoneEvent::Died { killer, killed } => {
                if let Some(killed) = pilots.get(killed) {
                    let killer = pilots.get(killer).map(|p| p.name.clone());
                    self.died(&killed.name.clone(), killer.as_deref(), pilots, now_ms);
                }
            }
            ZoneEvent::Moved { id, at } => {
                if let Some(pilot) = pilots.get(id) {
                    self.moved(&pilot.name, *at, pilots, now_ms);
                }
            }
            ZoneEvent::Attached { id, to } => {
                if let (Some(pilot), Some(friend)) = (pilots.get(id), pilots.get(to)) {
                    self.attached(&pilot.name, &friend.name, now_ms);
                }
            }
            ZoneEvent::Goal { team } => self.goal(*team, pilots, now_ms),
            // A new list of everybody. Whoever is in it is there.
            ZoneEvent::Entered => {
                for pilot in pilots.values() {
                    self.is_back(&pilot.name, pilots, now_ms);
                }
            }
            ZoneEvent::Warped(..) | ZoneEvent::Refused(_) | ZoneEvent::Lost(_) => {}
        }
        self.done()
    }

    /// Once in an hour for each pilot, if the zone wants it.
    fn welcome(&mut self, name: &str, pilots: &Pilots, now_ms: u64) {
        const AGAIN_MS: u64 = 3_600_000;
        let Some(line) = self.settings.texts.welcome.clone() else {
            return;
        };
        self.welcomed.retain(|_, at| *at + AGAIN_MS > now_ms);
        if self.welcomed.insert(key(name), now_ms).is_none() {
            self.reply(pilots, name, line);
        }
    }

    fn came(&mut self, name: &str, now_ms: u64) {
        for one in self.matches.values_mut() {
            if let Some((side, seat)) = one.seat_of(name) {
                one.players[side][seat].came_ms = Some(now_ms);
            }
        }
    }

    pub(super) fn left(&mut self, name: &str, pilots: &Pilots, now_ms: u64) {
        // The same name may be there twice for a moment, when somebody comes
        // back faster than the zone notices that they were gone.
        if find(pilots, name).is_some() {
            return;
        }
        if self.queued.contains_key(&key(name)) {
            self.leave_queue(&key(name));
        }
        let Some(reference) = self.match_of(name) else {
            return;
        };
        let phase = self.matches[&reference].phase.clone();
        if matches!(phase, Phase::Asking { .. }) {
            self.respond(&reference, name, "disconnected");
        } else {
            self.missing(&reference, name, pilots, now_ms);
        }
    }

    pub(super) fn is_staff(&self, name: &str) -> bool {
        self.settings.staff.iter().any(|one| same(one, name))
    }

    pub(super) fn match_of(&self, name: &str) -> Option<String> {
        let one = self.matches.values().find(|m| m.seat_of(name).is_some())?;
        Some(one.reference.clone())
    }

    pub(super) fn missing(&mut self, reference: &str, name: &str, pilots: &Pilots, now_ms: u64) {
        let wait = seconds(self.settings.missing_ms);
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let Some((side, seat)) = one.seat_of(name) else {
            return;
        };
        // Who is out for good may go, and the match goes on without them.
        let state = one.fight.seat((side, seat));
        let is_on = one.fight.is_on();
        let is_done = is_on && state.lives == 0 && one.fight.needs().returns;
        let is_gone = state.is_gone;
        let is_playing = one.is_playing() && !is_done;
        let player = &mut one.players[side][seat];
        let is_known = player.missing_since.is_some() || is_gone;
        if !is_playing || is_known {
            return;
        }
        // Leaving must not save a life. One lost connection is forgiven, and
        // whoever was shot and is not back yet lost that life already. Who got
        // no ship from the zone had nothing to save.
        let is_dropped = is_on && find(pilots, name).is_none();
        player.drops += u32::from(is_dropped);
        let is_idle = player.idle_ms.take().is_some();
        let is_free = is_dropped && player.drops == 1 || player.respawn_ms.is_some() || is_idle;
        let steps = if is_free {
            Vec::new()
        } else {
            one.fight.fled((side, seat), now_ms)
        };
        let is_death = !steps.is_empty();
        self.follow(reference, steps, pilots, now_ms);
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let is_out = is_death && one.fight.seat((side, seat)).lives == 0;
        if is_out || !one.is_playing() {
            return;
        }
        one.fight.missing((side, seat), true, now_ms);
        let player = &mut one.players[side][seat];
        player.missing_since = Some(now_ms);
        player.respawn_ms = None;
        if find(pilots, name).is_some() && is_time(&mut player.left_ms, now_ms) {
            let why = if is_death { " That was a death." } else { "" };
            let line = format!(
                "You left your match.{why} Come back and type !back within {wait} seconds."
            );
            self.tell(pilots, name, line);
        }
    }

    /// The arena hears who is missing and who is back, and not more often than
    /// it wants to. What it hears is how it is now.
    pub(super) fn report_missing(&mut self, reference: &str, now_ms: u64) {
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let mut lines = Vec::new();
        for (side, players) in one.players.iter_mut().enumerate() {
            for (seat, player) in players.iter_mut().enumerate() {
                let is_missing = player.missing_since.is_some();
                let is_gone = one.fight.seat((side, seat)).is_gone;
                let is_news = !is_gone && is_missing != player.said_missing;
                if !is_news || !is_time(&mut player.said_ms, now_ms) {
                    continue;
                }
                player.said_missing = is_missing;
                let what = if is_missing { "missing" } else { "back" };
                lines.push(format!("{} is {what}.", player.name));
            }
        }
        for line in lines {
            self.report_on(reference, &line);
        }
    }

    /// Out means out: who is not in the round, or gone for good, does not fly
    /// in there.
    pub(super) fn keep_out(&mut self, reference: &str, pilots: &Pilots, now_ms: u64) {
        let Some(one) = self.matches.get_mut(reference) else {
            return;
        };
        let teams = &self.settings.fields[&one.slot].teams;
        for (side, players) in one.players.iter_mut().enumerate() {
            for (seat, player) in players.iter_mut().enumerate() {
                let Some(id) = find(pilots, &player.name) else {
                    continue;
                };
                let pilot = &pilots[&id];
                let is_out = if one.fight.seat((side, seat)).is_gone {
                    pilot.team == teams[side]
                } else {
                    player.is_benched && player.missing_since.is_none()
                };
                if is_out && pilot.ship != WATCHING && player.may_watch(now_ms) {
                    self.out.push(Do::Watch(id));
                }
            }
        }
    }

    /// Back in the arena, or in a ship again: in from the next round.
    pub(super) fn is_back(&mut self, name: &str, pilots: &Pilots, now_ms: u64) {
        let Some(reference) = self.match_of(name) else {
            return;
        };
        let Some(one) = self.matches.get_mut(&reference) else {
            return;
        };
        let Some((side, seat)) = one.seat_of(name) else {
            return;
        };
        let needs = one.fight.needs();
        let is_round_on = one.fight.is_on();
        let player = &mut one.players[side][seat];
        let Some(since) = player.missing_since else {
            return;
        };
        if player.returns >= MOST_RETURNS {
            // That was once too often. In this moment their time is over.
            player.away_ms = self.settings.missing_ms;
            return;
        }
        player.missing_since = None;
        player.returns += 1;
        // It adds up, or somebody could hold up a match for ever.
        player.away_ms += now_ms.saturating_sub(since);
        if !needs.returns {
            // Until the round ends they are out, or it would have no end.
            one.fight.sit_out((side, seat));
        }
        one.fight.missing((side, seat), false, now_ms);
        let goes_on = is_round_on && (needs.returns || needs.waits);
        player.is_benched = is_round_on && !goes_on;
        if let Some(id) = find(pilots, name)
            && is_time(&mut player.welcome_ms, now_ms)
        {
            let line = if is_round_on && needs.returns {
                "Welcome back. Play on."
            } else {
                "Welcome back. You are in from the next round."
            };
            self.out.push(Do::Tell(id, line.to_string()));
        }
        // The others are in their corners already.
        if goes_on || matches!(one.phase, Phase::Countdown { .. }) {
            if player.may_order(now_ms) {
                self.line_up(&reference, pilots, Some(name), now_ms);
            } else {
                player.respawn_ms = Some(now_ms + 2_000);
            }
        }
        self.keep_out(&reference, pilots, now_ms);
    }

    pub(super) fn changed(&mut self, id: u16, pilot: &Pilot, pilots: &Pilots, now_ms: u64) {
        let Some(reference) = self.match_of(&pilot.name) else {
            return;
        };
        let one = &self.matches[&reference];
        let Some((side, seat)) = one.seat_of(&pilot.name) else {
            return;
        };
        if !one.is_playing() {
            return;
        }
        let team = self.settings.fields[&one.slot].teams[side];
        if one.fight.seat((side, seat)).is_gone {
            self.keep_out(&reference, pilots, now_ms);
            return;
        }
        let is_benched = one.players[side][seat].is_benched;
        let is_missing = one.players[side][seat].missing_since.is_some();
        if pilot.ship == WATCHING {
            if !one.fight.needs().ships {
                return;
            }
            // If it was the zone or our own order, they get their ship again
            // with those who are astray.
            let player = &one.players[side][seat];
            let is_loading = player.came_ms.is_some_and(|at| at + LOADING_MS > now_ms);
            let is_theirs = !is_loading && !player.is_sent_out(now_ms);
            if !is_benched && !is_missing && is_theirs {
                self.missing(&reference, &pilot.name, pilots, now_ms);
            }
            return;
        }
        if let Some(one) = self.matches.get_mut(&reference) {
            one.players[side][seat].idle_ms = None;
        }
        if is_missing {
            self.is_back(&pilot.name, pilots, now_ms);
            return;
        }
        if is_benched {
            self.keep_out(&reference, pilots, now_ms);
            return;
        }
        let Some(one) = self.matches.get_mut(&reference) else {
            return;
        };
        let mode = &self.settings.modes[one.mode];
        let wrong = mode.ship.filter(|ship| pilot.ship != ship - 1);
        let player = &mut one.players[side][seat];
        if wrong.is_none() {
            player.ship = pilot.ship;
        }
        if (wrong.is_some() || pilot.team != team) && player.may_order(now_ms) {
            if let Some(ship) = wrong {
                self.out.push(Do::Order(id, format!("*setship {ship}")));
            }
            if pilot.team != team {
                self.out.push(Do::Order(id, format!("*setfreq {team}")));
            }
        }
    }

    pub(super) fn died(
        &mut self,
        killed: &str,
        killer: Option<&str>,
        pilots: &Pilots,
        now_ms: u64,
    ) {
        let Some(reference) = self.match_of(killed) else {
            return;
        };
        let Some(one) = self.matches.get_mut(&reference) else {
            return;
        };
        let Some(seat) = one.seat_of(killed) else {
            return;
        };
        let killer = killer.and_then(|k| one.seat_of(k));
        if one.is_waiting(seat) {
            // Shot where they wait, and the zone puts them elsewhere.
            one.players[seat.0][seat.1].respawn_ms = Some(now_ms + self.settings.respawn_ms);
            return;
        }
        // Who waits is in a ship as well. What they shot before they died
        // counts, and from their place to wait nothing does.
        let is_from_outside = killer.is_some_and(|by| {
            by.0 != seat.0 && one.is_waiting(by) && one.players[by.0][by.1].respawn_ms.is_none()
        });
        if is_from_outside {
            one.players[seat.0][seat.1].respawn_ms = Some(now_ms + self.settings.respawn_ms);
            return;
        }
        let steps = one.fight.died(seat, killer, now_ms);
        self.follow(&reference, steps, pilots, now_ms);
    }

    pub(super) fn goal(&mut self, team: u16, pilots: &Pilots, now_ms: u64) {
        let found = self.matches.values().find_map(|one| {
            let teams = &self.settings.fields[&one.slot].teams;
            let side = teams[..one.players.len()].iter().position(|t| *t == team)?;
            one.is_playing().then(|| (one.reference.clone(), side))
        });
        if let Some((reference, side)) = found
            && let Some(one) = self.matches.get_mut(&reference)
        {
            let steps = one.fight.goal(side, now_ms);
            self.follow(&reference, steps, pilots, now_ms);
        }
    }
}
