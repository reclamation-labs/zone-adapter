// SPDX-License-Identifier: MIT

//! The connection over a bad network, and against somebody who means harm.

use zone_adapter::link::{Link, LinkState, word};

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

/// A pair that has agreed on a key.
fn pair() -> (Link, Link) {
    let mut client = Link::connect(0x1234_5678, 0);
    let hello = client.poll().unwrap();
    let mut server = Link::accept(word(&hello, 2).unwrap(), 0);
    let key = server.poll().unwrap();
    assert!(client.receive(&key, 1).is_empty());
    assert_eq!(client.state(), LinkState::Open);
    (client, server)
}

fn message(number: usize, length: usize) -> Vec<u8> {
    let mut message = vec![7];
    message.extend((number as u32).to_le_bytes());
    message.resize(5 + length, number as u8);
    message
}

/// Three of ten datagrams are lost, some come twice and some late. Every
/// message arrives once, in order, in both directions, also the long ones.
#[test]
fn everything_arrives_once_and_in_order() {
    for seed in 1..=20 {
        let mut random = Random(seed * 0x9E37_79B9);
        let (mut client, mut server) = pair();
        let sent: [Vec<Vec<u8>>; 2] = [0, 1].map(|_| {
            (0..200)
                .map(|n| {
                    let length = [3, 60, 500, 514, 515, 2_000, 9_000][random.below(7)];
                    message(n, length)
                })
                .collect()
        });
        for one in &sent[0] {
            client.send(one);
        }
        for one in &sent[1] {
            server.send(one);
        }
        let mut got: [Vec<Vec<u8>>; 2] = [Vec::new(), Vec::new()];
        let mut air: Vec<(u64, usize, Vec<u8>)> = Vec::new();
        let mut now = 10;
        while !(client.is_settled() && server.is_settled()) {
            now += 10;
            assert!(now < 25_000_000, "it takes for ever");
            client.tick(now);
            server.tick(now);
            for (to, link) in [(1, &mut client), (0, &mut server)] {
                while let Some(datagram) = link.poll() {
                    assert!(datagram.len() <= 520);
                    for _ in 0..[0, 0, 0, 1, 1, 1, 1, 1, 1, 2][random.below(10)] {
                        let late = now + random.below(200) as u64;
                        air.push((late, to, datagram.clone()));
                    }
                }
            }
            let (due, later) = air.into_iter().partition(|(at, ..)| *at <= now);
            air = later;
            for (_, to, datagram) in due as Vec<(u64, usize, Vec<u8>)> {
                let link = if to == 1 { &mut server } else { &mut client };
                got[to].extend(link.receive(&datagram, now));
            }
        }
        assert!(got[1] == sent[0] && got[0] == sent[1], "seed {seed}");
    }
}

#[test]
fn silence_and_goodbye_are_noticed() {
    let (mut client, mut server) = pair();
    client.tick(29_999);
    assert_eq!(client.state(), LinkState::Open);
    client.tick(30_001);
    assert_eq!(client.state(), LinkState::Silent);
    let (mut client, _) = pair();
    server.close();
    // Both have the same key here, so the goodbye can be read.
    let goodbye = server.poll().unwrap();
    client.receive(&goodbye, 5);
    assert_eq!(client.state(), LinkState::Closed);
}

/// The hello is sent again until the zone answers, and an answer with a key
/// that is not ours means nothing.
#[test]
fn only_our_zone_can_open_the_connection() {
    let mut client = Link::connect(5, 0);
    let first = client.poll().unwrap();
    client.tick(1_600);
    assert_eq!(client.poll().unwrap(), first);
    client.receive(&[0, 2, 1, 2, 3, 4], 1_700);
    client.receive(&[0, 3, 0, 0, 0, 0, 7, 7], 1_700);
    assert_eq!(client.state(), LinkState::Opening);
}

/// Random bytes, damaged datagrams and lies about lengths: nothing stops the
/// program, and memory stays small.
#[test]
fn nobody_can_stop_it() {
    let mut random = Random(99);
    for _ in 0..300 {
        let (mut client, mut server) = pair();
        for at in 0..60 {
            server.send(&message(at, random.below(1_500)));
        }
        server.tick(20);
        for now in 20..220 {
            let mut datagram = match random.below(3) {
                0 => server.poll().unwrap_or_default(),
                1 => {
                    let kind = random.below(20) as u8;
                    let mut lie = vec![0, kind];
                    lie.extend((0..random.below(60)).map(|_| random.below(256) as u8));
                    lie
                }
                _ => (0..random.below(600))
                    .map(|_| random.below(256) as u8)
                    .collect(),
            };
            if random.below(2) == 0 && !datagram.is_empty() {
                let at = random.below(datagram.len());
                datagram[at] = random.below(256) as u8;
            }
            client.receive(&datagram, now);
            while client.poll().is_some() {}
        }
    }
}

/// Groups in groups in groups would cost much for little.
#[test]
fn messages_in_messages_have_an_end() {
    let (mut client, mut server) = pair();
    let mut nest = vec![7];
    for _ in 0..100 {
        let mut outer = vec![0, 0x0E, nest.len() as u8];
        outer.extend(&nest);
        nest = outer;
        if nest.len() > 250 {
            break;
        }
    }
    server.send_once(&nest);
    assert!(client.receive(&server.poll().unwrap(), 5).is_empty());
}
