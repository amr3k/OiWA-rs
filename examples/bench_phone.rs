//! Benchmarks the Safe Rust phone-normalization kernel.
//!
//! Replays every input in the parity fixture a fixed number of times so the
//! numbers are directly comparable with ``bench/python_baseline.py``:
//!
//! ```text
//! cargo build --release --example bench_phone
//! /usr/bin/time -v ./target/release/examples/bench_phone \
//!     tests/fixtures/phone_parity.jsonl 5
//! ```

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::time::Instant;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Case {
    input: String,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .unwrap_or_else(|| "tests/fixtures/phone_parity.jsonl".to_owned());
    let repeat: usize = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5);

    let file = File::open(&path).expect("open fixture");
    let inputs: Vec<String> = BufReader::new(file)
        .lines()
        .map(|line| line.expect("read fixture line"))
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str::<Case>(&line)
                .expect("parse fixture line")
                .input
        })
        .collect();

    let started = Instant::now();
    let mut checksum = 0_usize;
    for _ in 0..repeat {
        for input in &inputs {
            checksum += oiwa::phone::normalize(input).map_or(0, |number| number.as_str().len());
        }
    }
    let elapsed = started.elapsed();

    println!(
        "safe rust: {} inputs x {repeat} = {} normalizations in {:.1} ms (checksum {checksum})",
        inputs.len(),
        inputs.len() * repeat,
        elapsed.as_secs_f64() * 1000.0
    );
}
