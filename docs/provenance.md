# Provenance

Where the knowledge in this repository comes from, so that everybody can use it without worry.

| Part | From |
| --- | --- |
| Encryption, checksums, layout of messages | [nullspace](https://github.com/plushmonkey/nullspace) by plushmonkey, MIT. Read and rewritten in Rust. Its notice is in [NOTICE](../NOTICE) |
| Numbers in `tests/reference.rs` | Results of a small program that calls the code of nullspace |
| Staff commands | Public documentation: the [command list](https://wiki.minegoboom.com/index.php/Commands) and the [notes on subgame](https://wiki.minegoboom.com/index.php/Subgame) of the ASSS wiki |
| What subgame does differently | Seen from outside, by playing on it. No code of it was read |
| Everything else | Written for this project |

**Not used:** SubspaceServer .NET and ASSS are under the GPL. The first was built and run as a program to test against; its source was not read for this project. subgame is not free software and is not included. It was only run. Code without a license, whoever wrote it, was not used at all.

No map, graphic, sound or setting of any zone is included. The names in tests and examples are invented.

Written with the help of Claude, an AI model by Anthropic, and tested as described in [the requirements](requirements.md).
