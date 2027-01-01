// SPDX-License-Identifier: MIT

//! What happens in the zone: who comes, leaves, is shot or changes ships.

use super::*;

impl Referee {
    /// The bot is in its arena and ready.
    pub fn zone_ready(&mut self, pilots: &Pilots) -> Vec<Do> {
        if !std::mem::replace(&mut self.is_open, true) {
            self.send_strays_home(pilots);
            let names: Vec<&str> = self
                .settings
                .modes
                .iter()
                .map(|m| m.names[0].as_str())
                .collect();
            let line = format!(
                "Matches are open: {}. Type !queue, or !help.",
                names.join(", ")
            );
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
        let is_playing = one.is_playing();
        let player = &mut one.players[side][seat];
        let is_known = player.missing_since.is_some() || one.fight.sides[side][seat].is_gone;
        if !is_playing || is_known {
            return;
        }
        player.missing_since = Some(now_ms);
        player.respawn_ms = None;
        let shown = player.name.clone();
        one.fight.missing((side, seat), true, now_ms);
        let line = format!("You left your match. Come back and type !back within {wait} seconds.");
        self.tell(pilots, name, line);
        self.report_on(reference, &format!("{shown} is missing."));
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
        let player = &mut one.players[side][seat];
        let Some(since) = player.missing_since.take() else {
            return;
        };
        // It adds up, or somebody could hold up a match for ever.
        player.away_ms += now_ms.saturating_sub(since);
        // Until the round ends they watch, or the round would have no end.
        one.fight.sides[side][seat].lives = 0;
        one.fight.missing((side, seat), false, now_ms);
        let shown = player.name.clone();
        let is_round_on = one.fight.is_on();
        player.is_benched = is_round_on;
        if let Some(id) = find(pilots, name) {
            if is_round_on && pilots[&id].ship != WATCHING {
                self.out.push(Do::Watch(id));
            }
            self.out.push(Do::Tell(
                id,
                "Welcome back. You are in from the next round.".to_string(),
            ));
        }
        self.report_on(&reference, &format!("{shown} is back."));
        // The others are in their corners already.
        let phase = self.matches.get(&reference).map(|m| &m.phase);
        if matches!(phase, Some(Phase::Countdown { .. })) {
            self.line_up(&reference, pilots, Some(name));
        }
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
        if one.fight.sides[side][seat].is_gone {
            // Who is gone cannot be shot for the match, so not in there.
            if pilot.ship != WATCHING && pilot.team == team {
                self.out.push(Do::Watch(id));
            }
            return;
        }
        let is_benched = one.players[side][seat].is_benched;
        let is_missing = one.players[side][seat].missing_since.is_some();
        if pilot.ship == WATCHING {
            if !is_benched && !is_missing {
                self.missing(&reference, &pilot.name, pilots, now_ms);
            }
            return;
        }
        if is_missing {
            self.is_back(&pilot.name, pilots, now_ms);
            return;
        }
        if is_benched {
            // Out means out, until the next round.
            self.out.push(Do::Watch(id));
            return;
        }
        let mode = &self.settings.modes[one.mode];
        match mode.ship {
            Some(ship) if pilot.ship != ship - 1 => {
                self.out.push(Do::Order(id, format!("*setship {ship}")));
            }
            _ => {
                if let Some(one) = self.matches.get_mut(&reference) {
                    one.players[side][seat].ship = pilot.ship;
                }
            }
        }
        if pilot.team != team {
            self.out.push(Do::Order(id, format!("*setfreq {team}")));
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
            let steps = one.fight.goal(side);
            self.follow(&reference, steps, pilots, now_ms);
        }
    }
}
