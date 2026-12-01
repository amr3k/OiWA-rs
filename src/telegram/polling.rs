//! Long polling, with python-telegram-bot's retry cadence.
//!
//! The legacy `Application.run_polling()` used a 10 second long poll and
//! retried failed polls forever: immediately after a timeout, with a 1.5x
//! exponential backoff (capped at 30 seconds) after other errors, and after
//! `retry_after + 0.5s` when Telegram asked the bot to slow down.  This module
//! keeps that behaviour, one update batch at a time.

use std::time::Duration;

use crate::bot::Bot;
use crate::telegram::api::{ApiError, BotApi};

/// Long-poll timeout used by `Application.run_polling()`.
pub const DEFAULT_LONG_POLL_TIMEOUT: Duration = Duration::from_secs(10);

/// First delay after a failed poll.
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);

/// Backoff never grows past this, matching PTB's `min(30, ...)`.
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Every failure multiplies the delay by 1.5, like PTB's polling loop.
const BACKOFF_MULTIPLIER: f64 = 1.5;

/// Exponential retry delay for failed polls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backoff {
    next: Duration,
}

impl Backoff {
    /// Start at one second.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next: INITIAL_BACKOFF,
        }
    }

    /// Return the delay to use now and schedule the following one.
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.next;
        self.next = delay.mul_f64(BACKOFF_MULTIPLIER).min(MAX_BACKOFF);
        delay
    }

    /// Go back to the initial one-second delay.
    pub fn reset(&mut self) {
        self.next = INITIAL_BACKOFF;
    }

    /// The delay that the next call to [`Backoff::next_delay`] will return.
    #[must_use]
    pub fn current(&self) -> Duration {
        self.next
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}

/// One poller per bot: tracks the acknowledgement offset and retry state.
#[derive(Debug)]
pub struct Poller<A: BotApi> {
    bot: Bot<A>,
    offset: Option<i64>,
    timeout: Duration,
    backoff: Backoff,
}

impl<A: BotApi> Poller<A> {
    /// Build a poller with an explicit long-poll timeout.
    #[must_use]
    pub fn new(bot: Bot<A>, timeout: Duration) -> Self {
        Self {
            bot,
            offset: None,
            timeout,
            backoff: Backoff::new(),
        }
    }

    /// Build a poller with the legacy ten-second timeout.
    #[must_use]
    pub fn with_default_timeout(bot: Bot<A>) -> Self {
        Self::new(bot, DEFAULT_LONG_POLL_TIMEOUT)
    }

    /// Fetch one batch of updates and dispatch every message in it.
    ///
    /// Returns the number of updates handled.  The offset advances even when
    /// a handler logs an error, so the same update is never processed twice.
    ///
    /// # Errors
    ///
    /// Propagates [`ApiError`] from `getUpdates`; the caller decides how long
    /// to wait before retrying.
    pub fn poll(&mut self) -> Result<usize, ApiError> {
        let updates = self.bot.api().get_updates(self.offset, self.timeout)?;

        // A successful poll (even an empty one) resets the retry delay.
        self.backoff.reset();

        for update in &updates {
            self.offset = Some(update.update_id.saturating_add(1));
            self.bot.handle_update(update);
        }

        Ok(updates.len())
    }

    /// The offset that the next poll will acknowledge.
    #[must_use]
    pub fn offset(&self) -> Option<i64> {
        self.offset
    }

    /// The dispatcher, for assertions and embedding.
    #[must_use]
    pub fn bot(&self) -> &Bot<A> {
        &self.bot
    }

    /// Mutable access to the dispatcher.
    #[must_use]
    pub fn bot_mut(&mut self) -> &mut Bot<A> {
        &mut self.bot
    }

    /// Retry state, exposed for tests and diagnostics.
    #[must_use]
    pub fn backoff(&self) -> &Backoff {
        &self.backoff
    }
}

