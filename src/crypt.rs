// SPDX-License-Identifier: MIT

//! The encryption that bots use: that of the original game client.
//!
//! It hides a password from a glance and nothing more. Take a password for the
//! bot that you use nowhere else.
//!
//! Follows nullspace, see NOTICE.

/// The stream of both directions of a connection.
#[derive(Debug, Clone)]
pub struct Cipher {
    key: u32,
    stream: Vec<u32>,
}

/// Largest datagram of the game.
pub const MAX_DATAGRAM: usize = 520;

impl Cipher {
    /// The cipher for the key a server answered with, or `None` if that answer
    /// does not belong to the key of this client. A server that sends the key
    /// back unchanged wants no encryption.
    pub fn agree(ours: u32, theirs: u32) -> Option<Self> {
        if theirs == ours {
            return Some(Self::none());
        }
        (theirs == ours.wrapping_neg()).then(|| Self::with_key(theirs))
    }

    pub fn none() -> Self {
        Self {
            key: 0,
            stream: Vec::new(),
        }
    }

    pub fn with_key(key: u32) -> Self {
        let mut seed = key as i32;
        let mut next = || {
            let old = seed as u32;
            let mut new = (old % 127_773)
                .wrapping_mul(16_807)
                .wrapping_sub((old / 127_773).wrapping_mul(2_836))
                .wrapping_add(123);
            if (new as i32) < 1 {
                new = new.wrapping_add(0x7FFF_FFFF);
            }
            seed = new as i32;
            new & 0xFFFF
        };
        let stream = (0..MAX_DATAGRAM / 4)
            .map(|_| next() | next() << 16)
            .collect();
        Self { key, stream }
    }

    pub fn encrypt(&self, data: &mut [u8]) {
        self.run(data, true);
    }

    pub fn decrypt(&self, data: &mut [u8]) {
        self.run(data, false);
    }

    fn run(&self, data: &mut [u8], is_out: bool) {
        if self.key == 0 {
            return;
        }
        // The type of a message stays readable.
        let head = if data.first() == Some(&0) { 2 } else { 1 };
        let Some(body) = data.get_mut(head..) else {
            return;
        };
        let mut last = self.key;
        for (chunk, stream) in body.chunks_mut(4).zip(&self.stream) {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            let read = u32::from_le_bytes(word);
            let written = read ^ stream ^ last;
            last = if is_out { written } else { read };
            chunk.copy_from_slice(&written.to_le_bytes()[..chunk.len()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_encrypted_comes_back_at_every_length() {
        let cipher = Cipher::with_key(0x7654_3210);
        for length in 0..=MAX_DATAGRAM {
            for first in [0, 3] {
                let mut data: Vec<u8> = (0..length).map(|at| (at * 7) as u8).collect();
                if let Some(byte) = data.first_mut() {
                    *byte = first;
                }
                let before = data.clone();
                cipher.encrypt(&mut data);
                assert!(length < 12 || data != before);
                cipher.decrypt(&mut data);
                assert_eq!(data, before);
            }
        }
    }

    #[test]
    fn only_the_answer_to_our_key_is_taken() {
        let ours = 0x8000_1234;
        assert!(Cipher::agree(ours, ours.wrapping_neg()).is_some());
        assert_eq!(Cipher::agree(ours, ours).unwrap().key, 0);
        assert!(Cipher::agree(ours, 77).is_none());
    }
}
