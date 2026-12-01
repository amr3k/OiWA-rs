//! A/B differential parity against the legacy Python implementation.
//!
//! `tests/fixtures/phone_parity.jsonl` was produced by
//! `bench/generate_fixture.py`, which imports `normalize_phone_number` from
//! the original `main.py` and records its answer for every input.  The inputs
//! come from two sources:
//!
//! * curated edge cases plus libphonenumber example numbers for every region
//!   (seed `0`);
//! * deterministic fuzz cases for seeds `1..=100`.
//!
//! The fixture was generated with `phonenumbers` 9.0.44 so it matches the
//! metadata embedded in `rlibphonenumber` 2.2.17.  See
//! `docs/metadata-drift.md` for the twelve numbers that changed validity
//! between the legacy lockfile (9.0.30) and 9.0.44.

use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Case {
    seed: u64,
    input: String,
    expected: Option<String>,
}

fn cases() -> Vec<Case> {
    include_str!("fixtures/phone_parity.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture line is valid JSON"))
        .collect()
}

fn actual(input: &str) -> Option<String> {
    oiwa::phone::normalize(input).map(oiwa::phone::NormalizedPhoneNumber::into_string)
}

#[test]
fn every_python_case_matches() {
    let cases = cases();
    let mut failures = Vec::new();
    let mut seeds = BTreeMap::<u64, usize>::new();

    for case in &cases {
        *seeds.entry(case.seed).or_default() += 1;

        let actual = actual(&case.input);
        if actual != case.expected {
            failures.push(format!(
                "seed {} input {:?}: python {:?} != rust {:?}",
                case.seed, case.input, case.expected, actual
            ));
        }
    }

    assert!(
        cases.len() >= 7_000,
        "fixture looks truncated: {} cases",
        cases.len()
    );
    assert_eq!(seeds.len(), 101, "expected seeds 0..=100");
    assert_eq!(
        seeds.get(&0).copied().unwrap_or_default(),
        cases.len() - 100 * 20,
        "seed 0 must contain every curated case"
    );
    assert!(
        failures.is_empty(),
        "{} of {} cases diverged:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
fn canonical_numbers_round_trip_with_either_prefix() {
    for case in cases() {
        let Some(expected) = case.expected else {
            continue;
        };

        assert_eq!(
            actual(&format!("+{expected}")).as_deref(),
            Some(expected.as_str()),
            "canonical +{expected} did not round-trip"
        );
        assert_eq!(
            actual(&format!("00{expected}")).as_deref(),
            Some(expected.as_str()),
            "00{expected} did not round-trip"
        );
    }
}

#[test]
fn every_valid_case_produces_ascii_digits() {
    for case in cases() {
        if let Some(digits) = actual(&case.input) {
            assert!(
                digits.bytes().all(|byte| byte.is_ascii_digit()),
                "non-digit output {digits:?} for {:?}",
                case.input
            );
            assert!(
                (7..=15).contains(&digits.len()),
                "bad E.164 length {digits}"
            );
        }
    }
}
