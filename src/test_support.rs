//! Recording test double for [`crate::telegram::BotApi`].
//!
//! Compiled only for unit tests.  Every call is appended to `calls`, and the
//! fail flags make individual endpoints return representative Telegram
//! errors without any network access.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

use crate::telegram::{ApiError, BotApi, Chat, ChatAction, Message, SendMessage, Update, User};

/// One recorded Bot API call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// `getMe`
    GetMe,
    /// `deleteWebhook`
    DeleteWebhook,
    /// `getUpdates`
    GetUpdates {
        /// Acknowledged offset.
        offset: Option<i64>,
        /// Long-poll timeout.
        timeout: Duration,
    },
    /// `sendMessage`
    SendMessage(SendMessage),
    /// `sendChatAction`
    SendChatAction {
        /// Destination chat.
        chat_id: i64,
        /// Requested action.
        action: ChatAction,
    },
}

/// A [`BotApi`] that records calls and replays scripted updates.
#[derive(Debug)]
pub struct MockApi {
    /// Every call, in order.
    pub calls: RefCell<Vec<Call>>,
    /// One batch of updates per `getUpdates` call.
    pub updates: RefCell<VecDeque<Vec<Update>>>,
    /// Make `getMe` fail.
    pub fail_get_me: Cell<bool>,
    /// Make `deleteWebhook` fail.
    pub fail_delete_webhook: Cell<bool>,
    /// Make `getUpdates` fail.
    pub fail_updates: Cell<bool>,
    /// Make `sendMessage` fail.
    pub fail_send: Cell<bool>,
    /// Make `sendChatAction` fail.
    pub fail_chat_action: Cell<bool>,
    /// Username reported by `getMe`.
    pub username: Option<String>,
    /// Number of `getUpdates` calls made so far.
    pub polls: Cell<usize>,
    /// Panic once this many `getUpdates` calls have been made (test escape
    /// hatch for the otherwise infinite polling loop).
    pub polls_before_panic: Cell<Option<usize>>,
}

impl Default for MockApi {
    fn default() -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            updates: RefCell::new(VecDeque::new()),
            fail_get_me: Cell::new(false),
            fail_delete_webhook: Cell::new(false),
            fail_updates: Cell::new(false),
            fail_send: Cell::new(false),
            fail_chat_action: Cell::new(false),
            username: Some("OiWA_bot".to_owned()),
            polls: Cell::new(0),
            polls_before_panic: Cell::new(None),
        }
    }
}

impl MockApi {
    /// An API double with no scripted updates and no failures.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot of every recorded call.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    fn push(&self, call: Call) {
        self.calls.borrow_mut().push(call);
    }
}

impl BotApi for MockApi {
    fn get_me(&self) -> Result<User, ApiError> {
        self.push(Call::GetMe);
        if self.fail_get_me.get() {
            return Err(ApiError::Transport("getMe failed".to_owned()));
        }

        Ok(User {
            id: 1,
            is_bot: true,
            first_name: "OiWA".to_owned(),
            last_name: None,
            username: self.username.clone(),
        })
    }

    fn delete_webhook(&self) -> Result<(), ApiError> {
        self.push(Call::DeleteWebhook);
        if self.fail_delete_webhook.get() {
            return Err(ApiError::Telegram {
                code: 401,
                description: "Unauthorized".to_owned(),
            });
        }

        Ok(())
    }

    fn get_updates(&self, offset: Option<i64>, timeout: Duration) -> Result<Vec<Update>, ApiError> {
        self.push(Call::GetUpdates { offset, timeout });

        let polls = self.polls.get() + 1;
        self.polls.set(polls);
        if let Some(limit) = self.polls_before_panic.get()
            && polls > limit
        {
            panic!("mock poll limit reached");
        }

        if self.fail_updates.get() {
            return Err(ApiError::Transport("poll failed".to_owned()));
        }

        Ok(self.updates.borrow_mut().pop_front().unwrap_or_default())
    }

    fn send_message(&self, message: &SendMessage) -> Result<Message, ApiError> {
        self.push(Call::SendMessage(message.clone()));
        if self.fail_send.get() {
            return Err(ApiError::Telegram {
                code: 400,
                description: "Bad Request: chat not found".to_owned(),
            });
        }

        Ok(Message {
            message_id: 1,
            from: None,
            chat: Chat {
                id: message.chat_id,
            },
            text: Some(message.text.clone()),
        })
    }

    fn send_chat_action(&self, chat_id: i64, action: ChatAction) -> Result<(), ApiError> {
        self.push(Call::SendChatAction { chat_id, action });
        if self.fail_chat_action.get() {
            return Err(ApiError::Telegram {
                code: 400,
                description: "Bad Request: chat not found".to_owned(),
            });
        }

        Ok(())
    }
}
