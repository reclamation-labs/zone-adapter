// SPDX-License-Identifier: MIT

//! A pilot of a zone, played by a program: signs in, knows who is there, talks
//! and gives commands. No socket and no clock in here either.
//!
//! The layout of the messages is that of nullspace, see NOTICE.

use std::collections::BTreeMap;

use crate::checksum::{self, Map};
use crate::link::{Link, LinkState, half, word};

/// The number for watching instead of flying. Ships are 0 to 7.
pub const WATCHING: u8 = 8;
/// Longest line of chat that every client shows.
pub const MAX_LINE: usize = 240;

/// Who to sign in as, and where to go.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub name: String,
    pub password: String,
    /// Empty for the public one.
    pub arena: String,
    /// Make the name if the zone does not know it.
    pub create: bool,
    /// Watching, for a bot.
    pub ship: u8,
    /// Say that this client can be put somewhere by `*warpto`. Some servers
    /// only do it to clients that say so.
    pub can_warp: bool,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the login of {}", self.name)
    }
}

/// Longest password that the game can send, with that of the staff in it.
pub const MAX_PASSWORD: usize = 31;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pilot {
    pub name: String,
    pub ship: u8,
    pub team: u16,
}

/// How somebody was addressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// From the zone to everybody.
    Arena,
    Public,
    Team,
    OtherTeam,
    Private,
    /// From somebody who is not in this arena.
    Remote,
    Channel,
    Warning,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneEvent {
    /// The bot is in its arena, and the list of pilots is complete.
    Entered,
    /// The zone does not let the bot in. Trying again will not help.
    Refused(String),
    Came(u16),
    /// With everything that was known.
    Left(u16, Pilot),
    /// Somebody has another ship or team than before.
    Changed {
        id: u16,
        before: Pilot,
    },
    Died {
        killer: u16,
        killed: u16,
    },
    /// A team scored with the ball.
    Goal {
        team: u16,
    },
    Chat {
        from: u16,
        kind: Said,
        text: String,
    },
    /// A ship told where it is. Such messages may get lost, and the zone sends
    /// those of ships that are near to what the bot looks at.
    Moved {
        id: u16,
        at: Spot,
    },
    /// Somebody goes on another ship of their team.
    Attached {
        id: u16,
        to: u16,
    },
    /// The zone put this ship somewhere, in tiles.
    Warped(u16, u16),
    /// The connection is over.
    Lost(String),
}

/// Where a ship is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// In tiles.
    pub x: u16,
    pub y: u16,
    /// In a safe zone, as the client of the pilot says.
    pub is_safe: bool,
}

impl Spot {
    /// The bit for a safe zone, among those for cloak and the like.
    const SAFE: u8 = 1 << 5;
    /// Ships tell their place in pixels.
    const TILE: u16 = 16;

    /// Nothing for a ship that waits for its return: it is nowhere.
    fn read(x: u16, y: u16, flags: u8) -> Option<Self> {
        (x != u16::MAX || y != u16::MAX).then_some(Self {
            x: x / Self::TILE,
            y: y / Self::TILE,
            is_safe: flags & Self::SAFE != 0,
        })
    }
}

pub struct Zone {
    link: Link,
    login: Login,
    said_password: bool,
    is_over: bool,
    is_in: bool,
    pub me: Option<u16>,
    pilots: BTreeMap<u16, Pilot>,
    settings: Vec<u8>,
    map: Option<Map>,
    key: u32,
}

impl Zone {
    pub fn connect(login: Login, random: u32, now_ms: u64) -> Self {
        Self {
            link: Link::connect(random, now_ms),
            login,
            said_password: false,
            is_over: false,
            is_in: false,
            me: None,
            pilots: BTreeMap::new(),
            settings: Vec::new(),
            map: None,
            key: 0,
        }
    }

    pub fn pilots(&self) -> &BTreeMap<u16, Pilot> {
        &self.pilots
    }

    pub fn pilot(&self, id: u16) -> Option<&Pilot> {
        self.pilots.get(&id)
    }

    /// Names mean the same in any case.
    pub fn find(&self, name: &str) -> Option<u16> {
        let is_it = |pilot: &Pilot| pilot.name.eq_ignore_ascii_case(name);
        self.pilots
            .iter()
            .find(|(_, p)| is_it(p))
            .map(|(id, _)| *id)
    }

    /// Whether the bot is in its arena with a complete list of pilots.
    pub fn is_in(&self) -> bool {
        self.is_in
    }

    /// Whether the map of the arena has come. It holds up everything after it.
    pub fn has_map(&self) -> bool {
        self.map.is_some()
    }

    /// See [`Link::given`].
    pub fn given(&self) -> u64 {
        self.link.given()
    }

