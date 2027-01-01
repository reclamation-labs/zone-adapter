// SPDX-License-Identifier: MIT

//! An evening in a real zone with pilots that are programs. They queue, say
//! that they are ready, and shoot each other: the better one wins more often.
//!
//!     cargo run --release --example evening -- 127.0.0.1:5000 duelbox 4v4 8 120
//!
//! Address, arena, mode, pilots and seconds. For your own test server only:
//! real pilots do not want to meet eight programs.

use std::collections::BTreeMap;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

use zone_adapter::zone::{Login, Said, WATCHING, Zone, ZoneEvent};

const NAMES: [&str; 16] = [
    "Anvil", "Basalt", "Cinder", "Dynamo", "Ember", "Falcon", "Gale", "Harrow", "Ion", "Jackdaw",
    "Kestrel", "Lumen", "Mistral", "Nimbus", "Onyx", "Pike",
];

struct Bot {
    socket: UdpSocket,
    zone: Zone,
    is_fighting: bool,
    is_queued: bool,
    next_ms: u64,
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [address, arena, mode, count, time] = arguments.as_slice() else {
        eprintln!("needs an address, an arena, a mode, a number of pilots and seconds");
        return;
    };
    let count: usize = count.parse().unwrap_or(8).min(NAMES.len());
    let end_ms = time.parse::<u64>().unwrap_or(60) * 1000;
    let leaver: Option<u64> = std::env::var("LEAVER").ok().and_then(|ms| ms.parse().ok());
    let began = Instant::now();
    let now = || began.elapsed().as_millis() as u64;
    let mut random = 0x2545_F491_u64;
    let mut chance = move || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 11) as f64 / (1_u64 << 53) as f64
    };
    let mut bots: Vec<Bot> = NAMES[..count]
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let socket = UdpSocket::bind("0.0.0.0:0").expect("a socket");
            socket.connect(address).expect("an address");
            socket.set_nonblocking(true).expect("a socket");
            let login = Login {
                name: name.to_string(),
                password: "only-for-tests".to_string(),
                arena: arena.clone(),
                create: false,
                ship: 0,
                can_warp: true,
            };
            Bot {
                socket,
                zone: Zone::connect(login, 77 + at as u32, now()),
                is_fighting: false,
                is_queued: false,
                next_ms: 8_000 + 100 * at as u64,
            }
        })
        .collect();
    while now() < end_ms {
        std::thread::sleep(Duration::from_millis(5));
        for at in 0..bots.len() {
            let time = now();
            let bot = &mut bots[at];
            let mut events = bot.zone.tick(time);
            let mut buffer = [0; 2048];
            while let Ok(length) = bot.socket.recv(&mut buffer) {
                events.extend(bot.zone.receive(&buffer[..length], time));
            }
            for event in events {
                match event {
                    ZoneEvent::Chat { kind, text, .. } => {
                        if at == 0 || kind == Said::Arena && at == 1 {
                            println!("{:>7} {} hears {kind:?}: {text}", time, NAMES[at]);
                        }
                        if text.contains("Type !yes") {
                            bot.zone.say("!yes");
                        }
                        if text == "GO!" {
                            bot.is_fighting = true;
                            bot.next_ms = time + 500;
                        }
                        if text.contains("the round") || text.contains("this round") {
                            bot.is_fighting = false;
                        }
                        if text.starts_with("Your rating") {
                            bot.is_fighting = false;
                            bot.is_queued = false;
                            bot.next_ms = time + 2_000;
                        }
                    }
                    ZoneEvent::Warped(x, y) if at == 0 => {
                        println!("{time:>7} {} is put at {x}, {y}", NAMES[at]);
                    }
                    ZoneEvent::Lost(why) | ZoneEvent::Refused(why) => {
                        println!("{time:>7} {} is out: {why}", NAMES[at]);
                    }
                    _ => {}
                }
            }
            // With LEAVER=20000 the second pilot walks out after 20 seconds.
            if at == 1 && leaver.is_some_and(|ms| ms <= time) {
                bot.zone.leave();
            }
            if time >= bot.next_ms {
                bot.next_ms = time + 400;
                if !bot.is_queued {
                    bot.is_queued = true;
                    bot.zone.say(&format!("!queue {mode}"));
                } else if bot.is_fighting {
                    shot(bot, at, &mut chance);
                }
            }
            while let Some(datagram) = bot.zone.poll() {
                let _ = bot.socket.send(&datagram);
            }
        }
    }
    for bot in &mut bots {
        bot.zone.leave();
        while let Some(datagram) = bot.zone.poll() {
            let _ = bot.socket.send(&datagram);
        }
    }
}

/// Perhaps an opponent shoots this one. Earlier names are better pilots.
fn shot(bot: &mut Bot, at: usize, chance: &mut impl FnMut() -> f64) {
    let Some(me) = bot.zone.me.and_then(|id| bot.zone.pilot(id)).cloned() else {
        return;
    };
    if me.ship == WATCHING {
        return;
    }
    let skill = |name: &str| NAMES.iter().position(|n| *n == name).unwrap_or(99);
    let opponents: BTreeMap<usize, u16> = bot
        .zone
        .pilots()
        .iter()
        .filter(|(_, p)| p.ship != WATCHING && p.team != me.team && skill(&p.name) < 99)
        .map(|(id, p)| (skill(&p.name), *id))
        .collect();
    if let Some((by, id)) = opponents.into_iter().next()
        && chance() < 0.15 + 0.03 * (at as f64 - by as f64)
    {
        bot.zone.die(id);
    }
}
