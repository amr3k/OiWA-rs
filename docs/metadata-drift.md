# libphonenumber metadata drift

The bot embeds **libphonenumber metadata 9.0.44** (via `rlibphonenumber`
2.2.17). An earlier reference corpus was recorded against metadata **9.0.30**;
the newer metadata is the more accurate one.

The committed corpus (`tests/fixtures/phone_parity.jsonl`) reflects 9.0.44 so
that the comparison isolates the bot's logic from metadata updates. On that
corpus the implementation matches **7,364 / 7,364** cases.

Re-recording the same inputs against 9.0.30 produces 7,385 cases, of which
**12 diverge** — all because two numbers stopped being valid between metadata
versions. They are the same two numbers written in different formats:

| Input | 9.0.30 | 9.0.44 (current) |
| ----- | ------ | ---------------- |
| `+22985751234` | `22985751234` | rejected |
| `0022985751234` | `22985751234` | rejected |
| `+22 985 751 234` | `22985751234` | rejected |
| ` +22985751234 ` | `22985751234` | rejected |
| `+ 22985751234` | `22985751234` | rejected |
| `+229-8575-1234` | `22985751234` | rejected |
| `+2631312345` | `2631312345` | rejected |
| `002631312345` | `2631312345` | rejected |
| `+26 313 123 45` | `2631312345` | rejected |
| ` +2631312345 ` | `2631312345` | rejected |
| `+ 2631312345` | `2631312345` | rejected |
| `+263-1312-345` | `2631312345` | rejected |

No other input diverges. The two underlying numbers are a Benin fixed-line
range and a Zimbabwe range whose validity changed upstream.

## Reproducing

```bash
# The metadata the crate embeds (committed corpus):
cargo run --release --example parity -- tests/fixtures/phone_parity.jsonl

# An older corpus recorded against 9.0.30:
cargo run --release --example parity -- /path/to/phone_parity_9.0.30.jsonl
```
