use std::{
    collections::HashMap,
    hash::Hash,
    net::IpAddr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use jiff::{SignedDuration, Timestamp};
use perigee_core::permission::UserId;
use perigee_store::DeviceId;
use sha2::{Digest, Sha256};

use super::network::{ONE_CUSTOMER, ONE_LINE, is_local, network_of};
use crate::failure::{Failure, too_many_attempts};

const MOST_ENTRIES: usize = 10_000;
/// Failures count until nobody has failed for this long.
const MEMORY: SignedDuration = SignedDuration::from_hours(1);
const FAMILIAR_FOR: SignedDuration = SignedDuration::from_hours(30 * 24);

/// Who or what someone keeps guessing at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    Address(Target, IpAddr),
    /// A digest, because visitors may send names of any length.
    Account([u8; 32]),
    SecondFactor(UserId),
    /// Counts instead of all others, so that strangers cannot slow it down.
    KnownDevice(DeviceId),
    /// Apart from the passwords, because a correct one must not bring new
    /// attempts at the second factor.
    SecondFactorOnKnownDevice(DeviceId),
}

/// A program with an outdated metrics password must not keep people at the same
/// address from signing in, so each of these counts for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Password,
    Metrics,
    OneTimeLink,
    OAuth,
}

impl Subject {
    pub fn account(name: &str) -> Self {
        Self::Account(Sha256::digest(name).into())
    }

    pub fn address(target: Target, address: IpAddr) -> Self {
        let ipv6_bits = match target {
            // Failing costs a provider and us work, not only the visitor.
            Target::OAuth => ONE_CUSTOMER,
            Target::Password | Target::Metrics | Target::OneTimeLink => ONE_LINE,
        };
        Self::Address(target, network_of(address, ipv6_bits))
    }

    fn patience(&self) -> Patience {
        match self {
            // Behind a proxy that is not configured, everyone shares its
            // address. One attacker must not keep all others out.
            Self::Address(_, address) if is_local(*address) => Patience::new(10, 10),
            // Anyone can fail on purpose for someone else's account.
            Self::Account(_) => Patience::new(10, 10),
            // Whoever fails the second factor already knows the password.
            Self::Address(..)
            | Self::SecondFactor(_)
            | Self::KnownDevice(_)
            | Self::SecondFactorOnKnownDevice(_) => Patience::new(5, 15 * 60),
        }
    }
}

struct Patience {
    free_attempts: u32,
    longest_wait_seconds: i64,
}

impl Patience {
    const fn new(free_attempts: u32, longest_wait_seconds: i64) -> Self {
        Self {
            free_attempts,
            longest_wait_seconds,
        }
    }

    /// Doubles with every failure after the free ones.
    fn wait_after(&self, failures: u32) -> SignedDuration {
        let Some(excess) = failures.checked_sub(self.free_attempts) else {
            return SignedDuration::ZERO;
        };
        let seconds = 1_i64.checked_shl(excess).filter(|seconds| *seconds > 0);
        let longest = self.longest_wait_seconds;
        SignedDuration::from_secs(seconds.unwrap_or(longest).min(longest))
    }
}

#[derive(Clone, Copy)]
struct Failures {
    count: u32,
    latest: Timestamp,
}

type Counters = HashMap<Subject, Failures>;

/// Counted apart, because strangers can use any number of addresses, and invent
/// any number of names. That must not push out what others failed at.
#[derive(Default)]
struct AllCounters {
    addresses: Counters,
    accounts: Counters,
    existing_users: Counters,
}

impl AllCounters {
    fn with(&mut self, subject: &Subject) -> &mut Counters {
        match subject {
            Subject::Address(..) => &mut self.addresses,
            Subject::Account(_) => &mut self.accounts,
            Subject::SecondFactor(_)
            | Subject::KnownDevice(_)
            | Subject::SecondFactorOnKnownDevice(_) => &mut self.existing_users,
        }
    }
}

/// Slows down guessing. It never locks anyone out for good, because then
/// anyone could lock out the administrator.
#[derive(Default)]
pub struct Throttle {
    failures: Mutex<AllCounters>,
    familiar: Mutex<HashMap<(Subject, Subject), Timestamp>>,
}

impl Throttle {
    pub fn check(&self, subjects: &[Subject], now: Timestamp) -> Result<(), Failure> {
        check(&mut lock(&self.failures), subjects, now)
    }

