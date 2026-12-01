//! Phone-number normalization shared by every entry point.
//!
//! The public surface mirrors ``normalize_phone_number`` from the legacy
//! Python bot, which delegates validation to Google's libphonenumber through
//! the ``phonenumbers`` package.  This crate uses a faithful Rust port
//! ([`rlibphonenumber`]) compiled against metadata `v9.0.44`, the same
//! metadata generation as `phonenumbers` 9.0.44.
//!
//! # Pipeline
//!
//! 1. Trim surrounding whitespace.
//! 2. Rewrite an international ``00`` prefix to ``+``.
//! 3. Reject anything that still does not start with ``+``.
//! 4. Parse and validate the number with libphonenumber.
//! 5. Format it as E.164 and drop the leading ``+``, because the WhatsApp
//!    deep link takes the number without a plus sign.
//!
//! ```
//! use oiwa::phone::normalize;
//!
//! let number = normalize(" 0044 7419 651046 ").expect("valid UK number");
//! assert_eq!(number.as_str(), "447419651046");
//!
//! assert!(normalize("07419 651046").is_none());
//! ```

use std::borrow::Cow;

use rlibphonenumber::{PHONE_NUMBER_UTIL, PhoneNumberFormat};

/// A phone number that libphonenumber accepted, stored as E.164 digits.
///
/// The leading ``+`` is intentionally omitted: it is the exact value that the
/// legacy bot interpolates into the WhatsApp deep link
/// (``https://api.whatsapp.com/send?phone=<digits>&text=``).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NormalizedPhoneNumber(String);

impl NormalizedPhoneNumber {
    /// Borrow the digits, without a leading ``+``.
    ///
    /// ```
    /// # use oiwa::phone::NormalizedPhoneNumber;
    /// let number = NormalizedPhoneNumber::from_digits("14155552671");
    /// assert_eq!(number.as_str(), "14155552671");
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the wrapper and return the owned digits.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }

    /// Build a normalized number from already validated digits.
    ///
    /// This exists for tests and for callers that obtained the digits from a
    /// trusted source.  Prefer [`normalize`] for untrusted input.
    #[must_use]
    pub fn from_digits(digits: impl Into<String>) -> Self {
        Self(digits.into())
    }
}

/// Normalize a raw Telegram message into WhatsApp-compatible digits.
///
/// Returns [`None`] for anything the legacy bot rejects: non-text input,
/// numbers without an international prefix, and numbers that fail
/// libphonenumber validation.
///
/// ```
/// # use oiwa::phone::normalize;
/// assert_eq!(normalize("+1 (415) 555-2671").unwrap().as_str(), "14155552671");
/// assert_eq!(normalize("00 44 20 7183 8750").unwrap().as_str(), "442071838750");
/// assert!(normalize("not a phone number").is_none());
/// ```
#[must_use]
pub fn normalize(raw_text: &str) -> Option<NormalizedPhoneNumber> {
    let candidate = raw_text.trim();

    // The legacy bot accepts the international "00" prefix as an alias for "+".
    // Borrow in the common case so a normal reply costs one allocation (the
    // resulting digits) rather than two.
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

    Some(NormalizedPhoneNumber(digits.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_keeps_international_numbers() {
        let number = normalize("  +44 7419 651046\t").expect("valid");
        assert_eq!(number.as_str(), "447419651046");
    }

    #[test]
    fn converts_double_zero_prefix() {
        let number = normalize("00442071838750").expect("valid");
        assert_eq!(number.as_str(), "442071838750");
    }

    #[test]
    fn drops_extensions_like_the_legacy_bot() {
        let number = normalize("+447419651046x123").expect("valid");
        assert_eq!(number.as_str(), "447419651046");
    }

    #[test]
    fn rejects_numbers_without_a_plus() {
        assert!(normalize("07419 651046").is_none());
        // A trailing "ext" without digits is treated as vanity letters by
        // libphonenumber, making the number invalid.
        assert!(normalize("+44 7419 651046 ext").is_none());
        assert_eq!(
            normalize("+44 7419 651046 x1").unwrap().as_str(),
            "447419651046"
        );
    }

    #[test]
    fn rejects_unparseable_input() {
        for raw in ["", " ", "+", "00", "abc", "++123", "+999999999999"] {
            assert!(normalize(raw).is_none(), "expected {raw:?} to be rejected");
        }
    }

    #[test]
    fn normalized_digits_are_ascii_phone_digits() {
        let number = normalize("+1 800 FLOWERS").expect("vanity number");
        assert_eq!(number.as_str(), "18003569377");
        assert!(number.as_str().chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn every_supported_region_keeps_its_country_code() {
        // A couple of numbers whose country code starts with the same digits
        // as the national number used to confuse simpler parsers.
        assert_eq!(normalize("+93234567890").unwrap().as_str(), "93234567890");
        assert_eq!(normalize("+375294911911").unwrap().as_str(), "375294911911");
        assert_eq!(
            normalize("+447419-651046").unwrap().as_str(),
            "447419651046"
        );
    }

    #[test]
    fn works_with_arbitrary_separator_positions() {
        for raw in [
            "+44-20-7183-8750",
            "+4420-7183-8750",
            "+44.20.7183.8750",
            "+44 20 7183 8750",
            "+44/20/7183/8750",
            "+44(20)7183 8750",
        ] {
            assert_eq!(
                normalize(raw).unwrap().as_str(),
                "442071838750",
                "failed for {raw:?}"
            );
        }
    }

    #[test]
    fn rejects_full_width_digits_like_python() {
        assert!(normalize("＋４４７４１９６５１０４６").is_none());
    }
}
