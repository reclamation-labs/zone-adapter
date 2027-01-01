# Changelog

## 0.1.0 (2026-12-31)

First developer preview.

- A bot that brings Match Engine to a zone: `!queue`, ready checks, teams, corners, countdown, rounds with lives or goals, the result, and the new ratings.
- `!rank`, `!top`, `!teams` and `!who`.
- Pilots who leave are missing first and out later. Those who come back play on.
- Goes on after a lost connection, a new start of the zone and a new start of the match server.
- A client of the game's network protocol as a library, for other bots.

- Knows subgame by its greeting, and does what it needs there.

Known limits: tested on subgame2 1.34.14 and SubspaceServer .NET with programs as pilots, not yet with people.
