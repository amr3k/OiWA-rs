#![forbid(unsafe_code)]
#![deny(missing_docs)]

//! OiWA binary entry point.
//!
//! Startup sequence, mirroring the legacy `main.py`:
//!
//! 1. Install the logger (debug level, Python-compatible format).
//! 2. Load `.env` and read `BOT_TOKEN`; missing values exit with status 1.
//! 3. Call `getMe` to learn the bot username, like `Application.initialize`.
//! 4. Call `deleteWebhook`, like python-telegram-bot's polling bootstrap.
//! 5. Long-poll `getUpdates` forever and dispatch each update.
//!
//! There is no async runtime and no worker pool: a single blocking thread is
//! enough for a chat bot that spends its time waiting on Telegram.

use std::process::ExitCode;

use oiwa::bot::Bot;
use oiwa::config::Config;
use oiwa::logging;
use oiwa::random::Rng;
use oiwa::telegram::{BotApi, HttpBot, Poller, polling};

fn main() -> ExitCode {
    logging::init();

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Start the bot, returning only when startup fails.
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env()?;

    let api = HttpBot::new(config.bot_token().as_str());
    let me = api.get_me()?;
    // python-telegram-bot's polling bootstrap always clears a previously set
    // webhook; without this, getUpdates would fail with 409 Conflict.
    api.delete_webhook()?;
    let username = me.username.unwrap_or_default();

    log::info!("Application started");

    let bot = Bot::new(api, username, Rng::from_entropy());
    let mut poller = Poller::with_default_timeout(bot);

    polling::run(&mut poller)
}