    pub fn failed(&self, subjects: &[Subject], now: Timestamp) {
        count(&mut lock(&self.failures), subjects, now);
    }

    /// Counts the attempt as a failure until [`Self::succeeded`] says
    /// otherwise, so that attempts at the same moment do not slip through.
    pub fn charge(&self, subjects: &[Subject], now: Timestamp) -> Result<(), Failure> {
        let mut failures = lock(&self.failures);
        check(&mut failures, subjects, now)?;
        count(&mut failures, subjects, now);
        Ok(())
    }

    pub fn succeeded(&self, subjects: &[Subject]) {
        let mut failures = lock(&self.failures);
        for subject in subjects {
            failures.with(subject).remove(subject);
        }
    }

    /// Someone who signed in from an address before is not slowed down there
    /// when others fail to sign in to the same account.
    pub fn becomes_familiar(&self, account: &Subject, address: &Subject, now: Timestamp) {
        let mut familiar = lock(&self.familiar);
        make_room(&mut familiar, |since| *since, now, FAMILIAR_FOR);
        familiar.insert((account.clone(), address.clone()), now);
    }

    pub fn is_familiar(&self, account: &Subject, address: &Subject, now: Timestamp) -> bool {
        let since = lock(&self.familiar)
            .get(&(account.clone(), address.clone()))
            .copied();
        since.is_some_and(|since| now.duration_since(since) < FAMILIAR_FOR)
    }
}

fn check(failures: &mut AllCounters, subjects: &[Subject], now: Timestamp) -> Result<(), Failure> {
    let waits = subjects.iter().filter_map(|subject| {
        let failed = failures.with(subject).get(subject)?;
        let wait = subject.patience().wait_after(failed.count);
        Some(failed.latest.saturating_add(wait).ok()?.duration_since(now))
    });
    match waits.max() {
        Some(wait) if wait.is_positive() => {
            let seconds = u64::try_from(wait.as_secs()).unwrap_or(0);
            Err(too_many_attempts(seconds + 1))
        }
        _ => Ok(()),
    }
}

fn count(failures: &mut AllCounters, subjects: &[Subject], now: Timestamp) {
    for subject in subjects {
        let failures = failures.with(subject);
        make_room(failures, |failed| failed.latest, now, MEMORY);
        let entry = failures.entry(subject.clone()).or_insert(Failures {
            count: 0,
            latest: now,
        });
        let is_old = now.duration_since(entry.latest) >= MEMORY;
        entry.count = if is_old {
            1
        } else {
            entry.count.saturating_add(1)
        };
        entry.latest = now;
    }
}

fn lock<T>(entries: &Mutex<T>) -> MutexGuard<'_, T> {
    entries.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Drops what no longer matters, or else the oldest entry.
