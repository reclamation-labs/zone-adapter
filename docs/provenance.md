# Provenance

Where the knowledge in this repository comes from, so that everybody can use it without worry.

| Part | From |
| --- | --- |
| Encryption, checksums, layout of messages, with those for places and for going on a ship | [nullspace](https://github.com/plushmonkey/nullspace) by plushmonkey, MIT. Read and rewritten in Rust. Its notice is in [NOTICE](../NOTICE) |
| Numbers in `tests/reference.rs` | Results of a small program that calls the code of nullspace |
| Staff commands | Public documentation: the [command list](https://wiki.minegoboom.com/index.php/Commands) and the [notes on subgame](https://wiki.minegoboom.com/index.php/Subgame) of the ASSS wiki |
| How a base duel, an elimination and other games are played | What is commonly known about the game. The rules are written as settings of our own, and the texts of the bot are ours |
| What subgame does differently | Seen from outside, by playing on it. No code of it was read |
| What SubspaceServer .NET tells a bot, and which rights it asks for | Seen from outside, by playing on it, and from its settings |
| Everything else | Written for this project |

**Not used:** SubspaceServer .NET and ASSS are under the GPL. The first was built and run as a program to test against; its source was not read for this project. subgame is not free software and is not included. It was only run. Code without a license, whoever wrote it, was not used at all.

No map, graphic, sound or setting of any zone is included. The names in tests and examples are invented.
