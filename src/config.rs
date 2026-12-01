//! Runtime configuration.
//!
//! The legacy bot reads a single environment variable, `BOT_TOKEN`, after
//! calling `python-dotenv`'s `load_dotenv()`.  This module reproduces that
//! contract: a `.env` file in the working directory is loaded when present,
//! existing environment variables win over the file, and a missing or empty
//! token refuses to start the process.

use std::env;
use std::fmt;

/// Environment variable that holds the Telegram bot token.
pub const BOT_TOKEN_VAR: &str = "BOT_TOKEN";

/// A validated, non-empty Telegram bot token.
///
/// The token is deliberately wrapped so that it never leaks through
/// `Debug` output or log lines:
///
/// ```
/// # use oiwa::config::BotToken;
/// let token = BotToken::new("123:secret").unwrap();
/// assert_eq!(format!("{token:?}"), "BotToken(<redacted>)");
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct BotToken(String);

impl BotToken {
    /// Wrap a token, rejecting values that cannot possibly work.
    ///
    /// Empty values are rejected.  The legacy bot's `assert BOT_TOKEN is not
    /// None` accepted an empty string and failed later while building the
    /// Telegram application; both paths end in a non-zero exit.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if value.is_empty() {
            None
        } else {
            Some(Self(value))
        }
    }

    /// Borrow the raw token for the Bot API client.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for BotToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("BotToken(<redacted>)")
    }
}

/// Process-wide configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    bot_token: BotToken,
}

impl Config {
    /// Load `.env` (when present) and read the process environment.
    ///
    /// This mirrors `load_dotenv()` followed by `environ.get("BOT_TOKEN")`:
    /// variables already present in the environment are never overridden by
    /// the file.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::MissingBotToken`] when `BOT_TOKEN` is absent or
    /// empty.
    pub fn from_env() -> Result<Self, ConfigError> {
        // A missing or unreadable `.env` is not an error; the process may be
        // configured entirely through real environment variables.
        let _ = dotenvy::dotenv();

        Self::from_lookup(|key| env::var(key).ok())
    }

    /// Build a configuration from an injectable lookup function.
    ///
    /// ```
    /// # use oiwa::config::Config;
    /// let config = Config::from_lookup(|key| (key == "BOT_TOKEN").then(|| "1:abc".to_owned()));
    /// assert_eq!(config.unwrap().bot_token().as_str(), "1:abc");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::MissingBotToken`] when the lookup returns `None`
    /// or an empty value.
    pub fn from_lookup<F>(mut lookup: F) -> Result<Self, ConfigError>
    where
        F: FnMut(&str) -> Option<String>,
    {
        lookup(BOT_TOKEN_VAR)
            .and_then(BotToken::new)
            .map(|bot_token| Self { bot_token })
            .ok_or(ConfigError::MissingBotToken)
    }

    /// The Telegram bot token.
    #[must_use]
    pub fn bot_token(&self) -> &BotToken {
        &self.bot_token
    }
}

/// Reasons startup can be refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// `BOT_TOKEN` was absent or empty.
    MissingBotToken,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBotToken => formatter.write_str("Please set the environment variables"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_token_from_the_lookup() {
        let config = Config::from_lookup(|key| {
            assert_eq!(key, BOT_TOKEN_VAR);
            Some("12345:abcdef".to_owned())
        })
        .expect("token present");

        assert_eq!(config.bot_token().as_str(), "12345:abcdef");
    }

    #[test]
    fn rejects_a_missing_token() {
        let error = Config::from_lookup(|_| None).expect_err("missing token");
        assert_eq!(error, ConfigError::MissingBotToken);
        assert_eq!(error.to_string(), "Please set the environment variables");
    }

    #[test]
    fn rejects_an_empty_token() {
        assert_eq!(
            Config::from_lookup(|_| Some(String::new())),
            Err(ConfigError::MissingBotToken)
        );
    }

    #[test]
    fn keeps_whitespace_like_the_legacy_bot() {
        let config = Config::from_lookup(|_| Some(" \n".to_owned())).expect("non-empty");
        assert_eq!(config.bot_token().as_str(), " \n");
    }

    #[test]
    fn debug_output_redacts_the_token() {
        let token = BotToken::new("super-secret").expect("non-empty");
        assert_eq!(format!("{token:?}"), "BotToken(<redacted>)");
        assert!(!format!("{token:?}").contains("super-secret"));
    }
}
