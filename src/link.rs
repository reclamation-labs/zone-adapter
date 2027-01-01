// SPDX-License-Identifier: MIT

//! The connection under the game: messages that arrive once and in order over
//! a network that loses, repeats and reorders.
//!
//! No socket and no clock in here. Give it what came and the time, and take
//! what to send. So the tests can lose any packet they like.
//!
//! Follows nullspace, see NOTICE.

use std::collections::{BTreeMap, VecDeque};

use crate::crypt::{Cipher, MAX_DATAGRAM};

/// Reliable messages on their way at one time.
const WINDOW: u32 = 64;
/// How far ahead of the next one a message may be.
const AHEAD: u32 = 512;
const RESEND_MS: u64 = 700;
const SYNC_MS: u64 = 5_000;
const FIRST_SYNC_MS: u64 = 500;
/// Nothing at all for so long, and the connection is gone.
const SILENCE_MS: u64 = 30_000;
/// Largest message out of pieces. Maps are the largest thing a zone sends.
const MAX_WHOLE: usize = 16 << 20;
/// Messages within messages. Two are usual.
const MAX_DEPTH: u32 = 4;
/// Messages that wait to be sent.
const MAX_WAITING: usize = 4_096;

mod core {
    pub const HELLO: u8 = 0x01;
    pub const KEY: u8 = 0x02;
    pub const RELIABLE: u8 = 0x03;
    pub const ACK: u8 = 0x04;
    pub const SYNC: u8 = 0x05;
    pub const SYNC_ANSWER: u8 = 0x06;
    pub const GOODBYE: u8 = 0x07;
    pub const PIECE: u8 = 0x08;
    pub const LAST_PIECE: u8 = 0x09;
    pub const STREAM: u8 = 0x0A;
    pub const STOP_STREAM: u8 = 0x0B;
    pub const STREAM_STOPPED: u8 = 0x0C;
    pub const GROUP: u8 = 0x0E;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Waiting for the key of the server.
    Opening,
    Open,
    /// The other end said goodbye.
    Closed,
    /// Nothing came for too long.
    Silent,
}

struct Flight {
    data: Vec<u8>,
    sent_ms: u64,
}

pub struct Link {
    state: LinkState,
    key: u32,
    cipher: Cipher,
    out: VecDeque<Vec<u8>>,
    waiting: VecDeque<Vec<u8>>,
    flying: BTreeMap<u32, Flight>,
    next_out: u32,
    given: u64,
    next_in: u32,
    early: BTreeMap<u32, Vec<u8>>,
    pieces: Vec<u8>,
    stream: Vec<u8>,
    is_too_large: bool,
    last_heard_ms: u64,
    last_sync_ms: u64,
    last_hello_ms: u64,
    was_asked: bool,
    /// How far the clock of the other end is ahead of ours.
    ahead: Option<u32>,
    sent: u32,
    received: u32,
}

impl Link {
    /// Begin a connection as a client. `random` need not be secret.
    pub fn connect(random: u32, now_ms: u64) -> Self {
        // Servers expect a key with the highest bit set, and answer without it.
        let mut link = Self::new(LinkState::Opening, random | 0x8000_0000, now_ms);
        link.hello(now_ms);
        link
    }

    /// The other end, for tests and tools: everything after the keys.
    pub fn accept(client_key: u32, now_ms: u64) -> Self {
        let key = client_key.wrapping_neg();
        let mut link = Self::new(LinkState::Open, key, now_ms);
        let mut answer = vec![0, core::KEY];
        answer.extend(key.to_le_bytes());
        link.out.push_back(answer);
        link.cipher = Cipher::with_key(key);
        link
    }

    fn new(state: LinkState, key: u32, now_ms: u64) -> Self {
        Self {
            state,
            key,
            cipher: Cipher::none(),
            out: VecDeque::new(),
            waiting: VecDeque::new(),
            flying: BTreeMap::new(),
            next_out: 0,
            given: 0,
            next_in: 0,
            early: BTreeMap::new(),
            pieces: Vec::new(),
            stream: Vec::new(),
            is_too_large: false,
            last_heard_ms: now_ms,
            last_sync_ms: now_ms,
            last_hello_ms: now_ms,
            was_asked: false,
            ahead: None,
            sent: 0,
            received: 0,
        }
    }

    pub fn state(&self) -> LinkState {
        self.state
    }

    /// How many messages were given to [`Self::send`]. A long one counts for
    /// each of its pieces.
    pub fn given(&self) -> u64 {
        self.given
    }

    /// How many of them the other end has taken for certain, one after the
    /// other. One that arrived before an earlier one still waits there.
    pub fn taken(&self) -> u64 {
        let first = self.flying.keys().next();
        let open = first.map_or(0, |first| self.next_out.wrapping_sub(*first));
        self.given - self.waiting.len() as u64 - u64::from(open)
    }

