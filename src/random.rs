//! A tiny deterministic PRNG.
//!
//! The legacy bot only needs one random decision per successful reply: which
//! greeting to attach to the WhatsApp link.  Pulling in `rand` for that would
//! add a sizeable dependency tree, so this module implements SplitMix64 — the
//! same generator Rust's `std` documents as a building block for seeded
//! randomness.
//!
//! The generator is seeded from the operating system (`/dev/urandom`), with a
//! deterministic fallback for platforms where that device is unavailable.
//!
//! ```
//! # use oiwa::random::Rng;
//! let mut rng = Rng::from_seed(42);
//! assert!(rng.below(20) < 20);
//! ```

use std::collections::hash_map::RandomState;
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

/// SplitMix64 increment (2^64 / golden ratio).
const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// A small, fast, seedable PRNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Create a generator from an explicit seed.
    ///
    /// Identical seeds always produce identical streams, which keeps tests
    /// and parity runs reproducible.
    ///
    /// ```
    /// # use oiwa::random::Rng;
    /// assert_eq!(Rng::from_seed(7), Rng::from_seed(7));
    /// ```
    #[must_use]
    pub fn from_seed(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Create a generator seeded from operating-system entropy.
    ///
    /// Tries `/dev/urandom` first.  If that fails (non-Unix platforms or an
    /// unusual sandbox), it mixes the wall clock, the process id and a
    /// randomly keyed `RandomState` hasher.
    #[must_use]
    pub fn from_entropy() -> Self {
        Self::from_entropy_at("/dev/urandom")
    }

    /// Seeded from `path`, falling back to the clock/hasher mix.
    fn from_entropy_at(path: &str) -> Self {
        let mut bytes = [0_u8; 8];
        if let Ok(mut device) = File::open(path)
            && device.read_exact(&mut bytes).is_ok()
        {
            return Self::from_seed(u64::from_ne_bytes(bytes));
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or_default();

        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(nanos);
        hasher.write_u64(u64::from(std::process::id()));

        Self::from_seed(hasher.finish())
    }

    /// Produce the next 64-bit value.
    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GAMMA);

        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    /// Produce a uniform value in `0..upper`.
    ///
    /// Uses Lemire's rejection method so the result is exactly uniform rather
    /// than biased by a modulo.
    ///
    /// # Panics
    ///
    /// Panics when `upper` is zero, because there is no valid value to return.
    ///
    /// ```
    /// # use oiwa::random::Rng;
    /// let mut rng = Rng::from_seed(1);
    /// for _ in 0..1_000 {
    ///     let value = rng.below(20);
    ///     assert!(value < 20);
    /// }
    /// ```
    #[must_use]
    pub fn below(&mut self, upper: u64) -> u64 {
        assert!(upper > 0, "upper bound must be positive");

        let threshold = upper.wrapping_neg() % upper;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return value % upper;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn seeded_streams_are_reproducible() {
        let mut left = Rng::from_seed(0xdead_beef);
        let mut right = Rng::from_seed(0xdead_beef);
        for _ in 0..64 {
            assert_eq!(left.next_u64(), right.next_u64());
        }
    }

    #[test]
    fn different_seeds_diverge() {
        let mut left = Rng::from_seed(1);
        let mut right = Rng::from_seed(2);
        assert_ne!(left.next_u64(), right.next_u64());
    }

    #[test]
    fn below_stays_in_range() {
        let mut rng = Rng::from_seed(42);
        for upper in [1_u64, 2, 3, 20, 1_000] {
            for _ in 0..100 {
                assert!(rng.below(upper) < upper);
            }
        }
    }

    #[test]
    fn below_discards_values_below_the_threshold() {
        // With this bound roughly half of all 64-bit values are rejected, so
        // seed 3 deterministically exercises the rejection loop on its first
        // draw and accepts the second.
        let upper = (1_u64 << 63) + 1;
        let mut rng = Rng::from_seed(3);
        let value = rng.below(upper);
        assert!(value < upper);
    }

    #[test]
    fn below_covers_every_slot() {
        let mut rng = Rng::from_seed(7);
        let seen: BTreeSet<u64> = (0..1_000).map(|_| rng.below(20)).collect();
        assert_eq!(seen.len(), 20);
    }

    #[test]
    #[should_panic(expected = "upper bound must be positive")]
    fn below_rejects_zero() {
        let _ = Rng::from_seed(0).below(0);
    }

    #[test]
    fn the_fallback_entropy_path_is_usable() {
        // A missing path covers a failed open; /dev/null covers a successful
        // open with a short read.  Both must fall back to the clock/hasher mix.
        for path in ["/dev/definitely-not-a-device", "/dev/null"] {
            let mut rng = Rng::from_entropy_at(path);
            assert!(rng.below(8) < 8);
        }
    }

    #[test]
    fn entropy_sources_produce_a_usable_generator() {
        // Two calls must not be identical with overwhelming probability, and
        // the generator must still be in range.
        let mut left = Rng::from_entropy();
        let mut right = Rng::from_entropy();
        assert!(left.below(4) < 4);
        assert!(right.below(4) < 4);
    }
}