pub(super) fn make_room<K: Eq + Hash + Clone, V>(
    entries: &mut HashMap<K, V>,
    moment: impl Fn(&V) -> Timestamp,
    now: Timestamp,
    memory: SignedDuration,
) {
    if entries.len() < MOST_ENTRIES {
        return;
    }
    entries.retain(|_, entry| now.duration_since(moment(entry)) < memory);
    if entries.len() >= MOST_ENTRIES {
        let oldest = entries.iter().min_by_key(|(_, entry)| moment(entry));
        if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
            entries.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    fn public_address() -> Subject {
        Subject::address(Target::Password, "192.0.2.1".parse().unwrap())
    }

    fn after(seconds: i64) -> Timestamp {
        NOW + SignedDuration::from_secs(seconds)
    }

    fn fail(throttle: &Throttle, subject: &Subject, times: u32) {
        for _ in 0..times {
            throttle.failed(std::slice::from_ref(subject), NOW);
        }
    }

    fn is_free(throttle: &Throttle, subject: &Subject, seconds: i64) -> bool {
        throttle
            .check(std::slice::from_ref(subject), after(seconds))
            .is_ok()
    }

    #[test]
    fn waiting_times_grow_up_to_a_limit() {
        let subject = public_address();
        for (failures, wait) in [(4, 0), (5, 1), (6, 2), (10, 32), (15, 900), (4000, 900)] {
            let throttle = Throttle::default();
            fail(&throttle, &subject, failures);
            assert!(is_free(&throttle, &subject, wait), "{failures}");
            assert!(
                wait == 0 || !is_free(&throttle, &subject, wait - 1),
                "{failures}"
            );
        }
    }

    #[test]
    fn success_and_time_clear_the_failures() {
        let throttle = Throttle::default();
        let subject = public_address();
        fail(&throttle, &subject, 20);
        throttle.succeeded(std::slice::from_ref(&subject));
        assert!(is_free(&throttle, &subject, 0));

        fail(&throttle, &subject, 20);
        throttle.failed(std::slice::from_ref(&subject), after(3600));
        assert!(is_free(&throttle, &subject, 3600));
    }

    #[test]
    fn the_strictest_subject_decides() {
        let throttle = Throttle::default();
        let account = Subject::account("admin");
        fail(&throttle, &account, 11);
        let both = [public_address(), account];
        let Err(Failure::Refused(refusal)) = throttle.check(&both, NOW) else {
            panic!("the attempt was allowed");
        };
        assert_eq!(refusal.retry_after_seconds, Some(3));
        assert!(is_free(&throttle, &public_address(), 0));
    }

    #[test]
    fn nobody_can_lock_out_others_for_long() {
        for subject in [
            Subject::account("admin"),
            Subject::address(Target::Password, "172.17.0.1".parse().unwrap()),
        ] {
            let throttle = Throttle::default();
            fail(&throttle, &subject, 10_000);
            assert!(is_free(&throttle, &subject, 10), "{subject:?}");
        }
    }

    #[test]
    fn neighbouring_ipv6_addresses_are_one_visitor() {
        let subject = |text: &str| Subject::address(Target::Password, text.parse().unwrap());
        assert_eq!(subject("2001:db8::1"), subject("2001:db8::ffff:1:2:3"));
        assert_ne!(subject("2001:db8::1"), subject("2001:db8:0:1::1"));
        assert_eq!(subject("::ffff:192.0.2.1"), subject("192.0.2.1"));
        assert_ne!(subject("192.0.2.1"), subject("192.0.2.2"));
    }

    #[test]
    fn familiar_addresses_belong_to_one_account() {
        let throttle = Throttle::default();
        let address = public_address();
        let admin = Subject::account("admin");
        throttle.becomes_familiar(&admin, &address, NOW);
        assert!(throttle.is_familiar(&admin, &address, NOW));
        assert!(!throttle.is_familiar(&Subject::account("other"), &address, NOW));
        let elsewhere = Subject::address(Target::Password, "192.0.2.2".parse().unwrap());
        assert!(!throttle.is_familiar(&admin, &elsewhere, NOW));
        assert!(!throttle.is_familiar(&admin, &address, after(31 * 24 * 3600)));
    }

    #[test]
    fn attempts_at_the_same_moment_are_counted_one_by_one() {
        let throttle = Throttle::default();
        let subject = [Subject::SecondFactor(UserId(1))];
        let allowed = (0..100).filter(|_| throttle.charge(&subject, NOW).is_ok());
        assert_eq!(allowed.count(), 5);
        throttle.succeeded(&subject);
        assert!(throttle.charge(&subject, NOW).is_ok());
    }

    #[test]
    fn many_attackers_cannot_fill_the_memory() {
        let throttle = Throttle::default();
        for number in 0..u32::try_from(MOST_ENTRIES).unwrap() + 50 {
            let address = IpAddr::from(number.to_be_bytes());
            throttle.failed(
                &[Subject::Address(Target::Password, address)],
                after(number.into()),
            );
        }
        assert!(lock(&throttle.failures).addresses.len() <= MOST_ENTRIES);
    }

    #[test]
    fn many_addresses_and_names_bring_no_new_attempts_at_anything_else() {
        let throttle = Throttle::default();
        let device = DeviceId(1);
        let guessed = [
            Subject::account("admin"),
            Subject::SecondFactor(UserId(1)),
            Subject::KnownDevice(device),
            Subject::SecondFactorOnKnownDevice(device),
        ];
        for subject in &guessed {
            fail(&throttle, subject, 20);
        }
        for number in 0..u32::try_from(MOST_ENTRIES).unwrap() + 50 {
            let address = Subject::Address(Target::OneTimeLink, number.to_be_bytes().into());
            throttle.failed(&[address], after(1));
        }
        assert!(
            guessed
                .iter()
                .all(|subject| !is_free(&throttle, subject, 2))
        );
        for number in 0..MOST_ENTRIES + 50 {
            throttle.failed(&[Subject::account(&number.to_string())], after(1));
        }
        let of_users = &guessed[1..];
        assert!(
            of_users
                .iter()
                .all(|subject| !is_free(&throttle, subject, 2))
        );
    }
}
