use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use perigee_core::secret::Secret;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::token::random_bytes;
use crate::failure::Failure;

/// Lets browsers keep something for us that they cannot change or invent.
/// Nobody else knows the key, and it changes whenever the program starts.
pub struct Seal {
    key: Zeroizing<[u8; 32]>,
}

impl Seal {
    pub fn new() -> Result<Self, Failure> {
        Ok(Self {
            key: random_bytes()?,
        })
    }

    /// Looks random to everyone else, and differs for every purpose. It has 43
    /// letters, digits, `-` and `_`.
    pub fn mark(&self, purpose: &str, text: &str) -> Result<Secret, Failure> {
        let mark = self.calculate(purpose, text)?.finalize().into_bytes();
        Ok(Secret::new(BASE64_URL_SAFE_NO_PAD.encode(mark)))
    }

    pub fn is_genuine(&self, purpose: &str, text: &str, mark: &str) -> bool {
        let Ok(mark) = BASE64_URL_SAFE_NO_PAD.decode(mark) else {
            return false;
        };
        self.calculate(purpose, text)
            .is_ok_and(|expected| expected.verify_slice(&mark).is_ok())
    }

    fn calculate(&self, purpose: &str, text: &str) -> Result<Hmac<Sha256>, Failure> {
        let mut mark =
            Hmac::<Sha256>::new_from_slice(self.key.as_slice()).map_err(Failure::internal)?;
        mark.update(purpose.as_bytes());
        mark.update(b"\n");
        mark.update(text.as_bytes());
        Ok(mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_fit_one_text_one_purpose_and_one_key() {
        let seal = Seal::new().unwrap();
        let mark = seal.mark("cookie", "text").unwrap();
        assert_eq!(mark.expose().len(), 43);
        assert!(seal.is_genuine("cookie", "text", mark.expose()));
        assert!(!seal.is_genuine("cookie", "other", mark.expose()));
        assert!(!seal.is_genuine("state", "text", mark.expose()));
        assert!(
            !Seal::new()
                .unwrap()
                .is_genuine("cookie", "text", mark.expose())
        );
        for forged in ["", "AAAA", "not base64!"] {
            assert!(!seal.is_genuine("cookie", "text", forged));
        }
    }
}
