# Zone Adapter

**RECLAMATION LABS / COMPETITION INFRASTRUCTURE**

Fair matches, ratings and ladders for a SubSpace zone **without changing its server**. Zone Adapter is a bot. It enters your arena like any other bot, takes `!queue` from pilots, and lets [Match Engine](https://github.com/reclamation-labs/match-engine) decide who plays whom. Then it brings both sides to their base, counts the rounds, and tells everybody their new rating.

It uses only staff commands that subgame knows, so it also works where the server cannot be extended. Base duels are its home. Every other game of the zone can use the same queue and ratings: duels, elimination, Powerball, free-for-all, and events where staff names the winner.

**Status:** 0.2.0, a developer preview. All matches so far were played by programs as pilots.

| Server | Tested |
| --- | --- |
| SubspaceServer .NET | 0.2.0: a base duel with safe zones, bases and friends, elimination with pilots who leave and come back, and a match decided by staff. 0.1.0: 1v1 and 4v4 |
| subgame2 1.34.14 | 0.1.0: whole rated matches of 1v1 and 4v4. What is new in 0.2.0 ran in the test zone of this repository |
| ASSS | Not tested |

If you run a zone and want to be the first with people in it, write to us.

## What pilots see

```text
Anvil>     !queue 2v2
MatchBot>  You are in the queue for 2v2. Waiting here: 1. !leave takes you out.
MatchBot>  Type !yes within 20 seconds, or !no. 2v2: Anvil, Dynamo vs Basalt, Cinder
Anvil>     !yes
           2v2: it begins at Canyon.
MatchBot>  GO!
           2v2: Anvil is back in the round.
           2v2: Anvil's team takes the round. 1-0. Next: Harbor
           ...
           2v2: Anvil's team wins 3-1
           2v2 kills-deaths (rating): Anvil 2-2 (1581), Dynamo 2-0 (1608)
           2v2 kills-deaths (rating): Basalt 2-2 (1444), Cinder 0-2 (1368)
MatchBot>  Your rating: 1500 -> 1581 (+81).
```

| Command | Also | |
| --- | --- | --- |
| `!queue 4v4` | `!playing`, `!p`, `!next` | Queue. Without a size it is the last one you played |
| `!leave` | `!notplaying`, `!np`, `!cancel` | Leave the queue |
| `!who` | `!listplaying`, `!lp` | Who waits, and what is played |
| `!teams`, `!teams Name` | `!t` | Who plays whom, where, and the score |
| `!yes`, `!no` | | Answer when a match was found |
| `!back` | | Go on with a match you were thrown out of |
| `!group Name`, `!accept`, `!ungroup` | | Queue with friends, on one side |
| `!rating`, `!rating Name 4v4` | `!r`, `!rank` | Ratings |
| `!ladder 4v4`, `!ladder 4v4 2` | `!top` | The best of each size, five on a page |
| `!even 4v4` | | Two even teams out of everybody who is in a ship |
| `!help`, `!info 4v4` | | The commands, and how this mode works |
| `!stop Name` | | Staff: call off the match of this pilot |
| `!winner Name`, `!draw Name`, `!confirm` | | Staff: decide a match that the bot cannot count |

The name of your league, the greeting and the lines of `!info` [can be your own](docs/settings.md#texts).

## What can be played

How a match is won is a setting of each mode. The [examples](examples) have a pair of files for each:

| Game | `win` | Example |
| --- | --- | --- |
| Base duel | Rounds, with changing ends and bases, safe zones that count as out, and a way back on the ship of a teammate | [base-duel](examples/base-duel) |
| Duel | Rounds with lives, or first to so many kills | [duels](examples/duels) |
| Elimination | Everybody is out after so many deaths | [elimination](examples/elimination) |
| Powerball | Goals, with a lead | [powerball](examples/powerball) |
| Free-for-all | The last one flying, with any number of sides | [free-for-all](examples/free-for-all) |
| Anything else | Staff names the winner | [staff-decides](examples/staff-decides) |

## Setting it up

You need the package for your system and an account for the bot in your zone. The best place for the programs is the computer of the zone.

**1. Get the programs.** Download the package for Windows or Linux (both x64) from [Releases](https://github.com/reclamation-labs/zone-adapter/releases), compare it with `SHA256SUMS`, and unpack it. It has Zone Adapter, [Match Engine Server](https://github.com/reclamation-labs/match-engine-server) 0.2.0 and the examples. Nothing has to be installed. On Linux it needs glibc 2.35 or newer, as in Ubuntu 22.04 and Debian 12. To build them yourself, see [below](#building-it).

**2. Let the bot in.** Choose a name and a password for it, and make it a moderator. On **subgame**:

- Put its name in `vip.txt`, because bots speak the protocol of the old client, and in `moderate.txt`.
- It logs in as staff the way people do: its password, a `*`, and the moderator password of the zone. So `ZONE_PASSWORD` is `botpassword*modpassword`, with 31 characters at most.
- Set `ShipTypeSwitchResetPeriod=1` under `[Misc]` in `server.ini`. Whoever is shot watches until the round ends, and subgame throws out pilots who changed ships too often. With `0` it counts them for the whole evening.

On **SubspaceServer .NET** it needs a registered password and a group of its own in `groupdef.conf`:

```ini
[matchbot]
#include groupdef.dir/default
#include groupdef.dir/mod
cmd_aa
unlimitedchat
```

`cmd_aa` is for lines to the whole arena. Without `unlimitedchat` the server takes a busy bot for a flood and silences it.

**3. Say where your bases are.** Copy `adapter.json` and `match-engine.json` of the example that is nearest to your game. In the first one, set the address of the zone, the arena, and under `fields` one entry for every match that can be played at the same time: a team number for each side, and the bases with a starting point in tiles for each side. The coordinates in the examples are invented. [The settings](docs/settings.md) explain every field. The `places` in `match-engine.json` have to be the same ones.

**4. Start both,** each in its own window with these two secrets set:

```sh
export MATCH_ENGINE_TOKEN=choose-something-long 'ZONE_PASSWORD=botpassword*modpassword'
./match-engine-server --config match-engine.json
./zone-adapter --config adapter.json
```

In PowerShell it is `$env:MATCH_ENGINE_TOKEN = "..."`. `./zone-adapter --config adapter.json --check` finds mistakes before anybody sees the bot.

```text
zone-adapter: in the zone, waiting for its map
zone-adapter: open
```

## When something goes wrong

- **The bot is in, but nothing happens after `!yes`.** It is not staff. Look at step 2.
- **The bot is silent on SubspaceServer .NET.** It has no `unlimitedchat`, and the server remembers the silence for a while also after you add it.
- **The zone throws the bot out when many pilots play.** Its `QuickMessageLimit` is below 8. Write the number into [`chat_limit`](docs/settings.md), or raise it: then the bot also answers faster.
- **A pilot comes and goes all the time.** The arena hears about each pilot once in ten seconds. They can come back three times in a match. The fourth absence ends the match for them: as soon as they come back from it, or when `missing_ms` is used up, whichever is first. With the default `missing_ms`, one pilot can hold up a match for 42 seconds in all by being away: 30 seconds, and four to count after each return.
- **A pilot leaves or loses the connection.** The round goes on without them. In elimination and games of kills, leaving is a death, except for the first lost connection. They have `missing_ms` to come back, in the whole match, and are in again from the next round, or at once in games without rounds. No round begins while a whole side is away. After that they are out. If nobody of a side is left the other side wins, as soon as one of it is there. If nobody is left at all, the match does not count.
- **The match server stops.** The match goes on. When the server is there again it does not know the match any more, so pilots are told that it does not count, and go home. Ratings are safe, and who was in the queue is in it again.
- **The zone stops.** The bot comes back by itself. Matches that were on are called off and change no rating.
- **The bot is stopped** with Ctrl+C. It calls matches off, sends everybody home and goes. That takes up to three seconds.

## Limits

- It knows deaths, goals, who goes on whose ship, and roughly where ships are. It does not know flags: a game about holding a flag needs staff to name the winner.
- A zone tells a bot about ships near the place that it looks at, and about others only now and then. The bot looks at one pilot after the other. Entering or leaving a safe zone was seen at once on SubspaceServer .NET. The start of the other side counts when a ship is seen there, so choose a radius that takes longer than a second to cross.
- An arena can have several fields, but one only if a mode is won by goals: the zone does not say on which one a goal was.
- Spectators can be put in a ship by the zone's own commands and fly into a match. The bot does not guard the bases.
- The match server gets the names of pilots in small letters, because zones do not care about the case and it does. `!ladder` shows them so if the pilot is not there.
- One bot is in one arena. For another arena start another one.
- Continuum takes `*warpto`; other clients may ignore it.
- A zone does not say why somebody vanished, so a pilot who quits looks like one who lost the connection. As the first time is forgiven, each pilot can avoid one death in a match of elimination or kills by quitting.
- The rules for leaving were tried on a real server in one elimination of 1v1, and in one base duel with a pilot who left and came back. For games of kills, free-for-all, both sides gone in the same moment, and pilots who come and go without an end, they ran in tests only.
- The release workflow builds and tests both packages and starts what is in them. The Linux package has not been in a zone yet.

## For other bots

The client of the game's protocol is a library without sockets or clocks: [`link`](https://github.com/reclamation-labs/zone-adapter/blob/main/src/link.rs) for reliable delivery, [`zone`](https://github.com/reclamation-labs/zone-adapter/blob/main/src/zone.rs) for pilots, chat and events. [examples/evening.rs](https://github.com/reclamation-labs/zone-adapter/blob/main/examples/evening.rs) flies eight pilots with it.

## Documentation

[Settings](docs/settings.md) · [Design](docs/design.md) · [Requirements and how they are tested](docs/requirements.md) · [Provenance](docs/provenance.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## Building it

With [Rust](https://rustup.rs) 1.100.0:

```sh
cargo build --release --locked
```

`tools/package.sh x86_64-pc-windows-msvc` or `tools/package.sh x86_64-unknown-linux-gnu` makes the whole package, on that system.

## Dependencies

`serde_json` (MIT or Apache-2.0), `miniz_oxide` for maps (MIT, Zlib or Apache-2.0) and `ctrlc` (MIT or Apache-2.0). Everything they bring along is under MIT, Apache-2.0, 0BSD, Zlib, Unlicense or, for one table, Unicode-3.0. There is no unsafe code in this repository.

## License and brand

Zone Adapter is under the [MIT License](LICENSE). Copyright (c) 2026 Reclamation Labs LLC. Parts follow nullspace by plushmonkey, also MIT: see [NOTICE](NOTICE). The separate [brand policy](BRAND.md) covers names and marks and does not restrict the rights the license grants.

SubSpace, Continuum, subgame and the names of zones belong to their owners. This project is not connected with them.

---

[Reclamation Labs](https://github.com/reclamation-labs) · support@subspacereclamation.com

Preserving SubSpace's heritage. Engineering its future.
