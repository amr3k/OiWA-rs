#![forbid(unsafe_code)]
#![deny(missing_docs)]

//! OiWA — _Open in WhatsApp_.
//!
//! A Telegram bot that turns a phone number into a direct WhatsApp chat link,
//! ported from the original Python implementation.  The crate is split into a
//! pure domain layer ([`phone`], [`greetings`]), a transport-agnostic
//! dispatcher ([`bot`]), and a thin Telegram Bot API client ([`telegram`]).
//!
//! The binary is built from `src/main.rs`; every module is safe Rust and the
//! crate forbids `unsafe` code outright.
//!
//! # Layout
//!
//! | Module | Responsibility |
//! | ------ | -------------- |
//! | [`config`] | `BOT_TOKEN` lookup and `.env` loading |
//! | [`phone`] | libphonenumber validation and E.164 normalization |
//! | [`greetings`] | The exact greeting list used by the legacy bot |
//! | [`random`] | Small, dependency-free PRNG seeded from the OS |
//! | [`logging`] | Python-compatible log lines written to stderr |
//! | [`telegram`] | Bot API models, HTTP client and long polling |
//! | [`bot`] | Command/text dispatch with no I/O of its own |

pub mod bot;
pub mod config;
pub mod greetings;
pub mod logging;
pub mod phone;
pub mod random;
pub mod telegram;

#[cfg(test)]
pub(crate) mod test_support;
