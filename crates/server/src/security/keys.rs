//! Keys of the tunnel, in the notation of the `wg` program.

use base64::{Engine, prelude::BASE64_STANDARD};
use perigee_core::secret::Secret;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use super::token::random_bytes;
use crate::failure::Failure;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPair {
    pub private: Secret,
    pub public: String,
}

impl KeyPair {
    pub fn generate() -> Result<Self, Failure> {
        let mut bytes = random_bytes::<32>()?;
        // Curve25519 ignores these bits. `wg genkey` writes them like this.
        let [first, .., last] = &mut *bytes;
        *first &= 0b1111_1000;
        *last = (*last & 0b0111_1111) | 0b0100_0000;
        Ok(Self {
            public: public_key(&bytes),
            private: in_base64(&bytes),
        })
    }
}

/// Nothing if this is not a private key.
pub fn public_key_of(private_key: &Secret) -> Option<String> {
    let bytes = Zeroizing::new(BASE64_STANDARD.decode(private_key.expose()).ok()?);
    let bytes = Zeroizing::new(<[u8; 32]>::try_from(bytes.as_slice()).ok()?);
    Some(public_key(&bytes))
}

pub fn generate_pre_shared_key() -> Result<Secret, Failure> {
    Ok(in_base64(&*random_bytes::<32>()?))
}

fn public_key(private_key: &[u8; 32]) -> String {
    let private_key = StaticSecret::from(*private_key);
    BASE64_STANDARD.encode(PublicKey::from(&private_key))
}

fn in_base64(bytes: &[u8; 32]) -> Secret {
    Secret::new(BASE64_STANDARD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use perigee_core::key::is_canonical_key;

    use super::*;

    #[test]
    fn known_private_keys_have_the_known_public_key() {
        // RFC 7748, section 6.1.
        let private_key = "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=";
        let public_key = "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=";
        let found = public_key_of(&Secret::new(private_key));
        assert_eq!(found.as_deref(), Some(public_key));
    }

    #[test]
    fn generated_keys_are_valid_and_belong_together() {
        let pair = KeyPair::generate().unwrap();
        assert!(is_canonical_key(pair.private.expose()));
        assert!(is_canonical_key(&pair.public));
        assert_eq!(public_key_of(&pair.private), Some(pair.public.clone()));
        assert_ne!(pair, KeyPair::generate().unwrap());
        assert!(is_canonical_key(
            generate_pre_shared_key().unwrap().expose()
        ));
    }

    #[test]
    fn other_texts_have_no_public_key() {
        for text in ["", "short", "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LA=="] {
            assert_eq!(public_key_of(&Secret::new(text)), None);
        }
    }
}