    /// See [`Link::taken`].
    pub fn taken(&self) -> u64 {
        self.link.taken()
    }

    pub fn is_settled(&self) -> bool {
        self.link.is_settled()
    }

    // --- What the bot does ---

    pub fn say(&mut self, text: &str) {
        self.chat(2, 0, text);
    }

    /// Chat to one pilot. Never a command, whatever the text begins with: some
    /// of what we say repeats what a pilot typed, and the zone would obey us.
    pub fn tell(&mut self, to: u16, text: &str) {
        self.chat(5, to, &plain(text));
    }

    /// Chat to everybody on the frequency of this pilot, in one line.
    pub fn tell_side(&mut self, of: u16, text: &str) {
        self.chat(4, of, &plain(text));
    }

    /// A command of the staff about a pilot, such as `*setship 1`.
    pub fn order(&mut self, to: u16, command: &str) {
        self.chat(5, to, command);
    }

    /// Hear of every kill. subgame tells a bot that watches about none,
    /// unless staff asks for it.
    pub fn follow_kills(&mut self) {
        if self.link.was_asked() {
            self.say("*relkills 1");
        }
    }

    /// Out of the ship, and free to come back.
    pub fn send_to_watch(&mut self, id: u16) {
        if self.link.was_asked() {
            // subgame has no ship 9. `*spec` locks and unlocks in turns, and
            // locking takes the ship. Twice ends outside, whatever the lock was.
            self.order(id, "*spec");
            self.order(id, "*spec");
        } else {
            self.order(id, "*setship 9");
        }
    }

    /// A line in green for everybody in the arena.
    pub fn announce(&mut self, text: &str) {
        // Some servers take a bar for the beginning of another command.
        self.say(&format!("*arena {}", text.replace('|', "\u{a6}")));
    }

    fn chat(&mut self, kind: u8, to: u16, text: &str) {
        let mut message = vec![0x06, kind, 0];
        message.extend(to.to_le_bytes());
        // A line that is too long, or has a line feed, could end as a second one.
        message.extend(to_bytes(text).into_iter().take(MAX_LINE));
        message.push(0);
        self.link.send(&message);
    }

    /// Fly as this ship, or watch.
    pub fn take_ship(&mut self, ship: u8) {
        self.link.send(&[0x18, ship]);
    }

    pub fn take_team(&mut self, team: u16) {
        let [low, high] = team.to_le_bytes();
        self.link.send(&[0x0F, low, high]);
    }

    /// Say that somebody shot this ship. Clients of the game decide that
    /// themselves; this is for tests, where programs fly.
    pub fn die(&mut self, killer: u16) {
        let mut message = vec![0x05];
        message.extend(killer.to_le_bytes());
        message.extend(10_u16.to_le_bytes());
        self.link.send(&message);
    }

    /// Tell the zone where this ship is. For a bot that watches it is where it
    /// looks, and the zone tells it of the ships around there.
    pub fn place(&mut self, at: Spot, now_ms: u64) {
        let Some(time) = self.link.their_time(now_ms) else {
            return;
        };
        let (x, y) = (at.x * Spot::TILE + 8, at.y * Spot::TILE + 8);
        let mut message = vec![0x03, 0];
        message.extend(time.to_le_bytes());
        message.extend([0; 2]);
        message.extend(y.to_le_bytes());
        message.extend([0, if at.is_safe { Spot::SAFE } else { 0 }]);
        message.extend(x.to_le_bytes());
        // No speed, no bounty, some energy and no weapon.
        message.extend([0, 0, 0, 0, 0xE8, 0x03, 0, 0]);
        message[10] = message.iter().fold(0, |sum, byte| sum ^ byte);
        self.link.send_once(&message);
    }

    /// Look over the shoulder of this pilot: the zone then tells where they are.
    pub fn watch(&mut self, id: u16) {
        let [low, high] = id.to_le_bytes();
        self.link.send(&[0x08, low, high]);
    }

    /// Go on the ship of a teammate. For tests, like [`Self::die`].
    pub fn attach(&mut self, to: u16) {
        let [low, high] = to.to_le_bytes();
        self.link.send(&[0x10, low, high]);
    }

    pub fn leave(&mut self) {
        self.link.close();
        self.is_over = true;
    }

    // --- The connection ---

    pub fn poll(&mut self) -> Option<Vec<u8>> {
        self.link.poll()
    }

    pub fn tick(&mut self, now_ms: u64) -> Vec<ZoneEvent> {
        self.link.tick(now_ms);
        self.check()
    }

    pub fn receive(&mut self, datagram: &[u8], now_ms: u64) -> Vec<ZoneEvent> {
        let messages = self.link.receive(datagram, now_ms);
        if self.link.state() == LinkState::Open && !self.said_password {
            self.said_password = true;
            self.password(false);
        }
        let mut events = Vec::new();
        for message in messages {
            if !self.is_over {
                self.take(&message, &mut events);
            }
        }
        events.extend(self.check());
        self.link.tick(now_ms);
        events
    }

