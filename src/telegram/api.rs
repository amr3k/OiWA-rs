//! Bot API requests, responses and the transport abstraction.
//!
//! [`BotApi`] is the seam between the dispatcher and the network.  Production
//! code uses [`crate::telegram::HttpBot`]; tests use a recording mock.  The
//! request types serialize to exactly the JSON the legacy bot sent.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::telegram::model::{Message, Update, User};

/// The four Bot API methods OiWA needs.
pub trait BotApi {
    /// `getMe`: fetch the bot account, including its username.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] when the request fails or Telegram rejects it.
    fn get_me(&self) -> Result<User, ApiError>;

    /// `deleteWebhook`: ensure polling is not blocked by a webhook.
    ///
    /// python-telegram-bot always calls this while starting polling, because
    /// `getUpdates` fails with 409 Conflict while a webhook is configured.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] when the request fails or Telegram rejects it.
    fn delete_webhook(&self) -> Result<(), ApiError>;

    /// `getUpdates`: long-poll for new updates.
    ///
    /// `offset` acknowledges every update with a lower identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on transport, protocol or Telegram errors.
    fn get_updates(&self, offset: Option<i64>, timeout: Duration) -> Result<Vec<Update>, ApiError>;

    /// `sendMessage`: send a text message, optionally with a keyboard.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on transport, protocol or Telegram errors.
    fn send_message(&self, message: &SendMessage) -> Result<Message, ApiError>;

    /// `sendChatAction`: show a chat action such as `typing`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on transport, protocol or Telegram errors.
    fn send_chat_action(&self, chat_id: i64, action: ChatAction) -> Result<(), ApiError>;
}

/// Anything that can go wrong while talking to Telegram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The request never produced a usable HTTP response.
    Transport(String),
    /// Telegram answered with `"ok": false`.
    Telegram {
        /// HTTP-like error code reported by Telegram.
        code: u16,
        /// Human-readable description, identical to python-telegram-bot's text.
        description: String,
    },
    /// The response was HTTP-valid but did not match the Bot API contract.
    Protocol(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // python-telegram-bot renders Telegram errors as their description.
            Self::Telegram { description, .. } => formatter.write_str(description),
            Self::Transport(message) => write!(formatter, "Network error: {message}"),
            Self::Protocol(message) => write!(formatter, "Protocol error: {message}"),
        }
    }
}

impl std::error::Error for ApiError {}

/// Text parsing mode accepted by `sendMessage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParseMode {
    /// Telegram's HTML subset.  The legacy bot used it for `/help`.
    #[serde(rename = "HTML")]
    Html,
}

/// Chat actions accepted by `sendChatAction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatAction {
    /// The bot is typing a message.
    Typing,
}

/// One button of an inline keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineKeyboardButton {
    /// Label shown to the user.
    pub text: String,
    /// URL opened when the button is pressed.
    pub url: String,
}

impl InlineKeyboardButton {
    /// Build a URL button.
    #[must_use]
    pub fn url(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            url: url.into(),
        }
    }
}

/// An inline keyboard attached to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineKeyboardMarkup {
    /// Rows of buttons.
    pub inline_keyboard: Vec<Vec<InlineKeyboardButton>>,
}

impl InlineKeyboardMarkup {
    /// Wrap a single button in a one-row keyboard.
    #[must_use]
    pub fn single(button: InlineKeyboardButton) -> Self {
        Self {
            inline_keyboard: vec![vec![button]],
        }
    }
}

/// Parameters for `sendMessage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendMessage {
    /// Destination chat.
    pub chat_id: i64,
    /// Message text.
    pub text: String,
    /// Optional parsing mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_mode: Option<ParseMode>,
    /// Optional inline keyboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_markup: Option<InlineKeyboardMarkup>,
}

impl SendMessage {
    /// Plain text message.
    #[must_use]
    pub fn new(chat_id: i64, text: impl Into<String>) -> Self {
        Self {
            chat_id,
            text: text.into(),
            parse_mode: None,
            reply_markup: None,
        }
    }

    /// Set the parsing mode.
    #[must_use]
    pub fn parse_mode(mut self, mode: ParseMode) -> Self {
        self.parse_mode = Some(mode);
        self
    }

    /// Attach an inline keyboard.
    #[must_use]
    pub fn reply_markup(mut self, markup: InlineKeyboardMarkup) -> Self {
        self.reply_markup = Some(markup);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_message_omits_absent_optional_fields() {
        let json = serde_json::to_value(SendMessage::new(7, "hello")).unwrap();
        assert_eq!(json, serde_json::json!({"chat_id": 7, "text": "hello"}));
    }

    #[test]
    fn send_message_serializes_help_with_html_mode() {
        let request = SendMessage::new(7, "help").parse_mode(ParseMode::Html);
        let json = serde_json::to_value(request).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"chat_id": 7, "text": "help", "parse_mode": "HTML"})
        );
    }

    #[test]
    fn send_message_serializes_the_inline_keyboard() {
        let markup = InlineKeyboardMarkup::single(InlineKeyboardButton::url(
            "🔗 Open chat",
            "https://api.whatsapp.com/send?phone=447419651046&text=",
        ));
        let json = serde_json::to_value(SendMessage::new(7, "hi").reply_markup(markup)).unwrap();
        assert_eq!(
            json["reply_markup"],
            serde_json::json!({
                "inline_keyboard": [[{
                    "text": "🔗 Open chat",
                    "url": "https://api.whatsapp.com/send?phone=447419651046&text="
                }]]
            })
        );
    }

    #[test]
    fn chat_action_serializes_as_typing() {
        assert_eq!(serde_json::to_value(ChatAction::Typing).unwrap(), "typing");
    }

    #[test]
    fn telegram_errors_display_their_description() {
        let error = ApiError::Telegram {
            code: 400,
            description: "Bad Request: chat not found".to_owned(),
        };
        assert_eq!(error.to_string(), "Bad Request: chat not found");
    }

    #[test]
    fn transport_and_protocol_errors_are_labelled() {
        assert_eq!(
            ApiError::Transport("timeout".to_owned()).to_string(),
            "Network error: timeout"
        );
        assert_eq!(
            ApiError::Protocol("bad json".to_owned()).to_string(),
            "Protocol error: bad json"
        );
    }
}
