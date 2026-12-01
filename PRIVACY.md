# Privacy Policy

**OiWA** is a Telegram bot that turns a phone number into a WhatsApp chat link.
This policy explains what the bot receives, what it does with it, and what it
does **not** do.

**Last updated:** 2 December 2026

## The short version

* The bot **does not store** your messages, phone numbers or Telegram profile.
* It processes each message in memory, replies, and forgets it.
* There are **no accounts, no database, no analytics, no ads and no tracking**.
* Tapping **🔗 Open chat** leaves Telegram and opens WhatsApp, which is operated
  by Meta and governed by its own privacy policy.

## Scope

This policy covers the OiWA bot operated by the maintainer of this repository,
and the source code published here. The code is free software (GPL-3.0-only);
if you use a copy hosted by someone else, that operator is responsible for the
data it handles and should publish its own policy.

## What the bot receives

Telegram delivers updates to the bot through the Telegram Bot API. For a
message sent to OiWA, that includes:

| Data | Why it is used | Retained? |
| ---- | -------------- | --------- |
| Telegram user ID, first and last name, username | To greet you by name in the `/start` reply | No |
| Chat ID | To send the reply back to the right chat | No |
| Message text (the phone number, `/start`, `/help`, or anything else) | To validate the number and build the WhatsApp link | No |
| Update ID | To acknowledge updates while long-polling | No |

The bot only handles text messages. Other message types (photos, stickers,
files) are ignored and not processed.

## What the bot does not collect

* No contact list or address book access — Telegram bots cannot read your phone
  contacts.
* No location, device identifiers, IP-based profiling or cookies.
* No analytics, telemetry, advertising or fingerprinting.
* No user accounts, profiles, usage history or statistics.
* No third-party SDKs beyond the Telegram Bot API itself.

## How the data is used

The phone number you send is validated locally using bundled libphonenumber
metadata and converted to E.164 format. The bot then replies with a message and
an inline button whose URL is:

```
https://api.whatsapp.com/send?phone=<number>&text=
```

That is the entire purpose. The number is not used for anything else.

## Storage and retention

The bot keeps **no persistent state**. There is no database, no file cache and
no persistent volume in the container. Each update is held in process memory
only for as long as it takes to produce a reply and is then discarded.

Operational logs go to standard error on the hosting server. They contain the
startup line and error details from the network or Telegram API; the bot's code
does not log the content of the messages you send.

The messages you send still exist in your Telegram chat, and Telegram retains
them according to its own policy — deleting the chat removes them from your
side.

## Third parties

* **Telegram** — every message you send to the bot passes through Telegram's
  servers. Telegram's [Privacy Policy](https://telegram.org/privacy) applies.
* **WhatsApp / Meta** — when you tap **🔗 Open chat**, the app opens a link on
  `api.whatsapp.com` that contains the phone number. Meta receives that number
  and handles it under the [WhatsApp Privacy Policy](https://www.whatsapp.com/legal/privacy-policy).
  The bot itself never contacts WhatsApp and does not know whether you tapped
  the link.
* **Hosting provider** — the server running the bot may keep its own
  infrastructure or access logs, under the provider's policy.
* No other third parties receive data from the bot.

## Security

The bot talks to the Telegram API over HTTPS, keeps its token in an environment
variable, runs as an unprivileged user in a minimal static container, and
exposes no inbound ports. No service can promise perfect security, so avoid
sending anything you would not want to appear in a chat.

## Children

The bot is not directed at children. Use it only if you meet the minimum age in
Telegram's Terms of Service for your country (13+, or 16+ in the EEA and the
UK).

## Your rights

Because the bot stores nothing, there is no stored data to access, correct,
export or delete. You can stop any further processing at any time by deleting
the chat with the bot, blocking it, or revoking its access in Telegram.

If GDPR or a similar law applies where you live, the processing described above
relies on performing the service you requested (Art. 6(1)(b)) and on the
legitimate interest in running a small, secure bot (Art. 6(1)(f)). You can
contact the maintainer with any question or objection.

## Changes

If this policy changes, the date at the top and this file's git history will be
updated. Material changes will also be announced in the repository.

## Contact

* GitHub: [github.com/amr3k/OiWA-rs/issues](https://github.com/amr3k/OiWA-rs/issues)
* Email: [12211826+amr3k@users.noreply.github.com](mailto:12211826+amr3k@users.noreply.github.com)
  (GitHub's private relay address; it reaches the maintainer without exposing a
  personal inbox)
