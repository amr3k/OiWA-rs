# OiWA

**O**pen **i**n **W**hats**A**pp — a Telegram bot that turns a phone number into
a direct WhatsApp chat link, so you never have to save a number to your
contacts first.

[![CI](https://github.com/amr3k/OiWA-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/amr3k/OiWA-rs/actions/workflows/ci.yml)

<div align="center" width="100%">
<img width=200 src="logo.png">
</div>

A **Rust** Telegram bot: a single static binary with no runtime, no interpreter
and no async runtime, designed to run on a small server: **~6 MB RSS idle**,
**~14 MB after the phone metadata is loaded**, and a **~2.9 MB** fully static
binary (the `scratch` image is 2.9 MB in total).

## What it does

Send any international phone number and the bot replies with a button that
opens the WhatsApp chat directly.

| You send | The bot replies |
| -------- | --------------- |
| `/start` | `Hello <your name> 👋🏻` + a short instruction |
| `/help` | The accepted format, e.g. `+447419651046` |
| `+44 7419 651046` | A random greeting + **🔗 Open chat** button |
| `0044 7419 651046` | Same (the `00` international prefix is accepted) |
| Anything else | `❌ Wrong number` |

The button points at
`https://api.whatsapp.com/send?phone=<digits>&text=` where `<digits>` is the
libphonenumber-validated number in E.164 format without the leading `+`.

Behaviour is stable: same commands, same strings, same greeting list, same
validation rules, same handler ordering (including quirks such as unknown
commands receiving `❌ Wrong number`).

## Requirements

* **Rust 1.88+** (edition 2024), or
* **Docker** for the static image.

## Configuration

| Variable | Required | Description |
| -------- | -------- | ----------- |
| `BOT_TOKEN` | yes | Token from [@BotFather](https://t.me/BotFather) |

A `.env` file in the working directory is loaded automatically (variables
already present in the environment are never overridden). See
[`.env.example`](.env.example).

```sh
cp .env.example .env
$EDITOR .env
```

If `BOT_TOKEN` is missing the process exits with status `1` and logs
`Please set the environment variables`.

## Run locally

```sh
cargo build --release
set -a; . ./.env; set +a
./target/release/oiwa
```

Logs go to stderr:

```
2026-12-01 21:21:11,347 - OiWA - INFO - Application started
```

## Docker

Every merge to `main` publishes a multi-architecture image to GHCR:

```sh
docker run -d --name oiwa --restart unless-stopped \
  -e BOT_TOKEN=your_token \
  ghcr.io/amr3k/oiwa-rs:latest
```

Available tags:

| Tag | When |
| --- | ---- |
| `latest` | Every push to `main` |
| `sha-<short>` | Every push (pin this for reproducible deploys) |
| `v<version>` | Every `v*` git tag |

The image is a multi-stage `rust:1.90-alpine` → `scratch` build containing a
static musl binary. It runs as UID/GID `1000:1000`, exposes no ports and needs
no runtime libc, CA bundle or async runtime.

Build it locally:

```sh
docker build -t oiwa .
docker run -d --name oiwa --restart unless-stopped -e BOT_TOKEN=your_token oiwa
```

### Coolify

Create a **Docker Image** resource pointing at
`ghcr.io/amr3k/oiwa-rs:latest`, set the `BOT_TOKEN` environment variable and
deploy. No ports or persistent volumes are required.

If the GHCR package is private, add a registry credential with the
`read:packages` scope in Coolify, or make the package public after publishing
it (GitHub → your profile → Packages → `oiwa-rs` → Package settings →
Change visibility).

## Development

```sh
cargo test --all-targets      # unit + integration + property tests
cargo test --doc              # runnable documentation
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --all-targets  # branch coverage
```

### Golden corpus

`tests/fixtures/phone_parity.jsonl` holds 7,364 inputs and their expected
answers, covering every libphonenumber region plus deterministic fuzz cases for
seeds `1..=100`.

```sh
cargo run --release --example parity -- tests/fixtures/phone_parity.jsonl
# parity: 7364/7364 cases matched across 101 seeds (0 diverged)
```

The corpus reflects libphonenumber metadata **9.0.44**. The crate embeds the
same generation; an older corpus recorded with 9.0.30 differs on twelve
inputs. See [`docs/metadata-drift.md`](docs/metadata-drift.md).

### Benchmarks

Workload: 7,364 inputs × 5 = 36,820 normalizations, measured with
`/usr/bin/time -v`.

| Implementation | Wall time | Throughput | Peak RSS |
| -------------- | --------: | ---------: | -------: |
| Safe Rust (initial) | 395 ms | 93,300/s | 14.3 MB |
| Safe Rust (data-oriented pass) | 380 ms | 96,800/s | 14.2 MB |
| Safe Rust + PGO + fat LTO | 344 ms | 107,100/s | 14.3 MB |

The Docker image is built with thin LTO. The 344 ms row was measured with fat
LTO plus PGO; thin LTO gives up roughly 1–2% of that microbenchmark, which is
not worth serialising the linker for on an I/O-bound bot. The PGO profile is a
build-time experiment and is not required for the image.

The phone metadata is initialized lazily on the first phone number, so an idle
bot stays around **6 MB RSS** and only grows to ~14 MB once it starts
validating numbers.

```sh
cargo build --release --example bench_phone
/usr/bin/time -v ./target/release/examples/bench_phone \
    tests/fixtures/phone_parity.jsonl 5
```

## CI & releases

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs only after a pull
request is merged into `main` (and on `v*` tags):

* **checks** — formatting, clippy with `-D warnings`, all tests
  (`--all-targets` + doc-tests) and the 7,364-case parity harness.
* **publish** (after `checks`) — builds `linux/amd64` on `ubuntu-24.04` and
  `linux/arm64` on `ubuntu-24.04-arm`, each pushing by digest to GHCR.
* **merge** (after `publish`) — assembles the per-architecture digests into one
  multi-arch manifest and attaches a build-provenance attestation to the index.

Building arm64 through QEMU binfmt took over half an hour for this dependency
graph, so the two architectures compile in parallel on native runners instead.
The manifest a consumer pulls is identical either way.

Pull requests do not run CI, so a merge that fails `checks` simply leaves
`latest` on the previous image until it is fixed. The `main` ruleset should
therefore require a pull request review rather than a status check; if
pre-merge checks are wanted later, add a `pull_request` trigger back to the
workflow.

## Documentation

* [`docs/blueprint.md`](docs/blueprint.md) — audit, module map, dispatch
  fidelity, testing and benchmarking plan.
* [`docs/metadata-drift.md`](docs/metadata-drift.md) — the twelve numbers whose
  validity changed with the newer metadata.
* [`PRIVACY.md`](PRIVACY.md) — what the bot receives, what it stores (nothing)
  and which third parties are involved. Use it as the bot's privacy policy URL
  in BotFather (bot settings).

## License

GPL-3.0-only. See [LICENSE](LICENSE).

Logo by [dtafalonso](https://iconarchive.com/artist/dtafalonso.html) —
[deviantart](https://www.deviantart.com/dtafalonso).
