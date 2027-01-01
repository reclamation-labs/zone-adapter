# Contributing

Reclamation Labs welcomes focused, reproducible improvements to Zone Adapter.

## Before proposing a change

Discuss changes of behavior against [the requirements](docs/requirements.md). Rules about matchmaking, penalties and ratings belong in [Match Engine](https://github.com/reclamation-labs/match-engine), not here.

Propose one coherent change per pull request. Explain the problem, the affected requirement, the tests and any effect on zones that use it. A new dependency needs a reason why the standard library is not enough, and a permissive license.

Do not submit code, assets or data you lack permission to distribute. Several well-known SubSpace servers and bots are under the GPL or have no license at all: nothing may be taken from them. See [provenance](docs/provenance.md). Disclose relevant third-party sources and applicable obligations. Use invented names in tests and examples.

## Contribution rights

By submitting a contribution for inclusion in Zone Adapter, you agree to license that contribution under the repository's MIT License, unless the maintainers expressly agree to different terms in writing. Submit only material you have the right to provide on those terms; disclose third-party material, applicable licenses and relevant provenance. Contributors retain their copyright unless a separate valid agreement provides otherwise. The project does not obtain an automatic right to relicense another contributor's work on proprietary terms merely by accepting an MIT contribution. Do not include confidential material in an issue or pull request.

## Local validation

Use Rust 1.100.0 with rustfmt and Clippy installed.

    cargo +1.100.0 fmt --all -- --check
    cargo +1.100.0 clippy --locked --all-targets -- -D warnings
    cargo +1.100.0 test --locked
    cargo +1.100.0 test --locked --release

Tests must not depend on luck: wait for a line or a state, not for a time. They use 127.0.0.1 with port 0 only. Never point a test, or `examples/evening.rs`, at a zone of somebody else.

Use concise, descriptive commit messages. Report security issues through the private channel described in SECURITY.md, not a public pull request. Never include credentials, private records, machine-specific paths or production logs.
