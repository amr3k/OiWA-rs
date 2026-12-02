# OiWA: Safe Rust Architectural Blueprint

OiWA is a Telegram bot that turns a phone number into a direct WhatsApp chat
link, delivered as a single static Rust binary. The contract is simple: same
commands, same replies, same phone-number acceptance rules, same WhatsApp deep
link.

---

## 1. Design goals and constraints

* **No runtime.** A single static binary with no interpreter, async runtime or
  libc at runtime.
* **Small footprint.** ~6 MB RSS idle, ~14 MB once libphonenumber metadata is
  loaded.
* **Safe Rust.** Every crate root carries `#![forbid(unsafe_code)]`.
* **Transport seam.** All Telegram I/O goes through a trait, so the dispatcher
  is tested without a network.
* **Explicit errors.** Fallible operations return `Result`; the only panics are
  deliberate test assertions.

---

## 2. Module graph

```
src/
├── main.rs              startup: logging → config → getMe → deleteWebhook → poll (54)
├── lib.rs               crate root, #![forbid(unsafe_code)]          (35)
├── config.rs            BOT_TOKEN + dotenv lookup, redacted token    (170)
├── logging.rs           structured stderr lines + UTC clock          (245)
├── phone.rs             libphonenumber → E.164 digits                (189)
├── greetings.rs         20 greetings + uniform choice                (88)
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

Every file stays under the 400-LOC target (largest: 332 lines), and the only
runtime dependencies are `rlibphonenumber` (Apache-2.0), `ureq` + rustls,
`serde`, `log` and `dotenvy`.

### Module responsibilities

| Module | Responsibility |
| ------ | -------------- |
| `src/config.rs` | Load `.env` without overriding the environment; redact the token in `Debug` output |
| `src/logging.rs` | Render one coloured log line per record on stderr, in UTC |
| `src/greetings.rs` | The greeting strings and a uniform random pick |
| `src/phone.rs` | libphonenumber validation and E.164 normalization |
| `src/random.rs` | A small dependency-free PRNG seeded from the OS |
| `src/bot/mod.rs` | Command and text dispatch, independent of I/O |
| `src/telegram/api.rs` | The `BotApi` trait, request types and `ApiError` |
| `src/telegram/http.rs` | `ureq` + rustls transport and envelope decoding |
| `src/telegram/polling.rs` | Long polling, acknowledgement offset and backoff |
| `src/telegram/model.rs` | Minimal serde models for the Bot API payloads |

---

## 3. Behavioural contract and dispatch fidelity

* Startup performs `getMe` and `deleteWebhook` in that order, so a leftover
  webhook cannot wedge `getUpdates` with a 409 Conflict.
* Handlers are evaluated in registration order (`/start`, `/help`, text) and at
  most one runs.
* Commands require a leading `/` at byte 0, are case-insensitive, accept one
  `@username` suffix, and only match `message`/`edited_message` updates.
* The text handler uses `Update.effective_message` (message → edited_message →
  channel_post → edited_channel_post) and ignores empty text, so channel posts
  and unknown commands still get "❌ Wrong number".
* The typing action precedes validation and its failure aborts the reply.

---

## 4. Domain normalization

The normalization pipeline is deliberately small:

1. Trim surrounding whitespace.
2. Rewrite an international `00` prefix to `+`.
3. Reject anything that still does not start with `+`.
4. Parse and validate the number with libphonenumber.
5. Format it as E.164 and drop the leading `+`, because the WhatsApp deep link
   takes the number without a plus sign.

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

The error path is explicit and allocation-free in the common case: the result
type can only contain validated digits.

The dispatcher stays generic over `BotApi`, so the whole matrix of commands,
edits, channel posts and API failures is unit-tested with a recording mock.

---

## 5. Test harness, property fuzzing and parity strategy

* **Unit tests** (82): config, logging, PRNG, greetings, phone, models, API
  envelopes, HTTP request bodies, dispatch, polling/backoff.
* **Doc-tests** (11): every public API has a runnable example.
* **Property tests** (`proptest`, 6): normalization is total; accepted outputs
  are bare ASCII digits; `00…` ≡ `+…`; surrounding whitespace is irrelevant;
  RNG is range-safe; greetings always come from the list.
* **Golden-corpus parity** (`tests/phone_parity.rs` +
  `examples/parity.rs`): 7,364 inputs across 101 deterministic seeds, each
  paired with its expected answer. Every case must match exactly (no epsilon:
  phone numbers are discrete).
* **Metadata drift**: the committed corpus reflects libphonenumber 9.0.44,
  matching the metadata embedded by `rlibphonenumber` 2.2.17. An older corpus
  recorded with 9.0.30 differs on twelve inputs (two numbers); see
  `docs/metadata-drift.md`.
* Target: 0 clippy warnings, 0 failing tests, ≥95% branch coverage measured
  with `cargo llvm-cov`.

---

## 6. Benchmarking and PGO pipeline

Workload: replay the 7,364-case phone corpus five times (36,820
normalizations) through the validation core, under `/usr/bin/time -v`.

| Stage | Plan |
| ----- | ---- |
| `safe_rust` | Idiomatic port, release LTO, `rlibphonenumber` metadata |
| `soa_simd` | Data-oriented pass: `Cow` hot path, `regex-lite` backend, lazy global metadata (SoA/SIMD does not apply to a metadata parser) |
| `pgo_lto` | `-Cprofile-generate` → run workload → `llvm-profdata merge` → `-Cprofile-use` + fat LTO on the real binary |

The PGO profile is a build-time experiment and is not required for the image
(the bot is I/O-bound, so the extra ~10% on the CPU microbenchmark is not
noticeable in production).

---

## 7. Build, deployment and accepted deviations

* Multi-stage `rust:1.90-alpine` → `scratch` build producing a static musl
  binary.
* Runs as UID/GID `1000:1000`, exposes no ports and needs no libc, CA bundle or
  async runtime.
* `BOT_TOKEN=""` fails immediately with exit code 1.
* Log timestamps are UTC, matching the container's `TZ=UTC` deployment.
* Outgoing messages are not retried on flood control.
* libphonenumber metadata is 9.0.44; the twelve affected inputs are documented
  in `docs/metadata-drift.md`.
* No signal handler: `SIGTERM` ends the process immediately.
