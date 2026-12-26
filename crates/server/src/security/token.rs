use perigee_core::secret::Secret;
use zeroize::Zeroizing;

use crate::failure::Failure;

const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
/// The largest multiple of 62 that fits a byte. Higher ones would make the
/// first letters of the alphabet more likely.
const FAIR_BYTES: u8 = 248;

pub fn random_bytes<const N: usize>() -> Result<Zeroizing<[u8; N]>, Failure> {
    let mut bytes = Zeroizing::new([0; N]);
    getrandom::fill(bytes.as_mut_slice()).map_err(Failure::internal)?;
    Ok(bytes)
}

/// Letters and digits, so it fits in a web address or a cookie unchanged.
pub fn random_token(length: usize) -> Result<Secret, Failure> {
    let mut token = Zeroizing::new(String::with_capacity(length));
    while token.len() < length {
        let bytes = random_bytes::<64>()?;
        let symbols = bytes
            .iter()
            .filter(|byte| **byte < FAIR_BYTES)
            .filter_map(|byte| ALPHABET.get(usize::from(byte % 62)))
            .map(|symbol| char::from(*symbol));
        let missing = length - token.len();
        token.extend(symbols.take(missing));
    }
    Ok(Secret::new(token.as_str()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn tokens_have_the_wanted_length_and_never_repeat() {
        for length in [0, 1, 16, 43, 200] {
            assert_eq!(random_token(length).unwrap().expose().len(), length);
        }
        let tokens: HashSet<String> = (0..1000)
            .map(|_| random_token(16).unwrap().expose().to_owned())
            .collect();
        assert_eq!(tokens.len(), 1000);
    }

    #[test]
    fn every_symbol_appears() {
        let token = random_token(5000).unwrap();
        let symbols: HashSet<u8> = token.expose().bytes().collect();
        assert_eq!(symbols, ALPHABET.iter().copied().collect());
    }
}
