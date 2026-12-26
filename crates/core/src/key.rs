/// Clears the preshared key of a running peer when written to its settings.
pub const ZERO_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

const SYMBOLS_BEFORE_LAST: usize = 42;
/// 32 bytes leave two spare bits in the last symbol, and they must be zero.
const CANONICAL_LAST_SYMBOLS: &[u8] = b"AEIMQUYcgkosw048";

pub fn is_canonical_key(text: &str) -> bool {
    let Some((symbols, [last, b'='])) = text.as_bytes().split_at_checked(SYMBOLS_BEFORE_LAST)
    else {
        return false;
    };
    symbols.iter().all(|symbol| is_base64_symbol(*symbol)) && CANONICAL_LAST_SYMBOLS.contains(last)
}

fn is_base64_symbol(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/')
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "JPJ2DWzJbwrRkY6cPbZaJasL6bHQOM6J2Ollx4D/OHU=";

    #[test]
    fn accepts_canonical_keys() {
        assert!(is_canonical_key(KEY));
        assert!(is_canonical_key(ZERO_KEY));
    }

    #[test]
    fn rejects_wrong_lengths_encodings_and_injected_lines() {
        let doubled = KEY.repeat(2);
        let spare_bits_set = format!("{}B=", &KEY[..42]);
        let injected = format!("{KEY}\nPostUp = touch /tmp/pwned");
        for text in [
            "",
            "too-short",
            &KEY[..43],
            &doubled,
            &spare_bits_set,
            &injected,
        ] {
            assert!(!is_canonical_key(text), "{text}");
        }
    }
}
