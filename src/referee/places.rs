// SPDX-License-Identifier: MIT

//! Where pilots start, wait and are. Zones tell a bot of the ships around the
//! place that it looks at, and now and then of others. So it looks at one
//! pilot after the other while a match needs to know.

use super::*;
use crate::settings::{Tile, near};
use crate::zone::Spot;

/// Between two looks.
const LOOK_MS: u64 = 250;
/// Where somebody was so long ago says nothing about now.
const STALE_MS: u64 = 5_000;
/// A zone that tells nothing for so long is not going to.
const DEAF_MS: u64 = 15_000;

impl Match {
    pub(super) fn base<'a>(&self, field: &'a Field) -> &'a Base {
        &field.bases[(self.base + self.turn) % field.bases.len()]
    }

    /// The base by its name, if the field has several.
    pub(super) fn base_name(&self, field: &Field, ahead: usize) -> Option<String> {
        let count = field.bases.len();
        let at = (self.base + self.turn + ahead) % count;
        (count > 1).then(|| field.bases[at].name.clone())
    }

    /// Sides change ends after each round. When all bases were played they do
    /// so once more, or an even number of them would always have the same ends.
    fn end_of(&self, side: usize, field: &Field) -> usize {
        let count = field.bases.len();
        let turn = if self.fight.needs().swaps {
            self.turn / count + self.turn % count
        } else {
            0
        };
        (side + turn) % self.players.len()
    }

    /// Where this pilot belongs at the moment.
    pub(super) fn corner(&self, field: &Field, (side, seat): At) -> Tile {
        let base = self.base(field);
        let end = self.end_of(side, field);
        match &base.waits {
            Some(waits) if self.is_waiting((side, seat)) => waits[end],
            _ => base.spawns[end],
        }
    }

    /// Out of the round, and in a ship.
    pub(super) fn is_waiting(&self, who: At) -> bool {
        self.fight.needs().waits && self.fight.is_on() && self.fight.seat(who).lives == 0
    }

    fn needs_places(&self) -> bool {
        let needs = self.fight.needs();
        self.phase == Phase::Playing && (needs.safe || needs.reach.is_some())
    }
}

impl Referee {
    pub(super) fn moved(&mut self, name: &str, at: Spot, pilots: &Pilots, now_ms: u64) {
        let Some(reference) = self.match_of(name) else {
            return;
        };
        let Some(one) = self.matches.get_mut(&reference) else {
            return;
        };
        let Some(who) = one.seat_of(name).filter(|_| one.needs_places()) else {
            return;
        };
        one.has_places = true;
        if !one.fight.seat(who).is_flying() {
            return;
        }
        let needs = one.fight.needs();
        let field = &self.settings.fields[&one.slot];
        let base = one.base(field);
        let own = one.end_of(who.0, field);
        let here = (at.x, at.y);
        let starts = base.spawns[..one.players.len()].iter().enumerate();
        let is_there = needs.reach.is_some_and(|tiles| {
            let mut others = starts.filter(|(end, _)| *end != own);
            others.any(|(_, start)| near(here, *start, tiles))
        });
        let player = &mut one.players[who.0][who.1];
        player.spot = Some(here);
        player.heard_ms = now_ms;
        // A round may begin in a safe zone, and the last one may have ended
        // where the other side starts now. So they have to come there.
        player.was_outside |= !at.is_safe;
        player.was_away |= !is_there;
        let (is_safe, has_come) = (
            at.is_safe && player.was_outside,
            is_there && player.was_away,
        );
        if needs.safe {
            one.fight.safe(who, is_safe, now_ms);
        }
        if has_come {
            let steps = one.fight.reached(who.0, now_ms);
            let shown = one.players[who.0][who.1].name.clone();
            if !steps.is_empty() {
                self.report_on(
                    &reference,
                    &format!("{shown} is at the start of the others!"),
                );
            }
            self.follow(&reference, steps, pilots, now_ms);
        }
    }

    /// Somebody is on the ship of a teammate. Who waited is back in.
    pub(super) fn attached(&mut self, name: &str, to: &str, now_ms: u64) {
        let Some(reference) = self.match_of(name) else {
            return;
        };
        let Some(one) = self.matches.get_mut(&reference) else {
            return;
        };
        let (Some(who), Some(friend)) = (one.seat_of(name), one.seat_of(to)) else {
            return;
        };
        if who.0 == friend.0 && one.fight.attached(who, friend, now_ms) {
            let player = &mut one.players[who.0][who.1];
            player.respawn_ms = None;
            (player.was_outside, player.was_away) = (true, false);
            player.heard_ms = now_ms;
            let line = format!("{} is back in the round.", player.name);
            self.report_on(&reference, &line);
        }
    }

    /// Look at the next pilot, and forget where somebody was long ago.
    pub(super) fn look_around(&mut self, pilots: &Pilots, now_ms: u64) {
        let open: Vec<String> = self
            .matches
            .values()
            .filter(|m| m.needs_places())
            .map(|m| m.reference.clone())
            .collect();
        for reference in &open {
            let Some(one) = self.matches.get_mut(reference) else {
                continue;
            };
            for (side, players) in one.players.iter().enumerate() {
                for (seat, player) in players.iter().enumerate() {
                    if player.heard_ms + STALE_MS <= now_ms {
                        one.fight.safe((side, seat), false, now_ms);
                    }
                }
            }
            let is_deaf = !one.has_places && one.began_ms.is_some_and(|at| at + DEAF_MS <= now_ms);
            if is_deaf && !std::mem::replace(&mut self.is_deaf, true) {
                eprintln!(
                    "zone-adapter: the zone does not say where ships are, so safe_is_out and reach_tiles do nothing"
                );
            }
        }
        if open.is_empty() || self.look_ms + LOOK_MS > now_ms {
            return;
        }
        self.look_ms = now_ms;
        self.looks = self.looks.wrapping_add(1);
        // Another match each time, and another pilot of it.
        let one = &self.matches[&open[self.looks % open.len()]];
        let flying: Vec<(u16, &Player)> = one
            .all_seats()
            .filter(|(who, _)| one.fight.seat(*who).is_flying())
            .filter_map(|(_, player)| Some((find(pilots, &player.name)?, player)))
            .collect();
        if flying.is_empty() {
            return;
        }
        let (id, player) = flying[self.looks / open.len() % flying.len()];
        let base = one.base(&self.settings.fields[&one.slot]);
        let (x, y) = player.spot.unwrap_or(base.spawns[0]);
        self.out.push(Do::Look { id, x, y });
    }
}
