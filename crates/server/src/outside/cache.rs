use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use jiff::{SignedDuration, Timestamp};
use serde_json::Value;
use tokio::sync::Semaphore;

const MOST_WAITING: usize = 8;
const PAUSE_AFTER_FAILURE: SignedDuration = SignedDuration::from_secs(10);
const OLDEST_SUBSTITUTE: SignedDuration = SignedDuration::from_mins(10);

/// Remembers an answer for a while. Whoever asks first waits for it, and a few
/// others wait with them instead of asking again.
pub struct Cache<T> {
    pause_after_failure: SignedDuration,
    memory: Mutex<Memory<T>>,
    asking: Mutex<()>,
    places: Semaphore,
}

struct Memory<T> {
    answer: Option<Answer<T>>,
    ask_again_at: Timestamp,
}

#[derive(Clone)]
struct Answer<T> {
    value: T,
    since: Timestamp,
    fresh_until: Timestamp,
}

impl<T: Clone> Cache<T> {
    pub fn new(pause_after_failure: SignedDuration) -> Self {
        Self {
            pause_after_failure,
            memory: Mutex::new(Memory {
                answer: None,
                ask_again_at: Timestamp::MIN,
            }),
            asking: Mutex::new(()),
            places: Semaphore::new(MOST_WAITING),
        }
    }

    /// `ask` also says how long its answer may be repeated. If it fails, or too
    /// many are waiting for it, a slightly older answer has to do.
    pub fn get(
        &self,
        now: Timestamp,
        ask: impl FnOnce() -> Option<(T, SignedDuration)>,
    ) -> Option<T> {
        if !self.is_time_to_ask(now) {
            return self.known(now);
        }
        let Ok(_place) = self.places.try_acquire() else {
            return self.known(now);
        };
        let _turn = lock(&self.asking);
        if !self.is_time_to_ask(now) {
            return self.known(now);
        }
        let after = |pause| now.saturating_add(pause).unwrap_or(now);
        let asked = ask();
        let mut memory = lock(&self.memory);
        memory.ask_again_at = after(self.pause_after_failure);
        if let Some((value, lifetime)) = asked {
            memory.ask_again_at = after(lifetime);
            memory.answer = Some(Answer {
                value,
                since: now,
                fresh_until: after(lifetime),
            });
        }
        drop(memory);
        self.known(now)
    }

    /// For what stays useful however old it is.
    pub fn latest(&self) -> Option<T> {
        let memory = lock(&self.memory);
        memory.answer.as_ref().map(|answer| answer.value.clone())
    }

    pub fn is_time_to_ask(&self, now: Timestamp) -> bool {
        now >= lock(&self.memory).ask_again_at
    }

    fn known(&self, now: Timestamp) -> Option<T> {
        let memory = lock(&self.memory);
        let answer = memory.answer.as_ref()?;
        let is_usable =
            now < answer.fresh_until || now.duration_since(answer.since) < OLDEST_SUBSTITUTE;
        is_usable.then(|| answer.value.clone())
    }
}

type Document = Cache<Value>;

/// What other servers publish, by address.
#[derive(Default)]
pub struct Documents(Mutex<HashMap<String, Arc<Document>>>);

impl Documents {
    pub fn at(&self, address: &str) -> Arc<Document> {
        let mut documents = lock(&self.0);
        let document = documents
            .entry(address.to_owned())
            .or_insert_with(|| Arc::new(Cache::new(PAUSE_AFTER_FAILURE)));
        Arc::clone(document)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Timestamp = Timestamp::UNIX_EPOCH;
    const MINUTE: SignedDuration = SignedDuration::from_mins(1);
    const SECOND: SignedDuration = SignedDuration::from_secs(1);

    fn cache() -> Cache<i32> {
        Cache::new(10 * SECOND)
    }

    #[test]
    fn answers_are_repeated_until_they_are_too_old() {
        let cache = cache();
        assert_eq!(cache.get(START, || Some((1, MINUTE))), Some(1));
        let almost = START + MINUTE - SECOND;
        assert_eq!(cache.get(almost, || Some((2, MINUTE))), Some(1));
        assert_eq!(cache.get(START + MINUTE, || Some((3, MINUTE))), Some(3));
    }

    #[test]
    fn a_failure_is_not_repeated_at_once_and_hides_no_good_answer() {
        let cache = cache();
        assert_eq!(cache.get(START, || None), None);
        assert_eq!(cache.get(START + SECOND, || Some((1, MINUTE))), None);
        let later = START + 10 * SECOND;
        assert_eq!(cache.get(later, || Some((1, MINUTE))), Some(1));
        assert_eq!(cache.get(later + 2 * MINUTE, || None), Some(1));
        assert_eq!(cache.get(later + 10 * MINUTE, || None), None);
        let moment_later = later + 10 * MINUTE + SECOND;
        assert_eq!(cache.get(moment_later, || None), None, "too old by now");
    }

    #[test]
    fn a_slow_answer_does_not_hold_everyone() {
        let cache = cache();
        cache.get(START, || Some((7, MINUTE)));
        let _waiting = cache.places.try_acquire_many(8).unwrap();
        let ask = |after| cache.get(START + after, || Some((8, MINUTE)));
        assert_eq!(ask(2 * MINUTE), Some(7));
        assert_eq!(ask(10 * MINUTE), None);
    }
}
