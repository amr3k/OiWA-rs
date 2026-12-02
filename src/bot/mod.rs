//! Transport-agnostic message dispatch.
//!
//! Handler order, command matching, the "typing" action, the random greeting,
//! the inline keyboard and the exact reply strings are all defined here.
//! Every side effect goes through [`BotApi`], so the whole dispatcher is
//! covered by unit tests without touching the network.

use log::error;

use crate::greetings;
use crate::phone;
use crate::random::Rng;
use crate::telegram::{
    BotApi, ChatAction, InlineKeyboardButton, InlineKeyboardMarkup, Message, ParseMode,
    SendMessage, Update,
};

/// Reply sent by `/help`.
pub const HELP_REPLY: &str =
    "You can send the phone number you want to chat with (eg +447419651046)";

/// Reply sent when a text message is not a valid international number.
pub const WRONG_NUMBER_REPLY: &str = "❌ Wrong number";

/// Prefix of the WhatsApp deep link.
pub const WHATSAPP_URL_PREFIX: &str = "https://api.whatsapp.com/send?phone=";

/// Commands handled by the bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// `/start`
    Start,
    /// `/help`
    Help,
}

/// The dispatcher: turns one [`Update`] into zero or more Bot API calls.
#[derive(Debug)]
pub struct Bot<A: BotApi> {
    api: A,
    username: String,
    rng: Rng,
}

impl<A: BotApi> Bot<A> {
    /// Build a dispatcher for a bot whose username is `username`.
    ///
    /// The username is used to accept `/command@username` forms.
    #[must_use]
    pub fn new(api: A, username: impl Into<String>, rng: Rng) -> Self {
        Self {
            api,
            username: username.into(),
            rng,
        }
    }

    /// The underlying API client (used by tests and the polling loop).
    #[must_use]
    pub fn api(&self) -> &A {
        &self.api
    }

    /// Handle a single update.
    ///
    /// Handlers are evaluated in the order `start`, `help`, `text`, and at
    /// most one handler runs.
    pub fn handle_update(&mut self, update: &Update) {
        if let Some(command) = command_for(update, &self.username) {
            match command {
                Command::Start => self.handle_start(update),
                Command::Help => self.handle_help(update),
            }
            return;
        }

        let Some(message) = update.effective_message() else {
            return;
        };
        let Some(text) = message.text.as_deref() else {
            return;
        };
        // Empty text is ignored rather than treated as a wrong number.
        if text.is_empty() {
            return;
        }

        self.handle_text(message, text);
    }

    /// `/start`: greet the user by their full name.
    fn handle_start(&self, update: &Update) {
        let Some(message) = update.command_message() else {
            return;
        };
        let Some(user) = message.from.as_ref() else {
            // Channel posts and anonymous administrators have no `from`;
            // log the error without replying.
            error!("🔴 Exception!: message has no sender");
            return;
        };

        let text = format!(
            "Hello {} 👋🏻\nPlease send a phone number you want to chat with",
            user.full_name()
        );

        self.send(SendMessage::new(message.chat.id, text));
    }

    /// `/help`: the fixed instruction message.
    fn handle_help(&self, update: &Update) {
        let Some(message) = update.command_message() else {
            return;
        };

        self.send(SendMessage::new(message.chat.id, HELP_REPLY).parse_mode(ParseMode::Html));
    }

    /// Any non-empty text: show `typing`, validate the number, then reply.
    fn handle_text(&mut self, message: &Message, text: &str) {
        let chat_id = message.chat.id;

        // The typing action must succeed before validation; a failure aborts
        // the rest of the handler.
        if let Err(error) = self.api.send_chat_action(chat_id, ChatAction::Typing) {
            error!("🔴 Exception!: {error}");
            return;
        }

        match phone::normalize(text) {
            Some(number) => {
                let greeting = greetings::choose(&mut self.rng);
                let url = format!("{WHATSAPP_URL_PREFIX}{}&text=", number.as_str());
                let markup =
                    InlineKeyboardMarkup::single(InlineKeyboardButton::url("🔗 Open chat", url));

                self.send(SendMessage::new(chat_id, greeting).reply_markup(markup));
            }
            None => self.send(SendMessage::new(chat_id, WRONG_NUMBER_REPLY)),
        }
    }

    /// Send one message, logging failures.
    fn send(&self, request: SendMessage) {
        if let Err(error) = self.api.send_message(&request) {
            error!("🔴 Exception!: {error}");
        }
    }
}

/// Decide whether an update selects a command handler.
///
/// The rules are:
///
/// * only `message` and `edited_message` updates are considered;
/// * the text must start with `/` at byte 0;
/// * the command name is case-insensitive and may carry one `@username`
///   suffix, which must match the bot's own username.
#[must_use]
pub fn command_for(update: &Update, bot_username: &str) -> Option<Command> {
    let message = update.command_message()?;
    let (name, target) = parse_command(message.text.as_deref()?)?;

    if let Some(target) = target
        && !target.eq_ignore_ascii_case(bot_username)
    {
        return None;
    }

    if name.eq_ignore_ascii_case("start") {
        Some(Command::Start)
    } else if name.eq_ignore_ascii_case("help") {
        Some(Command::Help)
    } else {
        None
    }
}

/// Split `/name@target` into its parts, following Telegram's command grammar.
///
/// The command name is the run of ASCII letters, digits and underscores right
/// after the slash; an optional `@target` follows.  Trailing punctuation is
/// not part of the command, matching the `bot_command` entity Telegram
/// attaches to the message.
fn parse_command(text: &str) -> Option<(&str, Option<&str>)> {
    let rest = text.strip_prefix('/')?;

    let name_length = command_chars(rest);
    if name_length == 0 {
        return None;
    }
    let (name, after_name) = rest.split_at(name_length);

    let target = after_name
        .strip_prefix('@')
        .map(|tail| &tail[..command_chars(tail)]);

    Some((name, target))
}

/// Number of bytes in `text` that can belong to a bot command token.
fn command_chars(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        .count()
}

#[cfg(test)]
mod tests;
