use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use jiff::{SignedDuration, Timestamp};
use sha2::{Digest, Sha256};

use super::throttle::make_room;

/// Remembers what was used, for as long as someone could use it again.
pub struct Once {
    memory: SignedDuration,
    used: Mutex<HashMap<[u8; 32], Timestamp>>,
}

impl Once {
    pub fn new(memory: SignedDuration) -> Self {
        Self {
            memory,
            used: Mutex::default(),
        }
    }

    /// Returns false for everyone but the first.
    pub fn use_now(&self, text: &str, now: Timestamp) -> bool {
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        make_room(&mut used, |since| *since, now, self.memory);
        let digest = Sha256::digest(text).into();
        used.insert(digest, now).is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_works_once() {
        let once = Once::new(SignedDuration::from_mins(1));
        let now = Timestamp::UNIX_EPOCH;
        assert!(once.use_now("a", now));
        assert!(!once.use_now("a", now));
        assert!(once.use_now("b", now));
    }
}
