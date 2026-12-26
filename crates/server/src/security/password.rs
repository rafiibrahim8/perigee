use std::{
    net::IpAddr,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
};

use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::http::StatusCode;
use perigee_core::secret::Secret;

use super::network::{ONE_CUSTOMER, is_local, network_of};
use crate::failure::{Failure, refuse};

/// Each calculation takes 64 MiB of memory, on purpose.
const MOST_AT_ONCE: usize = 2;
const LONGEST_QUEUE: usize = 16;
const MOST_WAITING_PER_VISITOR: usize = 8;

const MEMORY_KIB: u32 = 64 * 1024;
const ROUNDS: u32 = 3;
const LANES: u32 = 4;

/// Hashes that someone pastes must not take the whole computer to verify.
const MOST_MEMORY_KIB: u32 = 128 * 1024;
const MOST_ROUNDS: u32 = 10;

/// Checked for accounts that do not exist, so that a wrong name takes as long
/// as a wrong password. Nobody knows a password for it.
const HASH_OF_NOBODY: &str = "$argon2id$v=19$m=65536,t=3,p=4$jsh6z1/SbZHYAiO/Ww9HZw$ikzkoXWqc2b0Pc4O8ZNJjp1xKZSb7SNM/3dPMNUPk9Y";

/// Hashes and verifies passwords, a few at a time.
#[derive(Default)]
pub struct Passwords {
    crowd: Mutex<Crowd>,
    left: Condvar,
}

#[derive(Default)]
struct Crowd {
    working: usize,
    waiting: Vec<Applicant>,
}

/// Someone who needs a calculation. Known people have a queue of their own, so
/// that strangers cannot take all places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applicant {
    is_known: bool,
    network: IpAddr,
    /// Many visitors may share it, for example behind a proxy.
    is_local: bool,
}

impl Applicant {
    pub fn known(address: IpAddr) -> Self {
        Self::new(address, true)
    }

    pub fn stranger(address: IpAddr) -> Self {
        Self::new(address, false)
    }

    fn new(address: IpAddr, is_known: bool) -> Self {
        Self {
            is_known,
            network: network_of(address, ONE_CUSTOMER),
            is_local: is_local(address),
        }
    }
}

impl Crowd {
    fn has_room_for(&self, applicant: Applicant) -> bool {
        let queue = self.waiting.iter();
        let queue = queue.filter(|other| other.is_known == applicant.is_known);
        let own = queue.clone().filter(|other| **other == applicant).count();
        let may_wait = applicant.is_local || own < MOST_WAITING_PER_VISITOR;
        may_wait && queue.count() < LONGEST_QUEUE
    }

    fn stops_waiting(&mut self, applicant: Applicant) {
        let place = self.waiting.iter().position(|other| *other == applicant);
        if let Some(place) = place {
            self.waiting.swap_remove(place);
        }
    }
}

/// The right to do one calculation now.
pub struct Turn<'a> {
    passwords: &'a Passwords,
}

impl Passwords {
    pub fn take_turn(&self, applicant: Applicant) -> Result<Turn<'_>, Failure> {
        let mut crowd = self.crowd();
        if !crowd.has_room_for(applicant) {
            return Err(refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                "Too many logins at once. Try again in a moment.",
            ));
        }
        crowd.waiting.push(applicant);
        let mut crowd = self
            .left
            .wait_while(crowd, |crowd| crowd.working >= MOST_AT_ONCE)
            .unwrap_or_else(PoisonError::into_inner);
        crowd.stops_waiting(applicant);
        crowd.working += 1;
        Ok(Turn { passwords: self })
    }

    pub fn hash(&self, password: &Secret, applicant: Applicant) -> Result<Secret, Failure> {
        let _turn = self.take_turn(applicant)?;
        let parameters = Params::new(MEMORY_KIB, ROUNDS, LANES, None).map_err(Failure::internal)?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, parameters);
        let hash: PasswordHashText = argon2
            .hash_password(password.expose().as_bytes())
            .map_err(Failure::internal)?;
        Ok(Secret::new(hash.to_string()))
    }

    fn crowd(&self) -> MutexGuard<'_, Crowd> {
        self.crowd.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

type PasswordHashText = PasswordHash;

impl Turn<'_> {
    pub fn is_correct(&self, password: &Secret, hash: Option<&Secret>) -> bool {
        let text = hash.map_or(HASH_OF_NOBODY, Secret::expose);
        let is_match = PasswordHash::new(text).is_ok_and(|hash| {
            Argon2::default()
                .verify_password(password.expose().as_bytes(), &hash)
                .is_ok()
        });
        is_match && hash.is_some()
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.passwords.crowd().working -= 1;
        self.passwords.left.notify_one();
    }
}

