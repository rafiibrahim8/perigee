use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use jiff::{SignedDuration, Timestamp};
use perigee_core::secret::Secret;
use sha2::{Digest, Sha256};

use super::token::random_token;
use crate::failure::Failure;

const TOKEN_LENGTH: usize = 43;
const MOST_ENTRIES: usize = 1000;

/// Comparing digests does not reveal how much of a guessed token was right.
type TokenDigest = [u8; 32];

/// Remembers what visitors started and have to finish within a few minutes.
/// They only get a token, so they learn and change nothing about it.
pub struct Waiting<T> {
    patience: SignedDuration,
    entries: Mutex<HashMap<TokenDigest, (T, Timestamp)>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Found<T> {
    InTime(T),
    TooLate,
    Unknown,
}

impl<T: Clone> Waiting<T> {
    pub fn new(patience: SignedDuration) -> Self {
        Self {
            patience,
            entries: Mutex::default(),
        }
    }

    pub fn add(&self, entry: T, now: Timestamp) -> Result<Secret, Failure> {
        let token = random_token(TOKEN_LENGTH)?;
        let mut entries = self.entries();
        if entries.len() >= MOST_ENTRIES {
            entries.retain(|_, (_, since)| self.is_in_time(*since, now));
        }
        if entries.len() >= MOST_ENTRIES {
            let oldest = entries.iter().min_by_key(|(_, (_, since))| *since);
            if let Some(oldest) = oldest.map(|(digest, _)| *digest) {
                entries.remove(&oldest);
            }
        }
        entries.insert(digest(&token), (entry, now));
        Ok(token)
    }

    pub fn find(&self, token: &Secret, now: Timestamp) -> Found<T> {
        let entry = self.entries().get(&digest(token)).cloned();
        self.judge(entry, now)
    }

    /// Finds an entry that nobody can find again afterwards.
    pub fn take(&self, token: &Secret, now: Timestamp) -> Found<T> {
        let entry = self.entries().remove(&digest(token));
        self.judge(entry, now)
    }

    fn judge(&self, entry: Option<(T, Timestamp)>, now: Timestamp) -> Found<T> {
        match entry {
            None => Found::Unknown,
            Some((entry, since)) if self.is_in_time(since, now) => Found::InTime(entry),
            Some(_) => Found::TooLate,
        }
    }

    fn is_in_time(&self, since: Timestamp, now: Timestamp) -> bool {
        now.duration_since(since) <= self.patience
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<TokenDigest, (T, Timestamp)>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn digest(token: &Secret) -> TokenDigest {
    Sha256::digest(token.expose()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;
    const MINUTE: SignedDuration = SignedDuration::from_mins(1);

    #[test]
    fn entries_are_found_in_time_and_taken_once() {
        let waiting = Waiting::new(MINUTE);
        let token = waiting.add("login", NOW).unwrap();
        assert_eq!(waiting.find(&token, NOW + MINUTE), Found::InTime("login"));
        let late = NOW + MINUTE + SignedDuration::from_nanos(1);
        assert_eq!(waiting.find(&token, late), Found::TooLate);
        assert_eq!(waiting.find(&Secret::new("other"), NOW), Found::Unknown);
        assert_eq!(waiting.take(&token, NOW), Found::InTime("login"));
        assert_eq!(waiting.take(&token, NOW), Found::Unknown);
    }

    #[test]
    fn newer_entries_replace_the_oldest() {
        let waiting = Waiting::new(MINUTE);
        let first = waiting.add(0, NOW).unwrap();
        for number in 1..=MOST_ENTRIES {
            let later = SignedDuration::from_millis(i64::try_from(number).unwrap());
            waiting.add(number, NOW + later).unwrap();
        }
        assert_eq!(waiting.find(&first, NOW), Found::Unknown);
        assert_eq!(waiting.entries().len(), MOST_ENTRIES);
    }
}