    /// Whether everything reliable has arrived at the other end.
    pub fn is_settled(&self) -> bool {
        self.flying.is_empty() && self.waiting.is_empty()
    }

    fn hello(&mut self, now_ms: u64) {
        let mut hello = vec![0, core::HELLO];
        hello.extend(self.key.to_le_bytes());
        hello.extend(1_u16.to_le_bytes());
        self.out.push_back(hello);
        self.last_hello_ms = now_ms;
    }

    /// Send a message that must arrive. Long ones go in pieces.
    pub fn send(&mut self, message: &[u8]) {
        const ROOM: usize = MAX_DATAGRAM - 6;
        if message.len() <= ROOM {
            self.queue(message.to_vec());
            return;
        }
        let count = message.len().div_ceil(ROOM - 2);
        for (at, part) in message.chunks(ROOM - 2).enumerate() {
            let kind = if at + 1 == count {
                core::LAST_PIECE
            } else {
                core::PIECE
            };
            let mut piece = vec![0, kind];
            piece.extend(part);
            self.queue(piece);
        }
    }

    /// Send a message that may get lost, such as a position.
    pub fn send_once(&mut self, message: &[u8]) {
        if self.state == LinkState::Open && message.len() <= MAX_DATAGRAM {
            self.push(message.to_vec());
        }
    }

    fn queue(&mut self, message: Vec<u8>) {
        // Nobody listens any more if so much waits.
        if self.waiting.len() >= MAX_WAITING {
            self.state = LinkState::Silent;
            return;
        }
        self.given += 1;
        self.waiting.push_back(message);
    }

    fn push(&mut self, mut datagram: Vec<u8>) {
        self.cipher.encrypt(&mut datagram);
        self.sent = self.sent.wrapping_add(1);
        self.out.push_back(datagram);
    }

    /// The next datagram to send, if there is one.
    pub fn poll(&mut self) -> Option<Vec<u8>> {
        self.out.pop_front()
    }

    /// Whether the server asked for the time before it gave its key, as subgame
    /// does and the newer servers do not.
    pub fn was_asked(&self) -> bool {
        self.was_asked
    }

    /// The time of the other end, once it said it.
    pub fn their_time(&self, now_ms: u64) -> Option<u32> {
        let ahead = self.ahead?;
        Some(game_time(now_ms).wrapping_add(ahead) & 0x7FFF_FFFF)
    }

    pub fn close(&mut self) {
        if self.state == LinkState::Open {
            self.push(vec![0, core::GOODBYE]);
        }
        self.state = LinkState::Closed;
    }

    /// Call it often, for example every 20 ms.
    pub fn tick(&mut self, now_ms: u64) {
        if now_ms.saturating_sub(self.last_heard_ms) >= SILENCE_MS
            && matches!(self.state, LinkState::Open | LinkState::Opening)
        {
            self.state = LinkState::Silent;
        }
        if self.state == LinkState::Opening && now_ms.saturating_sub(self.last_hello_ms) >= 1_500 {
            self.hello(now_ms);
        }
        if self.state != LinkState::Open {
            return;
        }
        let mut late = Vec::new();
        for (id, flight) in &mut self.flying {
            if now_ms.saturating_sub(flight.sent_ms) >= RESEND_MS {
                flight.sent_ms = now_ms;
                late.push(reliable(*id, &flight.data));
            }
        }
        while self.flying.len() < WINDOW as usize
            && let Some(data) = self.waiting.pop_front()
        {
            let id = self.next_out;
            self.next_out = id.wrapping_add(1);
            late.push(reliable(id, &data));
            self.flying.insert(
                id,
                Flight {
                    data,
                    sent_ms: now_ms,
                },
            );
        }
        for datagram in late {
            self.push(datagram);
        }
        // The first answer is needed soon: zones take who has a wrong time for
        // somebody with a bad connection.
        let wait = self.ahead.map_or(FIRST_SYNC_MS, |_| SYNC_MS);
        if now_ms.saturating_sub(self.last_sync_ms) >= wait {
            self.last_sync_ms = now_ms;
            let mut sync = vec![0, core::SYNC];
            sync.extend(game_time(now_ms).to_le_bytes());
            sync.extend(self.sent.to_le_bytes());
            sync.extend(self.received.to_le_bytes());
            self.push(sync);
        }
    }

