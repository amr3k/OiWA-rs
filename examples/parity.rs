//! A/B differential parity harness.
//!
//! Replays ``tests/fixtures/phone_parity.jsonl`` (generated from the legacy
//! Python bot) through [`oiwa::phone::normalize`] and reports every mismatch.
//!
//! ```text
//! cargo run --release --example parity -- tests/fixtures/phone_parity.jsonl
//! ```
//!
//! Exits with status ``1`` when any case diverges so it can gate CI.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::process::ExitCode;

use serde::Deserialize;

/// One fixture row produced by ``bench/generate_fixture.py``.
#[derive(Debug, Deserialize)]
struct Case {
    seed: u64,
    input: String,
    expected: Option<String>,
}

fn main() -> ExitCode {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/fixtures/phone_parity.jsonl".to_owned());

    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("cannot open {path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let mut cases = 0_usize;
    let mut diverged = 0_usize;
    let mut seeds = BTreeSet::new();
    let mut failures = Vec::new();

    for line in BufReader::new(file).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                eprintln!("cannot read {path}: {error}");
                return ExitCode::FAILURE;
            }
        };
        if line.trim().is_empty() {
            continue;
        }

        let case: Case = match serde_json::from_str(&line) {
            Ok(case) => case,
            Err(error) => {
                eprintln!("invalid fixture line: {error}");
                return ExitCode::FAILURE;
            }
        };

        cases += 1;
        seeds.insert(case.seed);

        let actual = oiwa::phone::normalize(&case.input)
            .map(oiwa::phone::NormalizedPhoneNumber::into_string);

        if actual != case.expected {
            diverged += 1;
            if failures.len() < 25 {
                failures.push(format!(
                    "seed {} input {:?}: python {:?} != rust {:?}",
                    case.seed, case.input, case.expected, actual
                ));
            }
        }
    }

    for failure in &failures {
        println!("{failure}");
    }

    println!(
        "parity: {}/{cases} cases matched across {} seeds ({} diverged)",
        cases - diverged,
        seeds.len(),
        diverged
    );

    if diverged == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
