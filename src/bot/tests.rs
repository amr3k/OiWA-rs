//! Unit tests for the dispatcher.
//!
//! Kept in a separate file so both the implementation and the tests stay
//! well below the 400-LOC file budget.

use super::*;

use crate::telegram::Chat;
use crate::test_support::{Call, MockApi};

fn user(first: &str, last: Option<&str>) -> crate::telegram::User {
    crate::telegram::User {
        id: 1,
        is_bot: false,
        first_name: first.to_owned(),
        last_name: last.map(ToOwned::to_owned),
        username: Some("amr".to_owned()),
    }
}

fn message(text: &str) -> Message {
    Message {
        message_id: 10,
        from: Some(user("Amr", Some("A"))),
        chat: Chat { id: 42 },
        text: Some(text.to_owned()),
    }
}

fn update(text: &str) -> Update {
    Update {
        update_id: 1,
        message: Some(message(text)),
        ..Update::default()
    }
}

fn bot() -> Bot<MockApi> {
    Bot::new(MockApi::new(), "OiWA_bot", Rng::from_seed(5))
}

fn sent(bot: &Bot<MockApi>) -> Vec<SendMessage> {
    bot.api()
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::SendMessage(message) => Some(message),
            _ => None,
        })
        .collect()
}

#[test]
fn start_greets_by_full_name() {
    let mut bot = bot();
    bot.handle_update(&update("/start"));

    assert_eq!(
        sent(&bot),
        vec![SendMessage::new(
            42,
            "Hello Amr A 👋🏻\nPlease send a phone number you want to chat with"
        )]
    );
}

#[test]
fn start_without_a_last_name_uses_the_first_name_only() {
    let mut bot = bot();
    let mut update = update("/start");
    update.message.as_mut().unwrap().from = Some(user("Amr", None));
    bot.handle_update(&update);

    assert_eq!(
        sent(&bot)[0].text,
        "Hello Amr 👋🏻\nPlease send a phone number you want to chat with"
    );
}

#[test]
fn help_uses_html_parse_mode() {
    let mut bot = bot();
    bot.handle_update(&update("/help"));

    assert_eq!(
        sent(&bot),
        vec![SendMessage::new(42, HELP_REPLY).parse_mode(ParseMode::Html)]
    );
}

#[test]
fn commands_are_case_insensitive() {
    let mut bot = bot();
    bot.handle_update(&update("/START"));

    assert_eq!(sent(&bot).len(), 1);
    assert!(sent(&bot)[0].text.starts_with("Hello Amr A"));
}

#[test]
fn commands_accept_the_bot_username_suffix() {
    let mut bot = bot();
    bot.handle_update(&update("/help@OiWA_bot"));

    assert_eq!(sent(&bot)[0].text, HELP_REPLY);
}

#[test]
fn commands_for_another_bot_fall_through_to_the_text_handler() {
    let mut bot = bot();
    bot.handle_update(&update("/help@OtherBot"));

    let messages = sent(&bot);
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].text, WRONG_NUMBER_REPLY);

    // The typing action runs before the reply.
    assert!(matches!(
        bot.api().calls()[0],
        Call::SendChatAction {
            action: ChatAction::Typing,
            ..
        }
    ));
}

#[test]
fn unknown_commands_reply_with_wrong_number() {
    let mut bot = bot();
    bot.handle_update(&update("/unknown"));

    assert_eq!(sent(&bot)[0].text, WRONG_NUMBER_REPLY);
}

#[test]
fn command_grammar_matches_telegram_entities() {
    assert_eq!(parse_command("/start"), Some(("start", None)));
    assert_eq!(
        parse_command("/start@OiWA_bot"),
        Some(("start", Some("OiWA_bot")))
    );
    assert_eq!(parse_command("/start extra"), Some(("start", None)));
    assert_eq!(parse_command("/start$"), Some(("start", None)));
    assert_eq!(
        parse_command("/start@bot@extra"),
        Some(("start", Some("bot")))
    );
    assert_eq!(parse_command("/"), None);
    assert_eq!(parse_command("/ start"), None);
    assert_eq!(parse_command("hello"), None);
    assert_eq!(parse_command(""), None);
}