    fn check(&mut self) -> Vec<ZoneEvent> {
        let why = match self.link.state() {
            LinkState::Closed => "the zone closed the connection",
            LinkState::Silent => "the zone does not answer",
            LinkState::Opening | LinkState::Open => return Vec::new(),
        };
        if self.is_over {
            return Vec::new();
        }
        self.is_over = true;
        vec![ZoneEvent::Lost(why.to_string())]
    }

    fn password(&mut self, is_new: bool) {
        let mut message = vec![0x09, u8::from(is_new)];
        message.extend(padded::<32>(&self.login.name));
        message.extend(padded::<32>(&self.login.password));
        // Real clients send a number of the computer here. This one is made of
        // the name, so it says nothing about the computer.
        let machine = self.login.name.bytes().fold(0x811C_9DC5_u32, |sum, byte| {
            (sum ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(0x0100_0193)
        });
        message.extend(machine.to_le_bytes());
        message.push(4); // a connection that is not a modem
        message.extend([0; 4]); // time zone, and nothing
        message.extend(134_u16.to_le_bytes()); // the version of the client
        message.extend(444_u16.to_le_bytes());
        message.extend((u16::from(self.login.can_warp) << 2).to_le_bytes());
        message.extend(555_u32.to_le_bytes());
        message.extend([0; 16]);
        self.link.send(&message);
    }

    fn enter(&mut self) {
        let mut message = vec![0x01, self.login.ship];
        message.extend(0_u16.to_le_bytes()); // no voices
        message.extend(1920_u16.to_le_bytes());
        message.extend(1080_u16.to_le_bytes());
        let which: u16 = if self.login.arena.is_empty() {
            0xFFFF
        } else {
            0xFFFD
        };
        message.extend(which.to_le_bytes());
        message.extend(padded::<16>(&self.login.arena));
        self.link.send(&message);
    }

    fn take(&mut self, data: &[u8], events: &mut Vec<ZoneEvent>) {
        // Anything that is too short is not a message we know, and is skipped.
        let _ = self.read(data, events);
    }

    fn read(&mut self, data: &[u8], events: &mut Vec<ZoneEvent>) -> Option<()> {
        match data[0] {
            0x01 => {
                self.me = Some(half(data, 1)?);
                self.pilots.clear();
                self.is_in = false;
                self.key = 0;
            }
            0x02 if !self.is_in => {
                self.is_in = true;
                events.push(ZoneEvent::Entered);
            }
            0x03 => {
                // One message may bring several pilots.
                for pilot in data.as_chunks::<64>().0.iter().filter(|p| p[0] == 0x03) {
                    let id = half(pilot, 51)?;
                    let new = Pilot {
                        ship: pilot[1],
                        name: name_from(&pilot[3..23]),
                        team: half(pilot, 53)?,
                    };
                    if let Some(old) = self.pilots.insert(id, new)
                        && self.is_in
                    {
                        events.push(ZoneEvent::Left(id, old));
                    }
                    if self.is_in {
                        events.push(ZoneEvent::Came(id));
                    }
                }
            }
            0x04 => {
                let id = half(data, 1)?;
                if let Some(pilot) = self.pilots.remove(&id) {
                    events.push(ZoneEvent::Left(id, pilot));
                }
            }
            0x05 => {
                let at = Spot::read(half(data, 4)?, half(data, 15)?, *data.get(13)?)?;
                let id = half(data, 8)?;
                events.push(ZoneEvent::Moved { id, at });
            }
            0x28 => {
                let at = Spot::read(half(data, 4)?, half(data, 12)?, *data.get(9)?)?;
                let id = u16::from(data[8]);
                events.push(ZoneEvent::Moved { id, at });
            }
            0x0E => events.push(ZoneEvent::Attached {
                id: half(data, 1)?,
                to: half(data, 3)?,
            }),
            0x06 => events.push(ZoneEvent::Died {
                killer: half(data, 2)?,
                killed: half(data, 4)?,
            }),
            0x07 => {
                let kind = match data.get(1)? {
                    0 => Said::Arena,
                    1 | 2 => Said::Public,
                    3 => Said::Team,
                    4 => Said::OtherTeam,
                    5 => Said::Private,
                    6 | 8 => Said::Warning,
                    7 => Said::Remote,
                    9 => Said::Channel,
                    _ => Said::Other,
                };
                events.push(ZoneEvent::Chat {
                    from: half(data, 3)?,
                    kind,
                    text: from_bytes(data.get(5..)?),
                });
            }
            0x0A => self.answer(data, events)?,
            0x0B => events.push(ZoneEvent::Goal {
                team: half(data, 1)?,
            }),
            0x0D => {
                let team = half(data, 3)?;
                self.change(half(data, 1)?, |p| p.team = team, events);
            }
            0x0F => self.settings = data.to_vec(),
            0x18 => {
                self.key = word(data, 13)?;
                self.prove();
            }
            0x1D => {
                let (ship, team) = (data[1..].first().copied()?, half(data, 4)?);
                let change = |p: &mut Pilot| (p.ship, p.team) = (ship, team);
                self.change(half(data, 2)?, change, events);
            }
            0x29 => {
                self.map = None;
                self.link.send(&[0x0C, 0, 0]);
            }
            0x2A => {
                self.map = Map::unpack(data.get(17..)?);
                self.prove();
            }
            0x32 => events.push(ZoneEvent::Warped(half(data, 1)?, half(data, 3)?)),
            0x33 => {
                let why = from_bytes(data.get(1..)?);
                events.push(ZoneEvent::Refused(why));
                self.is_over = true;
            }
            _ => {}
        }
        Some(())
    }

    fn change(&mut self, id: u16, change: impl FnOnce(&mut Pilot), events: &mut Vec<ZoneEvent>) {
        if let Some(pilot) = self.pilots.get_mut(&id) {
            let before = pilot.clone();
            change(pilot);
            if *pilot != before {
                events.push(ZoneEvent::Changed { id, before });
            }
        }
    }

    /// The answer to the password.
    fn answer(&mut self, data: &[u8], events: &mut Vec<ZoneEvent>) -> Option<()> {
        let why = match *data.get(1)? {
            // 6 lets in to watch, 13 without a list of names. Enough for a bot.
            0 | 6 | 13 => {
                self.enter();
                return Some(());
            }
            1 if self.login.create => {
                self.login.create = false;
                self.password(true);
                return Some(());
            }
            // This passes. Everything below does not.
            3 | 10 | 14 => {
                events.push(ZoneEvent::Lost("the zone is full or busy".to_string()));
                self.is_over = true;
                return Some(());
            }
            1 => "the zone does not know the name of the bot",
            2 => "the password is wrong",
            4 => "the bot is locked out of the zone",
            5 | 9 | 16 => "the bot needs permission to enter the zone",
            7 | 8 | 15 => "the zone has a rule that keeps the bot out",
            11 | 12 => "the zone does not allow the name of the bot",
            20 => "only staff may enter the zone",
            _ => "the zone does not let the bot in",
        };
        events.push(ZoneEvent::Refused(why.to_string()));
        self.is_over = true;
        Some(())
    }

    /// Answer the question for checksums, once everything for it is there.
    fn prove(&mut self) {
        let Some(map) = self.map.as_ref().filter(|_| self.key != 0) else {
            return;
        };
        let mut message = vec![0x1A];
        message.extend(0_u32.to_le_bytes());
        message.extend(checksum::settings(self.key, &self.settings).to_le_bytes());
        message.extend(checksum::program(self.key).to_le_bytes());
        message.extend(map.checksum(self.key).to_le_bytes());
        message.extend([0; 23]);
        self.key = 0;
        self.link.send(&message);
    }
}

/// A line that the zone takes for chat and nothing else.
fn plain(text: &str) -> String {
    let is_plain = text.starts_with(|c: char| c.is_ascii_alphanumeric());
    let mark = if is_plain { "" } else { "- " };
    format!("{mark}{text}")
}

fn padded<const N: usize>(text: &str) -> [u8; N] {
    let mut bytes = [0; N];
    // The last one stays zero.
    for (to, from) in bytes[..N - 1].iter_mut().zip(to_bytes(text)) {
        *to = from;
    }
    bytes
}

/// The game knows one byte for each letter.
fn to_bytes(text: &str) -> Vec<u8> {
    let letter = |c: char| match u32::from(c) {
        code @ (32..=126 | 160..=255) => code as u8,
        _ => b'?',
    };
    text.chars().map(letter).collect()
}

/// Up to the first zero, without control characters.
fn from_bytes(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let text: String = bytes[..end].iter().map(|&b| char::from(b)).collect();
    text.trim_end().replace(char::is_control, "")
}

/// Different names stay different. Only the spaces behind a name are not part
/// of it, and control characters are written out.
fn name_from(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut name = String::new();
    for &byte in without_spaces(&bytes[..end]) {
        match char::from(byte) {
            sign if sign.is_control() => name.push_str(&format!("\\x{byte:02X}")),
            sign => name.push(sign),
        }
    }
    name
}

fn without_spaces(name: &[u8]) -> &[u8] {
    let end = name.iter().rposition(|b| *b != b' ').map_or(0, |at| at + 1);
    &name[..end]
}
