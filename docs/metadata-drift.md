# libphonenumber metadata drift

The Rust port embeds **libphonenumber metadata 9.0.44** (via
`rlibphonenumber` 2.2.17), while the legacy Python project's `uv.lock` pins
`phonenumbers` **9.0.30**. The Python project declares
`phonenumbers>=9.0.16`, so a fresh `uv lock --upgrade` installs 9.0.44 and
behaves exactly like this port.

The committed parity fixture (`tests/fixtures/phone_parity.jsonl`) is generated
with `phonenumbers` 9.0.44 so that the comparison isolates *our* logic from
metadata updates. On that fixture the Rust port matches the Python bot
**7,364 / 7,364** cases.

Re-running the same generator against the legacy lockfile (9.0.30) produces
7,385 cases, of which **12 diverge** — all because two numbers stopped being
valid between metadata versions. They are the same two numbers written in
different formats:

| Input | 9.0.30 (legacy lock) | 9.0.44 (Rust port) |
| ----- | -------------------- | ------------------ |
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
range and a Zimbabwe range whose validity changed upstream; the newer metadata
is the more accurate one.

## Reproducing

```bash
# The version the Rust crate embeds (committed fixture):
uv venv /tmp/oiwa-meta
uv pip install --python /tmp/oiwa-meta/bin/python \
    phonenumbers==9.0.44 python-dotenv python-telegram-bot
/tmp/oiwa-meta/bin/python bench/generate_fixture.py \
    --legacy-dir /path/to/python/oiwa \
    --out tests/fixtures/phone_parity.jsonl

# The legacy lockfile version:
/path/to/python/oiwa/.venv/bin/python bench/generate_fixture.py \
    --legacy-dir /path/to/python/oiwa \
    --out /tmp/phone_parity_9.0.30.jsonl
cargo run --release --example parity -- /tmp/phone_parity_9.0.30.jsonl
```
