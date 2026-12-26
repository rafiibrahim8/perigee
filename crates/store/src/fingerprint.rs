use std::fmt::Write;

use sha2::{Digest, Sha256};

/// Tells whether two texts are equal without keeping the text itself. Suitable
/// for long random tokens, but not for passwords.
pub fn fingerprint(text: &str) -> String {
    let digest = Sha256::digest(text);
    digest.iter().fold(String::new(), |mut text, byte| {
        // Writing to a string cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}
