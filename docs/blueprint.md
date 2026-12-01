# OiWA → Safe Rust: Architectural Blueprint

Migration of the Python 3.14 Telegram bot `OiWA` (`/Dev/Python/Bots/Telegram/oiwa`)
into a single static Rust binary. The behavioural contract is the legacy
`main.py`: same commands, same replies, same phone-number acceptance rules,
same WhatsApp deep link.

---

## 1. Codebase Audit, Legacy Census & Latent Bugs Discovered

### Census (`migration_telemetry.json`, phase `before`)

| Metric | Value |
| ------ | ----- |
| Source files | 1 (`main.py`) |
| Code LOC | 138 |
| Comment LOC | 2 (1.4%) |
| Largest file | 140 LOC |
| Maximum nesting depth | 6 |
| Average function length | 69 LOC |
| Raw pointer / memory hazards | 0 |
| Latent bugs logged | 6 |

The application is small but has no tests, no transport seam and two heavy
runtime dependencies (`python-telegram-bot` + `phonenumbers`). Its measured
footprint is **43.5 MB peak RSS** and **2,449 ms** for the 36,925-call
normalization workload.

### Latent bugs & quirks found (all logged in telemetry)

| # | Location | Finding | Rust handling |
| - | -------- | ------- | ------------- |
| 1 | `main.py:59-63` | `assert BOT_TOKEN is not None` is removed by `python -O`; empty tokens pass and fail later | `ConfigError` at startup, exit 1 |
| 2 | `main.py:132-143` | `send_chat_action` is outside `try/except`, so a failure aborts the reply | same ordering, error logged |
| 3 | `main.py:89-93` | `cmd_start` dereferences `effective_user` (absent for channel posts) | logged, no reply |
| 4 | `main.py:143` | `logging.error` uses the root logger and bypasses the `OiWA` formatter | all logs go through one logger |
| 5 | `main.py:168-174` | `filters.TEXT` also matches commands, so `/foo` gets "❌ Wrong number" | preserved intentionally |
| 6 | `main.py:136-143` | `RetryAfter` is swallowed as a `TelegramError`; the reply is dropped | preserved (no send retries) |

Additional non-behavioural findings: the bot token is embedded in Bot API URLs
that `httpx` logs at INFO (the Rust client never logs URLs and scrubs the
token from diagnostics), and `random.sample(GREATINGS, 1)[0]` allocates a list
for a single uniform choice.

---

## 2. Target Safe Rust Architecture & Module Graph

```
src/
├── main.rs              startup: logging → config → getMe → deleteWebhook → poll (54)
├── lib.rs               crate root, #![forbid(unsafe_code)]          (35)
├── config.rs            BOT_TOKEN + dotenv lookup, redacted token    (170)
├── logging.rs           Python-compatible stderr lines + UTC clock   (245)
├── phone.rs             libphonenumber → E.164 digits                (189)
├── greetings.rs         20 legacy greetings + uniform choice          (88)
├── random.rs            SplitMix64 PRNG, OS-seeded                    (195)
├── bot/mod.rs           command/text dispatch through the BotApi seam (220)
├── bot/tests.rs         dispatcher test matrix                        (309)
├── test_support.rs      recording BotApi mock (cfg(test))             (175)
└── telegram/
    ├── mod.rs           re-exports                                    (23)
    ├── model.rs         Update / Message / Chat / User                (248)
    ├── api.rs           BotApi trait, requests, ApiError              (244)
    ├── http.rs          ureq + rustls client, envelope decoding       (192)
    ├── http/tests.rs    local HTTP/1.1 server tests                   (287)
    └── polling.rs       deleteWebhook bootstrap, long poll, backoff   (332)
```

Every file stays under the 400-LOC target (largest: 332 lines), the crate roots carry
`#![forbid(unsafe_code)]`, and the only runtime dependencies are
`rlibphonenumber` (Apache-2.0), `ureq` + rustls, `serde`, `log` and `dotenvy`.

### Mapping table

