use jiff::Timestamp;
use percent_encoding::utf8_percent_encode;
use perigee_core::secret::Secret;
use totp_rs::Builder;

use super::token::random_bytes;
use crate::{failure::Failure, http::encoding::COMPONENT};

const ISSUER: &str = "Perigee";
const KEY_BYTES: usize = 20;

/// In base32, because that is what authenticator apps accept.
pub fn generate_key() -> Result<Secret, Failure> {
    let bytes = random_bytes::<KEY_BYTES>()?;
    let key = totp_rs::Secret::from(bytes.to_vec());
    Ok(Secret::new(key.to_base32()))
}

/// What an authenticator app reads from the QR code.
pub fn setup_address(username: &str, key: &Secret) -> Secret {
    let account = utf8_percent_encode(username, COMPONENT);
    let key = key.expose();
    Secret::new(format!(
        "otpauth://totp/{ISSUER}:{account}?issuer={ISSUER}&secret={key}&algorithm=SHA1&digits=6&period=30"
    ))
}

/// The half minute that a correct code belongs to. The previous and the next
/// one count too, because clocks differ.
pub fn period_of(code: &Secret, key: &Secret, now: Timestamp) -> Option<u64> {
    let key = totp_rs::Secret::try_from_base32(key.expose()).ok()?;
    let seconds = u64::try_from(now.as_second()).ok()?;
    let generator = Builder::new().with_secret(key).with_skew(1);
    // Keys of other programs may be shorter than recommended.
    generator.build_noncompliant().check(code.expose(), seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key of RFC 6238, appendix B. Its codes there have eight digits.
    const KEY: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    fn period_at(code: &str, seconds: i64) -> Option<u64> {
        let now = Timestamp::from_second(seconds).unwrap();
        period_of(&Secret::new(code), &Secret::new(KEY), now)
    }

    #[test]
    fn known_codes_are_accepted_around_their_time_only() {
        let code = "081804";
        assert_eq!(period_at(code, 1_111_111_109), Some(37_037_036));
        assert_eq!(period_at(code, 1_111_111_109 + 30), Some(37_037_036));
        assert_eq!(period_at(code, 1_111_111_109 - 30), Some(37_037_036));
        assert_eq!(period_at(code, 1_111_111_109 + 61), None);
        assert_eq!(period_at("081805", 1_111_111_109), None);
        assert_eq!(period_at("", 1_111_111_109), None);
    }

    #[test]
    fn unusable_keys_accept_nothing() {
        let now = Timestamp::UNIX_EPOCH;
        for key in ["", "not base32!"] {
            let period = period_of(&Secret::new("000000"), &Secret::new(key), now);
            assert_eq!(period, None, "{key:?}");
        }
    }

    #[test]
    fn the_setup_address_cannot_be_altered_by_a_username() {
        let address = setup_address("a?secret=B&x", &Secret::new(KEY));
        assert_eq!(
            address.expose(),
            format!(
                "otpauth://totp/Perigee:a%3Fsecret%3DB%26x?issuer=Perigee&secret={KEY}\
                 &algorithm=SHA1&digits=6&period=30"
            )
        );
    }

    #[test]
    fn generated_keys_have_160_bits() {
        assert_eq!(generate_key().unwrap().expose().len(), 32);
    }
}
