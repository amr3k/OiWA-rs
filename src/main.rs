use teloxide::prelude::*;

#[tokio::main]
async fn main() {
    pretty_env_logger::init();
    log::info!("Starting throw dice bot...");

    let bot = Bot::from_env().expect("TELEGRAM_BOT_TOKEN env var is not set");
    Command::repl(bot, answer).await;
}


#[derive(BotCommands, Clone)]
#[command(rename_rule = "lowercase", description = "These commands are supported:")]
enum Command {
    #[command(description = "display this text.")]
    Help,
}

async fn answer(bot: Bot, msg: Message, cmd: Command) -> ResponseResult<()> {
    match cmd {
        Command::Help => {
            let message = format!("Hello {} 👋🏻<br>Please send a phone number you want to chat with including international code", msg.from.first_name);
            bot.send_message(msg.chat.id,  message).await?},
    };

    Ok(())
}