    /// Take a datagram and return the messages of the game that are complete
    /// now, in order.
    pub fn receive(&mut self, datagram: &[u8], now_ms: u64) -> Vec<Vec<u8>> {
        let mut messages = Vec::new();
        if datagram.is_empty() || datagram.len() > MAX_DATAGRAM {
            return messages;
        }
        // The key comes before there is a cipher, and may come twice.
        if datagram[0] == 0 && datagram.get(1) == Some(&core::KEY) {
            if self.state == LinkState::Opening
                && let Some(theirs) = word(datagram, 2)
                && let Some(cipher) = Cipher::agree(self.key, theirs)
            {
                self.cipher = cipher;
                self.state = LinkState::Open;
                self.last_heard_ms = now_ms;
            }
            return messages;
        }
        // subgame asks for the time first, and gives its key only to who can
        // answer. So nobody can make it talk to a forged address.
        if self.state == LinkState::Opening
            && datagram.starts_with(&[0, core::SYNC])
            && let Some(theirs) = word(datagram, 2)
        {
            let mut answer = vec![0, core::SYNC_ANSWER];
            answer.extend(theirs.to_le_bytes());
            answer.extend(game_time(now_ms).to_le_bytes());
            self.push(answer);
            self.was_asked = true;
            return messages;
        }
        if self.state != LinkState::Open {
            return messages;
        }
        self.last_heard_ms = now_ms;
        self.received = self.received.wrapping_add(1);
        let mut data = datagram.to_vec();
        self.cipher.decrypt(&mut data);
        self.take(&data, now_ms, 0, &mut messages);
        messages
    }

    fn take(&mut self, data: &[u8], now_ms: u64, depth: u32, messages: &mut Vec<Vec<u8>>) {
        if depth > MAX_DEPTH || self.state != LinkState::Open {
            return;
        }
        let (first, kind) = match data {
            [] => return,
            [0, kind, ..] => (0, *kind),
            [0] => return,
            [first, ..] => (*first, 0),
        };
        if first != 0 {
            messages.push(data.to_vec());
            return;
        }
        let body = &data[2..];
        match kind {
            core::RELIABLE => {
                let Some(id) = word(data, 2) else { return };
                let ahead = id.wrapping_sub(self.next_in);
                let is_old = ahead > u32::MAX / 2;
                if !is_old && ahead >= AHEAD {
                    // Without an answer it comes again, when there is room.
                    return;
                }
                let mut ack = vec![0, core::ACK];
                ack.extend(id.to_le_bytes());
                self.push(ack);
                if is_old {
                    return;
                }
                self.early.entry(id).or_insert_with(|| data[6..].to_vec());
                while let Some(message) = self.early.remove(&self.next_in) {
                    self.next_in = self.next_in.wrapping_add(1);
                    self.take(&message, now_ms, depth + 1, messages);
                }
            }
            core::ACK => {
                if let Some(id) = word(data, 2) {
                    self.flying.remove(&id);
                }
            }
            core::SYNC => {
                let Some(theirs) = word(data, 2) else { return };
                let mut answer = vec![0, core::SYNC_ANSWER];
                answer.extend(theirs.to_le_bytes());
                answer.extend(game_time(now_ms).to_le_bytes());
                self.push(answer);
            }
            core::SYNC_ANSWER => {
                if let (Some(asked), Some(theirs)) = (word(data, 2), word(data, 6)) {
                    // It was half the way there when they wrote it.
                    let way = game_time(now_ms).wrapping_sub(asked) / 2;
                    self.ahead = Some(theirs.wrapping_sub(asked.wrapping_add(way)));
                }
            }
            core::GOODBYE => self.state = LinkState::Closed,
            core::PIECE | core::LAST_PIECE => {
                if self.pieces.len() + body.len() > MAX_WHOLE {
                    self.is_too_large = true;
                    self.pieces.clear();
                }
                self.pieces.extend(body);
                if kind == core::LAST_PIECE {
                    let whole = std::mem::take(&mut self.pieces);
                    if !std::mem::take(&mut self.is_too_large) {
                        self.take(&whole, now_ms, depth + 1, messages);
                    }
                }
            }
            core::STREAM => {
                let Some(length) = word(data, 2) else { return };
                let length = length as usize;
                if length > MAX_WHOLE || self.stream.len() + data.len() - 6 > length {
                    self.stream.clear();
                    self.push(vec![0, core::STOP_STREAM]);
                    return;
                }
                self.stream.extend(&data[6..]);
                if self.stream.len() == length {
                    let whole = std::mem::take(&mut self.stream);
                    self.take(&whole, now_ms, depth + 1, messages);
                }
            }
            core::STOP_STREAM => {
                self.stream.clear();
                self.push(vec![0, core::STREAM_STOPPED]);
            }
            core::GROUP => {
                let mut rest = body;
                while let Some((&length, after)) = rest.split_first() {
                    let Some((one, more)) = after.split_at_checked(length.into()) else {
                        return;
                    };
                    self.take(one, now_ms, depth + 1, messages);
                    rest = more;
                }
            }
            _ => {}
        }
    }
}

fn reliable(id: u32, data: &[u8]) -> Vec<u8> {
    let mut datagram = Vec::with_capacity(data.len() + 6);
    datagram.extend([0, core::RELIABLE]);
    datagram.extend(id.to_le_bytes());
    datagram.extend(data);
    datagram
}

/// The game counts hundredths of a second.
pub fn game_time(now_ms: u64) -> u32 {
    (now_ms / 10) as u32 & 0x7FFF_FFFF
}

pub fn word(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

pub fn half(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at + 2)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}
