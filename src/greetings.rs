//! The greeting list used before every WhatsApp link.
//!
//! The strings are byte-for-byte identical to the legacy Python bot
//! (`GREATINGS` in `main.py`, typo included in the original).  Changing them
//! changes user-visible behaviour, so they are covered by tests.

use crate::random::Rng;

/// Every greeting the bot can send, copied verbatim from the Python bot.
pub const GREETINGS: [&str; 20] = [
    "Great! Here's your link",
    "Sure thing! Take a look at this",
    "Alright! You can find your link here",
    "Here you go! Just click on the link below",
    "No problem! I've got your link ready",
    "Ready to go! Here's the link you need",
    "Perfect! Your link is just a click away",
    "Fantastic! You'll find your link right here",
    "Alrighty! Look no further, your link awaits",
    "Voilà! Here's the link you've been waiting for",
    "Ta-da! Your link is all set up and ready",
    "Behold! Your link is at your fingertips",
    "Mission accomplished! Your link is here",
    "Mission success! Here's the link you requested",
    "Drumroll, please! Your link is here",
    "Without further ado, here's your link",
    "Your wish is my command! Here's your link",
    "Eureka! I've found your link. Take a look",
    "Look what I found! Your link is right here",
    "And there you have it! Your link is ready to use",
];

/// Pick a greeting uniformly at random.
///
/// This replaces Python's `random.sample(GREETINGS, 1)[0]` without allocating
/// a one-element list.
///
/// ```
/// # use oiwa::{greetings, random::Rng};
/// let mut rng = Rng::from_seed(3);
/// let greeting = greetings::choose(&mut rng);
/// assert!(greetings::GREETINGS.contains(&greeting));
/// ```
#[must_use]
pub fn choose(rng: &mut Rng) -> &'static str {
    let index = rng.below(GREETINGS.len() as u64) as usize;
    GREETINGS[index]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_list_matches_the_legacy_bot() {
        assert_eq!(GREETINGS.len(), 20);
        assert_eq!(GREETINGS[0], "Great! Here's your link");
        assert_eq!(
            GREETINGS[19],
            "And there you have it! Your link is ready to use"
        );
    }

    #[test]
    fn no_greeting_is_empty_or_padded() {
        for greeting in GREETINGS {
            assert!(!greeting.is_empty());
            assert_eq!(greeting.trim(), greeting);
        }
    }

    #[test]
    fn every_greeting_is_reachable() {
        let mut rng = Rng::from_seed(11);
        let seen: BTreeSet<&str> = (0..2_000).map(|_| choose(&mut rng)).collect();
        assert_eq!(seen.len(), GREETINGS.len());
    }

    #[test]
    fn choice_is_deterministic_for_a_seed() {
        let mut left = Rng::from_seed(99);
        let mut right = Rng::from_seed(99);
        for _ in 0..32 {
            assert_eq!(choose(&mut left), choose(&mut right));
        }
    }
}