/// Whether this is already a hash, rather than a password.
pub fn is_hash(text: &Secret) -> bool {
    PasswordHash::new(text.expose()).is_ok_and(|hash| {
        Algorithm::try_from(hash.algorithm.as_str()).is_ok()
            && hash.hash.is_some()
            && Params::try_from(&hash).is_ok_and(|parameters| {
                parameters.m_cost() <= MOST_MEMORY_KIB && parameters.t_cost() <= MOST_ROUNDS
            })
    })
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use super::*;

    fn stranger(address: &str) -> Applicant {
        Applicant::stranger(address.parse().unwrap())
    }

    fn known(address: &str) -> Applicant {
        Applicant::known(address.parse().unwrap())
    }

    fn is_correct(password: &str, hash: Option<&Secret>) -> bool {
        let passwords = Passwords::default();
        let turn = passwords.take_turn(known("192.0.2.1")).unwrap();
        turn.is_correct(&Secret::new(password), hash)
    }

    #[test]
    fn only_the_same_password_is_correct() {
        let applicant = known("192.0.2.1");
        let hash = Passwords::default().hash(&Secret::new("correct horse"), applicant);
        let hash = hash.unwrap();
        assert!(hash.expose().starts_with("$argon2id$v=19$m=65536,t=3,p=4$"));
        assert!(is_correct("correct horse", Some(&hash)));
        assert!(!is_correct("Correct horse", Some(&hash)));
        assert!(!is_correct("", Some(&hash)));
    }

    #[test]
    fn passwords_saved_by_wg_easy_still_work() {
        // Made by wg-easy for the password "comparison-only-password".
        let hash = Secret::new(include_str!("../../tests/wg-easy-hash.txt").trim());
        assert!(is_correct("comparison-only-password", Some(&hash)));
    }

    #[test]
    fn nobody_can_sign_in_without_a_usable_hash() {
        for hash in ["", "plain text", "$argon2id$v=19$m=65536,t=3,p=4$"] {
            assert!(!is_correct("plain text", Some(&Secret::new(hash))));
        }
        assert!(!is_correct("anything", None));
    }

    #[test]
    fn harmful_hashes_are_treated_as_passwords() {
        assert!(is_hash(&Secret::new(HASH_OF_NOBODY)));
        for text in [
            HASH_OF_NOBODY.replace("m=65536", "m=131073"),
            HASH_OF_NOBODY.replace("t=3", "t=11"),
            HASH_OF_NOBODY.replace("argon2id", "scrypt"),
            "$argon2id$v=19$m=65536,t=3,p=4".to_owned(),
            "a password".to_owned(),
        ] {
            assert!(!is_hash(&Secret::new(text.clone())), "{text}");
        }
    }

    /// Lets everyone wait at once, tells who is sent away, and then serves the rest.
    fn sent_away(applicants: &[Applicant]) -> Vec<Applicant> {
        let passwords = Passwords::default();
        let busy = [(); MOST_AT_ONCE].map(|()| passwords.take_turn(known("::1")).unwrap());
        let passwords = &passwords;
        let sent_away = thread::scope(|scope| {
            let mut sent_away = Vec::new();
            for &applicant in applicants {
                let waiting = passwords.crowd().waiting.len();
                let request = scope.spawn(move || passwords.take_turn(applicant).map(drop));
                while passwords.crowd().waiting.len() == waiting && !request.is_finished() {
                    thread::sleep(Duration::from_millis(1));
                }
                if request.is_finished() {
                    assert!(request.join().unwrap().is_err());
                    sent_away.push(applicant);
                }
            }
            drop(busy);
            sent_away
        });
        assert!(passwords.crowd().waiting.is_empty());
        assert!(passwords.take_turn(stranger("192.0.2.1")).is_ok());
        sent_away
    }

    #[test]
    fn a_crowd_waits_and_a_larger_one_is_sent_away() {
        let mut crowd: Vec<_> = (1..=LONGEST_QUEUE + 1)
            .map(|number| stranger(&format!("192.0.2.{number}")))
            .collect();
        assert_eq!(sent_away(&crowd), crowd[LONGEST_QUEUE..]);
        crowd.pop();
        crowd.push(known("192.0.2.1"));
        assert_eq!(sent_away(&crowd), []);
    }

    #[test]
    fn nobody_takes_all_places_alone() {
        for (first, neighbour) in [
            ("192.0.2.1", "192.0.2.1"),
            ("2001:db8::1", "2001:db8:0:9::1"),
        ] {
            for applicant in [stranger, known] {
                let mut crowd = vec![applicant(first); MOST_WAITING_PER_VISITOR];
                crowd.extend([applicant(neighbour), applicant("198.51.100.1")]);
                assert_eq!(sent_away(&crowd), [applicant(neighbour)]);
            }
        }
    }

    #[test]
    fn visitors_behind_one_proxy_are_not_taken_for_one() {
        for proxy in ["172.17.0.1", "::1", "fd00::1"] {
            assert_eq!(sent_away(&[stranger(proxy); LONGEST_QUEUE]), []);
        }
    }
}