#[test]
fn command_detection_requires_a_leading_slash() {
    assert_eq!(command_for(&update("start"), "OiWA_bot"), None);
    assert_eq!(
        command_for(&update("/start"), "OiWA_bot"),
        Some(Command::Start)
    );
    assert_eq!(
        command_for(&update("/start@OiWA_bot"), "OiWA_bot"),
        Some(Command::Start)
    );
    assert_eq!(command_for(&update("/start@other"), "OiWA_bot"), None);
}

#[test]
fn channel_posts_cannot_trigger_commands() {
    let mut channel = update("/start");
    channel.channel_post = channel.message.take();

    assert_eq!(command_for(&channel, "OiWA_bot"), None);

    let mut bot = bot();
    bot.handle_update(&channel);

    // Falls through to the text handler, exactly like filters.TEXT did.
    assert_eq!(sent(&bot)[0].text, WRONG_NUMBER_REPLY);
}

#[test]
fn command_helpers_ignore_updates_without_a_command_message() {
    let bot = bot();
    let mut channel = update("/start");
    channel.channel_post = channel.message.take();

    bot.handle_start(&channel);
    bot.handle_help(&channel);

    assert!(sent(&bot).is_empty());
}

#[test]
fn start_without_a_sender_logs_and_does_not_reply() {
    let mut bot = bot();
    let mut update = update("/start");
    update.message.as_mut().unwrap().from = None;
    bot.handle_update(&update);

    assert!(sent(&bot).is_empty());
}

#[test]
fn valid_numbers_get_a_greeting_and_a_whatsapp_button() {
    let mut bot = bot();
    bot.handle_update(&update("+44 7419 651046"));

    let messages = sent(&bot);
    assert_eq!(messages.len(), 1);
    assert!(greetings::GREETINGS.contains(&messages[0].text.as_str()));

    let markup = messages[0].reply_markup.as_ref().expect("keyboard");
    assert_eq!(
        markup.inline_keyboard,
        vec![vec![InlineKeyboardButton::url(
            "🔗 Open chat",
            "https://api.whatsapp.com/send?phone=447419651046&text="
        )]]
    );
    assert_eq!(messages[0].parse_mode, None);
}

#[test]
fn double_zero_prefix_reaches_the_same_link() {
    let mut bot = bot();
    bot.handle_update(&update("0044 7419 651046"));

    let messages = sent(&bot);
    let markup = messages[0].reply_markup.as_ref().unwrap();
    assert_eq!(
        markup.inline_keyboard[0][0].url,
        "https://api.whatsapp.com/send?phone=447419651046&text="
    );
}

#[test]
fn invalid_numbers_get_the_wrong_number_reply() {
    let mut bot = bot();
    bot.handle_update(&update("not a number"));

    assert_eq!(sent(&bot), vec![SendMessage::new(42, WRONG_NUMBER_REPLY)]);
}

#[test]
fn non_text_and_empty_text_are_ignored() {
    let mut bot = bot();

    let mut empty = update("");
    bot.handle_update(&empty);

    empty.message.as_mut().unwrap().text = None;
    bot.handle_update(&empty);

    bot.handle_update(&Update::default());

    assert!(bot.api().calls().is_empty());
}

#[test]
fn edited_messages_are_handled() {
    let mut bot = bot();
    let mut edited = update("/help");
    edited.edited_message = edited.message.take();
    bot.handle_update(&edited);

    assert_eq!(sent(&bot)[0].text, HELP_REPLY);
}

#[test]
fn a_failed_typing_action_aborts_the_reply() {
    let api = MockApi::new();
    api.fail_chat_action.set(true);
    let mut bot = Bot::new(api, "OiWA_bot", Rng::from_seed(5));

    bot.handle_update(&update("+44 7419 651046"));

    assert!(sent(&bot).is_empty());
    assert_eq!(bot.api().calls().len(), 1);
}

#[test]
fn a_failed_message_is_logged_not_retried() {
    let api = MockApi::new();
    api.fail_send.set(true);
    let mut bot = Bot::new(api, "OiWA_bot", Rng::from_seed(5));

    bot.handle_update(&update("+44 7419 651046"));

    // One typing action, one attempted message, no retry.
    assert_eq!(
        bot.api()
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::SendMessage(_)))
            .count(),
        1
    );
}

#[test]
fn greeting_choice_is_deterministic() {
    let mut first = bot();
    let mut second = bot();
    first.handle_update(&update("+44 7419 651046"));
    second.handle_update(&update("+44 7419 651046"));

    assert_eq!(sent(&first)[0].text, sent(&second)[0].text);
}
