use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Mutex, PoisonError},
};

use jiff::{SignedDuration, Timestamp};
use perigee_core::model::User;
use perigee_store::{SecurityEvent, StoreError, Tables};

use crate::http::call::Call;

/// How someone failed to prove who they are. Tools such as fail2ban read these
/// words, so wg-easy's must not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Attempt {
    Password,
    Basic,
    /// Without a password that could be checked.
    MalformedBasic,
    SecondFactor,
    OneTimeLink,
    Metrics,
}

/// What an attacker who got in would do first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Success {
    Login,
    PasswordChange,
    EmailChange,
    SecondFactorEnabled,
    SecondFactorDisabled,
    AccountLinked,
    AccountUnlinked,
    AdministratorCreated,
    /// Names the changed settings, but not their values.
    SettingsChange(&'static str),
}

const LONGEST_NAME: usize = 100;
const REMEMBERED_FOR: SignedDuration = SignedDuration::from_hours(30 * 24);
const MOST_EFFORTLESS_PER_MINUTE: u32 = 20;
const MINUTE: SignedDuration = SignedDuration::from_mins(1);

impl Attempt {
    const fn name(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Basic | Self::MalformedBasic => "basic",
            Self::SecondFactor => "2fa",
            Self::OneTimeLink => "one-time-link",
            Self::Metrics => "metrics",
        }
    }

    /// Whether failing takes neither the time to check a password nor the
    /// knowledge of one.
    const fn is_effortless(self) -> bool {
        matches!(self, Self::MalformedBasic | Self::OneTimeLink)
    }
}

/// Limits how many effortless failures are saved. Saving waits for the disk,
/// and everyone else waits for that.
#[derive(Default)]
pub struct EffortlessFailures {
    latest: Mutex<HashMap<Attempt, Minute>>,
}

struct Minute {
    start: Timestamp,
    saved: u32,
}

impl EffortlessFailures {
    fn may_save(&self, attempt: Attempt, now: Timestamp) -> bool {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        let new = || Minute {
            start: now,
            saved: 0,
        };
        let minute = latest.entry(attempt).or_insert_with(new);
        // Someone may have turned the clock back.
        if now.duration_since(minute.start).abs() >= MINUTE {
            *minute = new();
        }
        let has_room = minute.saved < MOST_EFFORTLESS_PER_MINUTE;
        minute.saved += u32::from(has_room);
        has_room
    }
}

impl Success {
    const fn name(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::PasswordChange => "password-changed",
            Self::EmailChange => "email-changed",
            Self::SecondFactorEnabled => "2fa-enabled",
            Self::SecondFactorDisabled => "2fa-disabled",
            Self::AccountLinked => "oauth-linked",
            Self::AccountUnlinked => "oauth-unlinked",
            Self::AdministratorCreated => "administrator-created",
            Self::SettingsChange(_) => "settings-changed",
        }
    }
}

pub fn record(call: &Call, tables: &Tables, user: &User, what: Success) -> Result<(), StoreError> {
    let detail = match what {
        Success::SettingsChange(settings) => Some(settings.to_owned()),
        _ => None,
    };
    tables.security_log().add(&SecurityEvent {
        happened_at: call.now,
        kind: what.name().to_owned(),
        is_failure: false,
        detail,
        username: Some(user.username.clone()),
        address: call.visitor.to_string(),
    })
}

/// Wrong two-factor codes since the last change of the password. Whoever enters
/// them knows the password already.
pub fn wrong_codes(call: &Call, user: &User) -> Result<u32, StoreError> {
    let codes = Attempt::SecondFactor.name();
    let remedy = Success::PasswordChange.name();
    call.panel.read(|tables| {
        let log = tables.security_log();
        log.failures_since(&user.username, codes, remedy, call.now - REMEMBERED_FOR)
    })
}

/// The printed lines are complete, but not all of them are saved.
pub fn report_failure(call: &Call, attempt: Attempt, username: Option<&str>) {
    eprintln!("{}", line(attempt, username, call.visitor));
    let effortless = &call.panel.effortless_failures;
    if attempt.is_effortless() && !effortless.may_save(attempt, call.now) {
        return;
    }
    let saved = call.panel.save(|tables| {
        // People sometimes type their password in the wrong field. Only names
        // that exist are safe to keep.
        let user = username.map(|name| tables.users().by_username(name));
        let user = user.transpose()?.flatten();
        tables.security_log().add(&SecurityEvent {
            happened_at: call.now,
            kind: attempt.name().to_owned(),
            is_failure: true,
            detail: None,
            username: user.map(|user| user.username),
            address: call.visitor.to_string(),
        })
    });
    if let Err(error) = saved {
        eprintln!("Could not save a security event: {error}");
    }
}

fn line(attempt: Attempt, username: Option<&str>, visitor: IpAddr) -> String {
    // wg-easy does not name the user here.
    let username = username.filter(|_| attempt != Attempt::SecondFactor);
    let username = username.map_or_else(String::new, |name| {
        let name: String = name.chars().take(LONGEST_NAME).collect();
        format!(" username={}", serde_json::Value::from(name))
    });
    let kind = attempt.name();
    format!("Security failure: type={kind}{username} ip={visitor}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_look_like_those_of_wg_easy() {
        let visitor = "192.0.2.1".parse().unwrap();
        assert_eq!(
            line(Attempt::Password, Some("admin"), visitor),
            "Security failure: type=password username=\"admin\" ip=192.0.2.1"
        );
        assert_eq!(
            line(Attempt::OneTimeLink, None, visitor),
            "Security failure: type=one-time-link ip=192.0.2.1"
        );
        assert_eq!(
            line(Attempt::SecondFactor, Some("admin"), visitor),
            "Security failure: type=2fa ip=192.0.2.1"
        );
    }

    #[test]
    fn effortless_failures_are_saved_a_few_times_a_minute() {
        let failures = EffortlessFailures::default();
        let start = Timestamp::UNIX_EPOCH + MINUTE;
        let saved = |attempt, now| (0..100).filter(|_| failures.may_save(attempt, now)).count();
        assert_eq!(saved(Attempt::MalformedBasic, start), 20);
        assert_eq!(saved(Attempt::MalformedBasic, start), 0);
        assert_eq!(saved(Attempt::OneTimeLink, start), 20, "each for itself");
        assert_eq!(saved(Attempt::MalformedBasic, start + MINUTE), 20);
        let turned_back = start - MINUTE;
        assert_eq!(saved(Attempt::MalformedBasic, turned_back), 20);
    }

    #[test]
    fn a_username_cannot_forge_another_line() {
        let visitor = "192.0.2.1".parse().unwrap();
        let forged = "a\"\nSecurity failure: type=password ip=10.0.0.1";
        let line = line(Attempt::Basic, Some(forged), visitor);
        assert_eq!(line.lines().count(), 1);
        assert!(line.contains(r#"username="a\"\nSecurity"#));
        assert!(line.ends_with(" ip=192.0.2.1"));
    }
}