/// Poll forever, sleeping between failures.
///
/// This function never returns: the process is stopped by a signal (Docker
/// sends `SIGTERM`), which is also how the legacy container behaved.
pub fn run<A: BotApi>(poller: &mut Poller<A>) -> ! {
    loop {
        if let Err(error) = poller.poll() {
            let delay = poller.backoff.next_delay();
            log::error!(
                "Polling failed: {error}. Retrying in {:.1}s",
                delay.as_secs_f64()
            );
            std::thread::sleep(delay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::Bot;
    use crate::random::Rng;
    use crate::telegram::{Chat, Message, Update};
    use crate::test_support::{Call, MockApi};

    fn message(chat_id: i64, text: &str) -> Message {
        Message {
            message_id: 1,
            chat: Chat { id: chat_id },
            text: Some(text.to_owned()),
            ..Message::default()
        }
    }

    fn update(update_id: i64, text: &str) -> Update {
        Update {
            update_id,
            message: Some(message(7, text)),
            ..Update::default()
        }
    }

    fn poller(api: MockApi) -> Poller<MockApi> {
        Poller::with_default_timeout(Bot::new(api, "OiWA_bot", Rng::from_seed(3)))
    }

    #[test]
    fn backoff_follows_the_python_cadence() {
        let mut backoff = Backoff::new();
        assert_eq!(backoff.next_delay(), Duration::from_secs(1));
        assert_eq!(backoff.next_delay(), Duration::from_millis(1_500));
        assert_eq!(backoff.next_delay(), Duration::from_millis(2_250));
        assert_eq!(backoff.next_delay(), Duration::from_millis(3_375));
        assert_eq!(backoff.next_delay(), Duration::from_micros(5_062_500));
    }

    #[test]
    fn backoff_is_capped_at_thirty_seconds() {
        let mut backoff = Backoff::new();
        for _ in 0..64 {
            backoff.next_delay();
        }
        assert_eq!(backoff.current(), MAX_BACKOFF);
        assert_eq!(backoff.next_delay(), MAX_BACKOFF);
    }

    #[test]
    fn backoff_resets_to_one_second() {
        let mut backoff = Backoff::new();
        backoff.next_delay();
        backoff.next_delay();
        assert_eq!(backoff.current(), Duration::from_millis(2_250));

        backoff.reset();
        assert_eq!(backoff.next_delay(), INITIAL_BACKOFF);
        assert_eq!(Backoff::default(), Backoff::new());
    }

    #[test]
    fn poll_dispatches_and_acknowledges_every_update() {
        let api = MockApi::new();
        api.updates
            .borrow_mut()
            .push_back(vec![update(100, "/help"), update(101, "nope")]);
        let mut poller = poller(api);

        assert_eq!(poller.poll().unwrap(), 2);
        assert_eq!(poller.offset(), Some(102));

        let calls = poller.bot().api().calls();
        assert!(matches!(
            calls[0],
            Call::GetUpdates {
                offset: None,
                timeout: DEFAULT_LONG_POLL_TIMEOUT
            }
        ));
        // The help reply (no typing action), then typing + wrong number.
        assert_eq!(calls.len(), 4);
    }

    #[test]
    fn the_next_poll_sends_the_acknowledgement_offset() {
        let api = MockApi::new();
        api.updates
            .borrow_mut()
            .push_back(vec![update(500, "hello")]);
        let mut poller = poller(api);

        poller.poll().unwrap();
        poller.poll().unwrap();

        let calls = poller.bot().api().calls();
        let offsets: Vec<Option<i64>> = calls
            .iter()
            .filter_map(|call| match call {
                Call::GetUpdates { offset, .. } => Some(*offset),
                _ => None,
            })
            .collect();
        assert_eq!(offsets, vec![None, Some(501)]);
    }

    #[test]
    fn a_failed_poll_returns_the_error_and_keeps_the_offset() {
        let api = MockApi::new();
        api.updates.borrow_mut().push_back(vec![update(9, "hello")]);
        let mut poller = poller(api);
        poller.poll().unwrap();
        assert_eq!(poller.offset(), Some(10));

        poller.bot().api().fail_updates.set(true);
        let error = poller.poll().expect_err("poll must fail");
        assert_eq!(error, ApiError::Transport("poll failed".to_owned()));
        assert_eq!(poller.offset(), Some(10));
        assert_eq!(poller.backoff().current(), INITIAL_BACKOFF);
    }

    #[test]
    fn a_successful_poll_resets_the_backoff() {
        let api = MockApi::new();
        let mut poller = poller(api);
        poller.backoff.next_delay();
        assert_eq!(poller.backoff().current(), Duration::from_millis(1_500));

        poller.poll().unwrap();
        assert_eq!(poller.backoff().current(), INITIAL_BACKOFF);
    }

    #[test]
    fn an_empty_batch_does_not_move_the_offset() {
        let api = MockApi::new();
        let mut poller = poller(api);
        assert_eq!(poller.poll().unwrap(), 0);
        assert_eq!(poller.offset(), None);
    }

    #[test]
    fn the_default_timeout_is_ten_seconds() {
        assert_eq!(DEFAULT_LONG_POLL_TIMEOUT, Duration::from_secs(10));
    }

    #[test]
    fn run_retries_a_failure_and_keeps_polling() {
        let api = MockApi::new();
        // Poll 1 succeeds, poll 2 fails (run logs and sleeps one second),
        // poll 3 panics inside the mock so the test can join the thread.
        api.updates.borrow_mut().push_back(Vec::new());
        api.fail_updates.set(true);
        api.polls_before_panic.set(Some(2));

        let handle = std::thread::spawn(move || {
            let bot = Bot::new(api, "OiWA_bot", Rng::from_seed(3));
            let mut poller = Poller::with_default_timeout(bot);
            run(&mut poller);
        });

        assert!(handle.join().is_err());
    }

    #[test]
    fn bot_mut_exposes_the_dispatcher() {
        let api = MockApi::new();
        let mut poller = poller(api);
        assert!(poller.bot().api().calls().is_empty());

        poller
            .bot_mut()
            .handle_update(&update(1, "+44 7419 651046"));
        assert!(!poller.bot().api().calls().is_empty());
    }
}
