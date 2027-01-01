# Changelog

## 0.2.0 (2027-01-01)

For base duels, and for every other game of a zone. Settings of 0.1.0 work as they are.

**New**

- Base duels: several bases that take turns, sides that change ends, a lead to win by, a time to decide a round, safe zones that count as out, a start that can be reached, and a place where those who are out wait until they come back on the ship of a teammate. Each of them is a setting, and all are off without it.
- More ways to win: first to so many kills, elimination, the last one flying among many sides, and `"win": "staff"`, where staff names the winner and confirms it. In elimination and games of kills, leaving alive is a death, except for the first lost connection.
- Friends queue together: `!group`, `!accept` and `!ungroup`.
- `!info` explains a mode, `!ladder` has pages, and `!teams` shows who plays whom.
- The words that many pilots know, such as `!p`, `!np`, `!lp` and `!r`.
- After a match everybody sees the kills, deaths and new ratings of all.
- A zone can have its own name for the league, greeting and `!info`.
- Packages for Windows and Linux with both programs.
- Examples for base duels, duels, elimination, Powerball, free-for-all and events.

**Changed**

- `!teams` shows the sides of a match. Even teams out of everybody in a ship are `!even` now.
- Who comes back in a game without rounds plays on at once. In 0.1.0 they watched until the end.
- `!queue` without a mode queues at once, for the mode you queued for last, or else the first one. In 0.1.0 it asked which one.
- `!rank` and `!top` without a mode show the mode you queued for last. In 0.1.0 it was always the first one.
- The arena hears that a pilot is missing or back once in ten seconds at most. A pilot can come back three times in a match. The fourth absence ends it for them, as soon as they come back from it or when `missing_ms` is used up, and they hear why. So nobody can hold it up by coming and going.
- When nobody is left on any side, the match does not count. In 0.1.0 one of the sides lost.
- `!help` has several lines.
- A mode that the match server does not have, or whose sides do not fit on every field, is closed, and pilots are told so.

Next: time with the flag, and a history of matches.

## 0.1.0 (2026-12-31)

First developer preview.

- A bot that brings Match Engine to a zone: `!queue`, ready checks, teams, corners, countdown, rounds with lives or goals, the result, and the new ratings.
- `!rank`, `!top`, `!teams` and `!who`.
- Pilots who leave are missing first and out later. Those who come back play on.
- Goes on after a lost connection, a new start of the zone and a new start of the match server.
- A client of the game's network protocol as a library, for other bots.

- Knows subgame by its greeting, and does what it needs there.

Known limits: tested on subgame2 1.34.14 and SubspaceServer .NET with programs as pilots, not yet with people.
