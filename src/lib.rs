// SPDX-License-Identifier: MIT

//! Brings [Match Engine](https://github.com/reclamation-labs/match-engine) to
//! SubSpace zones as a bot. The zone's server needs no change.
//!
//! - [`link`], [`crypt`], [`checksum`] and [`zone`] are a pilot of a zone that
//!   is a program. They are of use for other bots as well.
//! - [`fight`] is the course of a match, and [`referee`] brings zone, pilots
//!   and engine together.
//! - [`settings`], [`engine`] and [`run`] make a program of it.
//!
//! Everything but the last two is free of sockets and clocks.

pub mod checksum;
pub mod crypt;
pub mod engine;
pub mod fight;
pub mod link;
pub mod referee;
pub mod run;
pub mod settings;
pub mod zone;
