// SPDX-License-Identifier: MIT

//! Friends who queue together. Nobody is in a group without having said so.

use super::*;

/// How long an invitation is open.
const OPEN_MS: u64 = 60_000;
/// The largest side that a ready mode of Match Engine has is 16.
const MOST: usize = 16;
/// Longer than any name in the game, so nobody can have the name of a group.
const PREFIX: &str = "a group of friends with ";

pub(super) struct Invitation {
    from: String,
    to: String,
    until_ms: u64,
}

impl Referee {
    /// The friends of this pilot, and themselves.
    pub(super) fn group_of(&self, name: &str) -> Vec<String> {
        let is_in = |group: &&Vec<String>| group.iter().any(|one| same(one, name));
        let found = self.groups.iter().find(is_in).cloned();
        found.unwrap_or_else(|| vec![name.to_string()])
    }

    /// The name of a group for the engine.
    pub(super) fn group_name(names: &[String]) -> String {
        match names {
            [one] => key(one),
            _ => format!("{PREFIX}{}", key(&names[0])),
        }
    }

    pub(super) fn invite(&mut self, name: &str, whom: &str, pilots: &Pilots, now_ms: u64) {
        let group = self.group_of(name);
        let Some(friend) = find(pilots, whom).map(|id| pilots[&id].name.clone()) else {
            let line = match &group[..] {
                _ if !whom.is_empty() => format!("{whom} is not here."),
                [_] => "You are in no group. !group Name invites somebody.".to_string(),
                all => format!("Your group: {}", all.join(", ")),
            };
            self.reply(pilots, name, line);
            return;
        };
        self.invitations.retain(|one| one.until_ms > now_ms);
        let is_same = |one: &Invitation| same(&one.from, name) && same(&one.to, &friend);
        let why = if group.iter().any(|one| same(one, &friend)) {
            format!("{friend} is in your group already.")
        } else if same(&friend, &self.settings.name) {
            "I do not play.".to_string()
        } else if group.len() >= MOST {
            "Your group is full.".to_string()
        } else if self.group_of(&friend).len() > 1 {
            format!("{friend} is in another group.")
        } else if self.invitations.iter().any(is_same) {
            format!("{friend} was asked already.")
        } else {
            self.invitations.push(Invitation {
                from: name.to_string(),
                to: friend.clone(),
                until_ms: now_ms + OPEN_MS,
            });
            let line = format!(
                "{name} wants to play on a side with you. !accept joins the group. Then each of you can queue all of you."
            );
            self.reply(pilots, &friend, line);
            format!("{friend} is asked. !ungroup ends the group.")
        };
        self.reply(pilots, name, why);
    }

    /// Yes to the newest invitation, or to that of this pilot.
    pub(super) fn join_group(&mut self, name: &str, whose: &str, pilots: &Pilots, now_ms: u64) {
        self.invitations.retain(|one| one.until_ms > now_ms);
        let is_it =
            |one: &Invitation| same(&one.to, name) && (whose.is_empty() || same(&one.from, whose));
        let Some(at) = self.invitations.iter().rposition(is_it) else {
            self.reply(pilots, name, "Nobody asked you in the last minute.");
            return;
        };
        let mut group = self.group_of(&self.invitations[at].from);
        let is_busy =
            |one: &String| self.queued.contains_key(&key(one)) || self.match_of(one).is_some();
        let why = if self.group_of(name).len() > 1 {
            "You are in a group. !ungroup leaves it."
        } else if group.len() >= MOST {
            "That group is full."
        } else if is_busy(&name.to_string()) || group.iter().any(is_busy) {
            "All of you have to be out of the queue and of matches first. Then !accept again."
        } else {
            self.invitations.remove(at);
            self.groups.retain(|one| !one.contains(&group[0]));
            group.push(name.to_string());
            let line = format!("You are a group: {}", group.join(", "));
            for one in &group {
                self.reply(pilots, one, line.clone());
            }
            self.groups.push(group);
            return;
        };
        self.reply(pilots, name, why);
    }

    pub(super) fn leave_group(&mut self, name: &str, pilots: &Pilots) {
        let group = self.group_of(name);
        if group.len() < 2 {
            self.reply(pilots, name, "You are in no group.");
            return;
        }
        // The engine has them as one, so all of them leave the queue.
        if self.queued.contains_key(&key(name)) {
            self.leave_queue(&key(name));
        }
        self.reply(pilots, name, "You are out of the group.");
        self.drop_from_group(name);
        for one in group.iter().filter(|one| !same(one, name)) {
            self.reply(pilots, one, format!("{name} left your group."));
        }
    }

    fn drop_from_group(&mut self, name: &str) {
        for group in &mut self.groups {
            group.retain(|one| !same(one, name));
        }
        self.groups.retain(|group| group.len() > 1);
    }

    /// Who has been away for a while is in no group any more.
    pub(super) fn tidy_groups(&mut self, pilots: &Pilots) {
        for name in self.groups.concat() {
            if find(pilots, &name).is_none() && self.match_of(&name).is_none() {
                self.drop_from_group(&name);
            }
        }
    }
}
