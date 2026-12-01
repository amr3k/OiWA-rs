//! Blocking HTTP implementation of [`BotApi`].
//!
//! Uses `ureq` with rustls and the bundled `webpki-roots` trust store, so the
//! release binary is fully static: no OpenSSL, no system CA bundle, no async
//! runtime.  One process, one thread, one connection pool.
//!
//! The bot token appears in the request URL (`/bot<token>/<method>`), so this
//! module never logs URLs and scrubs the token out of transport errors.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ureq::Agent;

use crate::telegram::api::{ApiError, BotApi, ChatAction, SendMessage};
use crate::telegram::model::{Message, Update, User};

/// Connection and read timeouts.  The response timeout is deliberately
/// larger than the long-poll timeout so a quiet chat is not an error.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Extra slack added on top of the long-poll timeout for the response.
const LONG_POLL_SLACK: Duration = Duration::from_secs(20);

/// Telegram API base URL.
const DEFAULT_API_BASE: &str = "https://api.telegram.org";

/// The production Telegram client.
#[derive(Debug)]
pub struct HttpBot {
    agent: Agent,
    base_url: String,
    token: String,
}

impl HttpBot {
    /// Build a client for `token`, pointed at `https://api.telegram.org`.
    #[must_use]
    pub fn new(token: &str) -> Self {
        Self::with_base_url(token, DEFAULT_API_BASE)
    }

    /// Build a client against an alternate API base (useful for local tests).
    #[must_use]
    pub fn with_base_url(token: &str, base_url: &str) -> Self {
        let agent: Agent = Agent::config_builder()
            // Telegram reports API failures with 4xx/5xx plus a JSON body.
            .http_status_as_error(false)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_send_request(Some(REQUEST_TIMEOUT))
            .timeout_send_body(Some(REQUEST_TIMEOUT))
            .timeout_recv_response(Some(
                crate::telegram::polling::DEFAULT_LONG_POLL_TIMEOUT + LONG_POLL_SLACK,
            ))
            .timeout_recv_body(Some(LONG_POLL_SLACK))
            .build()
            .into();

        Self {
            agent,
            base_url: format!("{base_url}/bot{token}"),
            token: token.to_owned(),
        }
    }

    /// Issue a Bot API call and decode its `result` field.
    fn call<T, B>(&self, method: &str, body: &B) -> Result<T, ApiError>
    where
        T: DeserializeOwned,
        B: Serialize,
    {
        let url = format!("{}/{}", self.base_url, method);

        let mut response = self
            .agent
            .post(&url)
            .send_json(body)
            .map_err(|error| ApiError::Transport(self.sanitize(error.to_string())))?;

        let bytes = response
            .body_mut()
            .read_to_vec()
            .map_err(|error| ApiError::Protocol(self.sanitize(error.to_string())))?;

        decode_envelope(&bytes)
    }

    /// Remove the bot token from a diagnostic string.
    fn sanitize(&self, message: String) -> String {
        message.replace(&self.token, "<redacted>")
    }
}

impl BotApi for HttpBot {
    fn get_me(&self) -> Result<User, ApiError> {
        self.call("getMe", &EmptyRequest {})
    }

    fn delete_webhook(&self) -> Result<(), ApiError> {
        let deleted: bool = self.call("deleteWebhook", &EmptyRequest {})?;
        if deleted {
            Ok(())
        } else {
            Err(ApiError::Protocol(
                "deleteWebhook returned false".to_owned(),
            ))
        }
    }

    fn get_updates(&self, offset: Option<i64>, timeout: Duration) -> Result<Vec<Update>, ApiError> {
        let seconds = u32::try_from(timeout.as_secs()).unwrap_or(u32::MAX);
        self.call(
            "getUpdates",
            &GetUpdates {
                offset,
                timeout: seconds,
            },
        )
    }

    fn send_message(&self, message: &SendMessage) -> Result<Message, ApiError> {
        self.call("sendMessage", message)
    }

    fn send_chat_action(&self, chat_id: i64, action: ChatAction) -> Result<(), ApiError> {
        let request = SendChatAction { chat_id, action };
        let sent: bool = self.call("sendChatAction", &request)?;
        if sent {
            Ok(())
        } else {
            Err(ApiError::Protocol(
                "sendChatAction returned false".to_owned(),
            ))
        }
    }
}

#[derive(Debug, Serialize)]
struct EmptyRequest {}

#[derive(Debug, Serialize)]
struct GetUpdates {
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<i64>,
    timeout: u32,
}

#[derive(Debug, Serialize)]
struct SendChatAction {
    chat_id: i64,
    action: ChatAction,
}

/// The common `{ "ok": ..., "result": ... }` envelope.
#[derive(Debug, Deserialize)]
struct Envelope<T> {
    #[serde(default)]
    ok: bool,
    result: Option<T>,
    #[serde(default)]
    error_code: Option<u16>,
    #[serde(default)]
    description: Option<String>,
}

impl<T> Envelope<T> {
    fn into_result(self) -> Result<T, ApiError> {
        if !self.ok {
            return Err(ApiError::Telegram {
                code: self.error_code.unwrap_or(0),
                description: self
                    .description
                    .unwrap_or_else(|| "Unknown Telegram error".to_owned()),
            });
        }

        self.result
            .ok_or_else(|| ApiError::Protocol("Telegram response is missing 'result'".to_owned()))
    }
}

/// Decode one Bot API response body.
fn decode_envelope<T: DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    let envelope: Envelope<T> = serde_json::from_slice(body)
        .map_err(|error| ApiError::Protocol(format!("invalid Bot API response: {error}")))?;

    envelope.into_result()
}

#[cfg(test)]
mod tests;
