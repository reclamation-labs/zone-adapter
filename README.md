# Zone Adapter

**RECLAMATION LABS / COMPETITION INFRASTRUCTURE**

Fair matches, ranks and even teams for a SubSpace zone **without changing its server**. Zone Adapter is a bot. It enters your arena like any other bot, takes `!queue` from pilots, and lets [Match Engine](https://github.com/reclamation-labs/match-engine) decide who plays whom. Then it brings both teams to their base, counts the rounds, and tells everybody their new rating.

It is made for zones that still run on **subgame**, whose server cannot be extended, and uses only the staff commands that subgame knows.

**Status:** 0.1.0, a developer preview.

| Server | State |
| --- | --- |
| subgame2 1.34.14 | Whole rated matches of 1v1 and 4v4, with programs as pilots |
| SubspaceServer .NET | The same |
| ASSS | Not tested |

It has not been used with people yet. If you run a zone and want to be the first, write to us.

## What pilots see

```text
Anvil>     !queue 1v1
MatchBot>  You are in the queue for 1v1. Waiting here: 1. !leave takes you out.
MatchBot>  Type !yes within 15 seconds, or !no. 1v1: Anvil vs Basalt
Anvil>     !yes
MatchBot>  Ready: 1 of 2.
MatchBot>  3
MatchBot>  2
MatchBot>  1
MatchBot>  GO!
           1v1: Anvil takes the round. 1-0
           1v1: Anvil wins 1-0
MatchBot>  Your rating: 1627 -> 1666 (+39).
```

| Command | |
| --- | --- |
| `!queue 4v4`, `!leave`, `!who` | Queue, leave it, and who is waiting or playing |
| `!yes`, `!no` | Answer when a match was found |
| `!back` | Go on with a match you were thrown out of |
| `!rank`, `!rank Name 1v1`, `!top 1v1` | Ratings |
| `!teams 4v4` | Two even teams out of everybody who is in a ship |
| `!help` | The commands for pilots in one line |
| `!stop Name` | Staff only: call off the match of this pilot |

## Setting it up

You need [Rust](https://rustup.rs) 1.100.0, [Match Engine Server](https://github.com/reclamation-labs/match-engine-server) 0.2.0, and an account for the bot in your zone. The best place for both programs is the computer of the zone.

**1. Let the bot in.** Choose a name and a password for it, and make it a moderator. On **subgame**:

- Put its name in `vip.txt`, because bots speak the protocol of the old client, and in `moderate.txt`.
- It logs in as staff the way people do: its password, a `*`, and the moderator password of the zone. So `ZONE_PASSWORD` is `botpassword*modpassword`, with 31 characters at most.
- Set `ShipTypeSwitchResetPeriod=1` under `[Misc]` in `server.ini`. Whoever is shot watches until the round ends, and subgame throws out pilots who changed ships too often. With `0` it counts them for the whole evening.

On SubspaceServer .NET it needs a registered password and a group that may use `*setship`, `*setfreq`, `*warpto`, `*shipreset` and `*arena`.

**2. Build it.**

```sh
cargo build --release --locked
cp examples/match-engine.json examples/adapter.json .
```

**3. Say where your bases are.** In `adapter.json`, set the address of the zone, the arena, and under `fields` one entry for every base or box where a match can be: a team number and a starting point in tiles for each side. [The settings](docs/settings.md) explain every field. The `places` in `match-engine.json` have to be the same ones.

**4. Start both,** each in its own window with these two secrets set:

```sh
export MATCH_ENGINE_TOKEN=choose-something-long 'ZONE_PASSWORD=botpassword*modpassword'
match-engine-server --config match-engine.json
./target/release/zone-adapter --config adapter.json
```

In PowerShell it is `$env:MATCH_ENGINE_TOKEN = "..."`. `zone-adapter --config adapter.json --check` finds mistakes before anybody sees the bot.

```text
zone-adapter: in the zone, waiting for its map
zone-adapter: open
```

## When something goes wrong

- **The bot is in, but nothing happens after `!yes`.** It is not staff. On subgame, look at the password above.
- **The zone throws the bot out when many pilots play.** Its `QuickMessageLimit` is below 8. Write the number into [`chat_limit`](docs/settings.md), or raise it: then the bot also answers faster.
- **A pilot leaves or loses the connection.** The round goes on without them. They have `missing_ms` to come back, in the whole match, and are in again from the next round. No round begins while a whole side is away. After that they are out, and if nobody is left the other side wins.
- **The match server stops.** The match goes on. When the server is there again it does not know the match any more, so pilots are told that it does not count, and go home. Ratings are safe, and who was in the queue is in it again.
- **The zone stops.** The bot comes back by itself. Matches that were on are called off and change no rating.
- **The bot is stopped** with Ctrl+C. It calls matches off, sends everybody home and goes. That takes up to three seconds.

## Limits

- It knows deaths and goals, not where everybody is. A base duel is won by eliminating the other side, not by holding a flag.
- An arena can have several fields for matches with rounds, but one only for matches with goals: the zone does not say on which one a goal was.
- Spectators can be put in a ship by the zone's own commands and fly into a match. The bot does not guard the bases.
- The match server gets the names of pilots in small letters, because zones do not care about the case and it does. `!top` shows them so if the pilot is not there.
- One bot is in one arena. For another arena start another one.
- Continuum takes `*warpto`; other clients may ignore it.
- The tests run on Windows and on Ubuntu Linux with Rust 1.100.0. Matches on real servers were played with the bot on Linux.

## For other bots

The client of the game's protocol is a library without sockets or clocks: [`link`](src/link.rs) for reliable delivery, [`zone`](src/zone.rs) for pilots, chat and events. [examples/evening.rs](examples/evening.rs) flies eight pilots with it.

## Documentation

[Settings](docs/settings.md) · [Design](docs/design.md) · [Requirements and how they are tested](docs/requirements.md) · [Provenance](docs/provenance.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## Dependencies

`serde_json` (MIT or Apache-2.0), `miniz_oxide` for maps (MIT, Zlib or Apache-2.0) and `ctrlc` (MIT or Apache-2.0). Everything they bring along is under MIT, Apache-2.0, 0BSD, Zlib, Unlicense or, for one table, Unicode-3.0. There is no unsafe code in this repository.

## License and brand

Zone Adapter is under the [MIT License](LICENSE). Copyright (c) 2026 Reclamation Labs LLC. Parts follow nullspace by plushmonkey, also MIT: see [NOTICE](NOTICE). The separate [brand policy](BRAND.md) covers names and marks and does not restrict the rights the license grants.

SubSpace, Continuum, subgame and the names of zones belong to their owners. This project is not connected with them.

---

[Reclamation Labs](https://github.com/reclamation-labs) · support@subspacereclamation.com

Preserving SubSpace's heritage. Engineering its future.
