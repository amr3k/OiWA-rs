//! Minimal Telegram Bot API client.
//!
//! Only the four endpoints OiWA actually uses are implemented: `getMe`,
//! `getUpdates`, `sendMessage` and `sendChatAction`.  Keeping the client
//! small is deliberate: the legacy bot used python-telegram-bot (and an async
//! HTTP stack) to perform the same four calls, which dominated its memory
//! footprint.
//!
//! The dispatcher in [`crate::bot`] talks to the [`BotApi`] trait, so every
//! behaviour can be tested without a network connection.

pub mod api;
pub mod http;
pub mod model;
pub mod polling;

pub use api::{
    ApiError, BotApi, ChatAction, InlineKeyboardButton, InlineKeyboardMarkup, ParseMode,
    SendMessage,
};
pub use http::HttpBot;
pub use model::{Chat, Message, Update, User};
pub use polling::{Backoff, DEFAULT_LONG_POLL_TIMEOUT, Poller};