| Legacy file & symbol | Target Rust module & type/fn | Transformation |
| -------------------- | ---------------------------- | -------------- |
| `main.py::CustomFormatter`, `logger` | `src/logging.rs::format_line` | same `%(asctime)s - OiWA - LEVEL - msg` shape, ANSI colours, stderr |
| `main.py::load_dotenv`, `BOT_TOKEN` | `src/config.rs::Config` | `.env` without overriding the environment; token type redacts `Debug` |
| `main.py::GREATINGS` | `src/greetings.rs::GREETINGS` | byte-identical strings |
| `main.py::normalize_phone_number` | `src/phone.rs::normalize` | `rlibphonenumber` 9.0.44, `00`→`+`, E.164 without `+` |
| `main.py::cmd_start` | `src/bot.rs::Bot::handle_start` | same greeting, same sender requirement |
| `main.py::cmd_help` | `src/bot.rs::Bot::handle_help` | same text, `parse_mode=HTML` |
| `main.py::main`, `phone_handler` | `src/bot.rs::Bot::handle_text` | typing action → validate → greeting + inline keyboard |
| `python-telegram-bot` `Application` | `src/telegram/{http,polling}.rs` | `deleteWebhook` bootstrap, blocking 10 s long poll, 1→1.5×→30 s backoff |
| `telegram.Update/Message/User` | `src/telegram/model.rs` | minimal serde models, unknown fields ignored |
| `random.sample(GREATINGS, 1)[0]` | `src/random.rs` + `greetings::choose` | SplitMix64, one uniform pick, no list allocation |

### Dispatch fidelity

* Startup performs `getMe` and `deleteWebhook` in the same order as
  python-telegram-bot's `initialize()` + polling bootstrap, so a leftover
  webhook cannot wedge `getUpdates` with a 409 Conflict.
* Handlers are evaluated in registration order (`/start`, `/help`, text) and at
  most one runs, matching `Application.process_update`.
* Commands require a leading `/` at byte 0, are case-insensitive, accept one
  `@username` suffix, and only match `message`/`edited_message` updates
  (`filters.UpdateType.MESSAGES`).
* The text handler uses `Update.effective_message` (message → edited_message →
  channel_post → edited_channel_post) and ignores empty text (`filters.TEXT`),
  so channel posts and unknown commands still get "❌ Wrong number".
* The typing action precedes validation and its failure aborts the reply, as in
  the Python handler.

---

## 3. API Ergonomics & Call-Site Modernisation

**Python** (`main.py`):

```python
def normalize_phone_number(raw_text: str) -> str | None:
    candidate = raw_text.strip()
    if candidate.startswith("00"):
        candidate = f"+{candidate[2:]}"
    if not candidate.startswith("+"):
        return None
    try:
        parsed = phonenumbers.parse(candidate, None)
    except NumberParseException:
        return None
    if not phonenumbers.is_valid_number(parsed):
        return None
    e164_number = phonenumbers.format_number(parsed, PhoneNumberFormat.E164)
    return e164_number[1:]
```

**Rust** (`src/phone.rs`):

```rust
pub fn normalize(raw_text: &str) -> Option<NormalizedPhoneNumber> {
    let candidate = raw_text.trim();
    let candidate: Cow<'_, str> = match candidate.strip_prefix("00") {
        Some(rest) => Cow::Owned(format!("+{rest}")),
        None => Cow::Borrowed(candidate),
    };
    if !candidate.starts_with('+') {
        return None;
    }
    let parsed = PHONE_NUMBER_UTIL.parse(candidate.as_ref(), None).ok()?;
    if !PHONE_NUMBER_UTIL.is_valid_number(&parsed) {
        return None;
    }
    let e164 = PHONE_NUMBER_UTIL.format(&parsed, PhoneNumberFormat::E164);
    let digits = e164.strip_prefix('+')?;
    Some(NormalizedPhoneNumber::from_digits(digits))
}
```

The Python version raises and is caught; the Rust version uses `?` on `Option`
so the error path is explicit and allocation-free. The caller gets a type that
can only contain validated digits.

**Python** handler:

