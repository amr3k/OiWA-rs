//! Telegram Bot API data models.
//!
//! Only the fields OiWA reads are declared; every other field Telegram sends
//! is ignored by serde.  Optional fields are defaulted so that a missing key
//! degrades gracefully instead of rejecting the whole update batch.

use serde::Deserialize;

/// An incoming update from `getUpdates`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Update {
    /// Monotonic identifier used to acknowledge updates with `offset`.
    #[serde(default)]
    pub update_id: i64,
    /// A new message.
    #[serde(default)]
    pub message: Option<Message>,
    /// An edited message.
    #[serde(default)]
    pub edited_message: Option<Message>,
    /// A post in a channel.
    #[serde(default)]
    pub channel_post: Option<Message>,
    /// An edited channel post.
    #[serde(default)]
    pub edited_channel_post: Option<Message>,
}

impl Update {
    /// The message carried by this update, whatever the update kind.
    ///
    /// This matches python-telegram-bot's `Update.effective_message`, whose
    /// precedence is `message`, `edited_message`, `channel_post`,
    /// `edited_channel_post`.
    #[must_use]
    pub fn effective_message(&self) -> Option<&Message> {
        self.message
            .as_ref()
            .or(self.edited_message.as_ref())
            .or(self.channel_post.as_ref())
            .or(self.edited_channel_post.as_ref())
    }

    /// The message eligible for command handlers.
    ///
    /// python-telegram-bot's `CommandHandler` is wrapped in
    /// `filters.UpdateType.MESSAGES`, which only accepts `message` and
    /// `edited_message` — commands in channel posts are ignored.
    #[must_use]
    pub fn command_message(&self) -> Option<&Message> {
        self.message.as_ref().or(self.edited_message.as_ref())
    }
}

/// A Telegram message.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Message {
    /// Identifier of the message inside the chat.
    #[serde(default)]
    pub message_id: i64,
    /// Sender; absent for channel posts and anonymous administrators.
    #[serde(default)]
    pub from: Option<User>,
    /// Chat the message belongs to.
    #[serde(default)]
    pub chat: Chat,
    /// Text of the message, when it has any.
    #[serde(default)]
    pub text: Option<String>,
}

/// A Telegram chat (only the fields OiWA needs).
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Chat {
    /// Unique chat identifier, also the destination for replies.
    #[serde(default)]
    pub id: i64,
}

/// A Telegram user.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct User {
    /// Unique user identifier.
    #[serde(default)]
    pub id: i64,
    /// Whether this account is a bot.
    #[serde(default)]
    pub is_bot: bool,
    /// First name, always present in practice.
    #[serde(default)]
    pub first_name: String,
    /// Last name, when the account has one.
    #[serde(default)]
    pub last_name: Option<String>,
    /// Username, used to match `@bot` command suffixes.
    #[serde(default)]
    pub username: Option<String>,
}

impl User {
    /// Full display name, matching python-telegram-bot's `User.full_name`.
    ///
    /// ```
    /// # use oiwa::telegram::User;
    /// let user = User { first_name: "Amr".into(), last_name: Some("A".into()), ..User::default() };
    /// assert_eq!(user.full_name(), "Amr A");
    ///
    /// let user = User { first_name: "Amr".into(), ..User::default() };
    /// assert_eq!(user.full_name(), "Amr");
    /// ```
    #[must_use]
    pub fn full_name(&self) -> String {
        match &self.last_name {
            Some(last_name) => format!("{} {last_name}", self.first_name),
            None => self.first_name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPDATE_JSON: &str = r#"{
        "update_id": 493000000,
        "message": {
            "message_id": 12,
            "date": 1730000000,
            "from": {
                "id": 42,
                "is_bot": false,
                "first_name": "Amr",
                "last_name": "A",
                "username": "amr",
                "language_code": "en"
            },
            "chat": {"id": 42, "type": "private", "first_name": "Amr"},
            "text": "/start",
            "entities": [{"offset": 0, "length": 6, "type": "bot_command"}]
        }
    }"#;

    #[test]
    fn parses_a_realistic_update() {
        let update: Update = serde_json::from_str(UPDATE_JSON).expect("valid update");
        assert_eq!(update.update_id, 493_000_000);

        let message = update.effective_message().expect("message");
        assert_eq!(message.message_id, 12);
        assert_eq!(message.chat.id, 42);
        assert_eq!(message.text.as_deref(), Some("/start"));

        let from = message.from.as_ref().expect("sender");
        assert_eq!(from.id, 42);
        assert!(!from.is_bot);
        assert_eq!(from.username.as_deref(), Some("amr"));
        assert_eq!(from.full_name(), "Amr A");
    }

    #[test]
    fn effective_message_prefers_the_documented_order() {
        let text = |value: &str| Message {
            text: Some(value.to_owned()),
            ..Message::default()
        };

        let update = Update {
            message: Some(text("message")),
            edited_message: Some(text("edited")),
            channel_post: Some(text("channel")),
            edited_channel_post: Some(text("edited_channel")),
            ..Update::default()
        };
        assert_eq!(
            update.effective_message().unwrap().text.as_deref(),
            Some("message")
        );

        let update = Update {
            message: None,
            ..update
        };
        assert_eq!(
            update.effective_message().unwrap().text.as_deref(),
            Some("edited")
        );

        let update = Update {
            edited_message: None,
            ..update
        };
        assert_eq!(
            update.effective_message().unwrap().text.as_deref(),
            Some("channel")
        );

        let update = Update {
            channel_post: None,
            ..update
        };
        assert_eq!(
            update.effective_message().unwrap().text.as_deref(),
            Some("edited_channel")
        );

        assert!(Update::default().effective_message().is_none());
    }

    #[test]
    fn command_message_ignores_channel_posts() {
        let message = Message {
            text: Some("/start".to_owned()),
            ..Message::default()
        };

        let channel = Update {
            channel_post: Some(message.clone()),
            ..Update::default()
        };
        assert!(channel.command_message().is_none());
        assert!(channel.effective_message().is_some());

        let edited = Update {
            edited_message: Some(message),
            ..Update::default()
        };
        assert!(edited.command_message().is_some());
    }

    #[test]
    fn tolerates_minimal_messages() {
        let update: Update =
            serde_json::from_str(r#"{"update_id": 1, "message": {"text": "hi"}}"#).unwrap();
        let message = update.effective_message().unwrap();
        assert_eq!(message.chat.id, 0);
        assert!(message.from.is_none());
    }

    #[test]
    fn full_name_matches_python_even_with_an_empty_last_name() {
        let user = User {
            first_name: "Amr".to_owned(),
            last_name: Some(String::new()),
            ..User::default()
        };
        assert_eq!(user.full_name(), "Amr ");
    }
}
