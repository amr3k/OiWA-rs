//! Property-based tests for the pure domain layer.
//!
//! These complement the fixture-based parity suite: they do not compare
//! against Python, but assert invariants that must hold for *every* input.

use proptest::prelude::*;

use oiwa::greetings;
use oiwa::phone::normalize;
use oiwa::random::Rng;

proptest! {
    #[test]
    fn normalization_never_panics(raw in ".*") {
        let _ = normalize(&raw);
    }

    #[test]
    fn accepted_numbers_are_bare_digits(raw in ".*") {
        if let Some(number) = normalize(&raw) {
            prop_assert!(!number.as_str().is_empty());
            prop_assert!(number.as_str().bytes().all(|byte| byte.is_ascii_digit()));
        }
    }

    #[test]
    fn double_zero_and_plus_prefixes_agree(digits in "[1-9][0-9]{6,14}") {
        prop_assert_eq!(
            normalize(&format!("+{digits}")),
            normalize(&format!("00{digits}"))
        );
    }

    #[test]
    fn surrounding_whitespace_is_irrelevant(number in "[+]?[0-9 ()-]{0,20}") {
        let padded = format!("  {number}\t");
        prop_assert_eq!(normalize(&number), normalize(&padded));
    }

    #[test]
    fn random_below_always_stays_in_range(seed in any::<u64>(), upper in 1_u64..10_000) {
        let mut rng = Rng::from_seed(seed);
        for _ in 0..16 {
            prop_assert!(rng.below(upper) < upper);
        }
    }

    #[test]
    fn greetings_always_come_from_the_list(seed in any::<u64>()) {
        let mut rng = Rng::from_seed(seed);
        for _ in 0..16 {
            prop_assert!(greetings::GREETINGS.contains(&greetings::choose(&mut rng)));
        }
    }
}