```python
await context.bot.send_chat_action(chat_id=..., action=ChatAction.TYPING)
try:
    normalized = normalize_phone_number(update.effective_message.text)
    if normalized:
        await phone_handler(update, context, normalized)
    else:
        await wrong_number(update, context)
except (AttributeError, TelegramError) as err:
    logging.error(f"🔴 Exception!: {err}\nupdate: {update}")
```

**Rust** handler:

```rust
if let Err(error) = self.api.send_chat_action(chat_id, ChatAction::Typing) {
    error!("🔴 Exception!: {error}");
    return;
}

match phone::normalize(text) {
    Some(number) => {
        let greeting = greetings::choose(&mut self.rng);
        let url = format!("{WHATSAPP_URL_PREFIX}{}&text=", number.as_str());
        let markup = InlineKeyboardMarkup::single(
            InlineKeyboardButton::url("🔗 Open chat", url),
        );
        self.send(SendMessage::new(chat_id, greeting).reply_markup(markup));
    }
    None => self.send(SendMessage::new(chat_id, WRONG_NUMBER_REPLY)),
}
```

The dispatcher has no `Bot` concrete type: it is generic over `BotApi`, so the
whole matrix of commands, edits, channel posts and API failures is unit-tested
with a recording mock.

---

## 4. Test Harness, Property Fuzzing & Parity Strategy

* **Unit tests** (82): config, logging, PRNG, greetings, phone, models, API
  envelopes, HTTP request bodies, dispatch, polling/backoff.
* **Doc-tests** (11): every public API has a runnable example.
* **Property tests** (`proptest`, 6): normalization is total; accepted outputs
  are bare ASCII digits; `00…` ≡ `+…`; surrounding whitespace is irrelevant;
  RNG is range-safe; greetings always come from the list.
* **A/B differential parity** (`tests/phone_parity.rs` +
  `examples/parity.rs`): 7,364 inputs across 101 deterministic seeds, generated
  by importing the *legacy* `normalize_phone_number` and recording its answers.
  Every case must match exactly (no epsilon: phone numbers are discrete).
* **Metadata drift**: the legacy lockfile pins `phonenumbers` 9.0.30 while the
  Rust port embeds 9.0.44. Twelve inputs (two numbers) changed validity; see
  `docs/metadata-drift.md`.
* Target: 0 clippy warnings, 0 failing tests, ≥95% branch coverage measured
  with `cargo llvm-cov`.

## 5. 4-Stage Benchmarking & PGO Pipeline Plan

Workload: replay the 7,364-case parity fixture five times (36,820
normalizations) through the validation core, under `/usr/bin/time -v`.

| Stage | Plan |
| ----- | ---- |
| `legacy_baseline` | CPython 3.14 + `phonenumbers` 9.0.30, same workload |
| `safe_rust` | Idiomatic port, release LTO, `rlibphonenumber` metadata |
| `soa_simd` | Data-oriented pass: `Cow` hot path, `regex-lite` backend, lazy global metadata (SoA/SIMD does not apply to a metadata parser) |
| `pgo_lto` | `-Cprofile-generate` → run workload → `llvm-profdata merge` → `-Cprofile-use` + fat LTO on the real binary |

## 6. Phased Execution Roadmap

1. Scaffold crate, `#![forbid(unsafe_code)]`, parity fixture + Python baseline.
2. Implement domain modules (phone, greetings, random, config, logging).
3. Implement the Bot API client + dispatcher + poller.
4. Verification crucible: unit, doc, property tests; clippy.
5. A/B parity across 101 seeds.
6. PGO + final census + infographic.
7. Dockerfile (multi-stage musl → `scratch`), README, compose file.

**Open questions / accepted deviations**

* `BOT_TOKEN=""` now fails immediately instead of inside PTB (same exit code).
* Log timestamps are UTC, matching the container's `TZ=UTC` deployment.
* Outgoing messages are not retried on flood control, mirroring the legacy bot.
* libphonenumber metadata is 9.0.44 (newer than the lockfile); the 12 affected
  inputs are documented.
* No signal handler: `SIGTERM` ends the process immediately, as with the
  Python container.
