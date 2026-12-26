//! A visit to an OAuth provider. The visitor's browser keeps it, so strangers
//! cannot fill our memory with visits that never come back.

use jiff::{SignedDuration, Timestamp};
use perigee_core::{model::OAuthProvider, permission::UserId, secret::Secret};

use crate::{
    failure::Failure,
    security::{seal::Seal, token::random_token},
    settings::{provider_id, provider_named},
};

pub const TIME_TO_RETURN: SignedDuration = SignedDuration::from_mins(5);

const ID_LENGTH: usize = 22;
const LOGIN: &str = "login";

/// What must come back unchanged from the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub provider: OAuthProvider,
    pub purpose: Purpose,
    /// Everything above and the start, in the form that the browser keeps.
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Login,
    /// Connects the provider's account to the user who is signed in.
    Link(UserId),
}

impl Attempt {
    pub fn new(provider: OAuthProvider, purpose: Purpose, now: Timestamp) -> Result<Self, Failure> {
        let id = random_token(ID_LENGTH)?;
        let goal = match purpose {
            Purpose::Login => LOGIN.to_owned(),
            Purpose::Link(user) => user.0.to_string(),
        };
        let (id, provider_id, start) = (id.expose(), provider_id(provider), now.as_second());
        Ok(Self {
            provider,
            purpose,
            text: format!("{id}.{provider_id}.{goal}.{start}"),
        })
    }

    pub fn to_cookie(&self, seal: &Seal) -> Result<Secret, Failure> {
        let mark = self.derived(seal, "cookie")?;
        Ok(Secret::new(format!("{}.{}", self.text, mark.expose())))
    }

    /// Absent if it is not from us, or too old.
    pub fn from_cookie(cookie: &Secret, seal: &Seal, now: Timestamp) -> Option<Self> {
        let (text, mark) = cookie.expose().rsplit_once('.')?;
        if !seal.is_genuine("cookie", text, mark) {
            return None;
        }
        let mut parts = text.split('.').skip(1);
        let provider = provider_named(parts.next()?)?;
        let purpose = match parts.next()? {
            LOGIN => Purpose::Login,
            user => Purpose::Link(UserId(user.parse().ok()?)),
        };
        let start = Timestamp::from_second(parts.next()?.parse().ok()?).ok()?;
        (now.duration_since(start) <= TIME_TO_RETURN).then(|| Self {
            provider,
            purpose,
            text: text.to_owned(),
        })
    }

    pub fn state(&self, seal: &Seal) -> Result<Secret, Failure> {
        self.derived(seal, "state")
    }

    pub fn nonce(&self, seal: &Seal) -> Result<Secret, Failure> {
        self.derived(seal, "nonce")
    }

    pub fn verifier(&self, seal: &Seal) -> Result<Secret, Failure> {
        self.derived(seal, "verifier")
    }

    pub fn as_text(&self) -> &str {
        &self.text
    }

    fn derived(&self, seal: &Seal, purpose: &str) -> Result<Secret, Failure> {
        seal.mark(purpose, &self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    #[test]
    fn a_browser_can_only_return_what_it_got() {
        let seal = Seal::new().unwrap();
        for purpose in [Purpose::Login, Purpose::Link(UserId(7))] {
            let attempt = Attempt::new(OAuthProvider::Oidc, purpose, NOW).unwrap();
            let cookie = attempt.to_cookie(&seal).unwrap();
            let read = |cookie: &str, now| Attempt::from_cookie(&Secret::new(cookie), &seal, now);
            let in_time = NOW + TIME_TO_RETURN;
            assert_eq!(read(cookie.expose(), in_time), Some(attempt));
            let late = in_time + SignedDuration::from_secs(1);
            assert_eq!(read(cookie.expose(), late), None);
            let forged = cookie
                .expose()
                .replace(".7.", ".1.")
                .replace("oidc", "github");
            assert_eq!(read(&forged, NOW), None);
            assert_eq!(read("", NOW), None);
        }
    }

    #[test]
    fn a_browser_learns_nothing_from_its_cookie() {
        let seal = Seal::new().unwrap();
        let attempt = Attempt::new(OAuthProvider::Oidc, Purpose::Login, NOW).unwrap();
        let cookie = attempt.to_cookie(&seal).unwrap();
        let secrets = [
            attempt.state(&seal),
            attempt.nonce(&seal),
            attempt.verifier(&seal),
        ];
        let secrets = secrets.map(Result::unwrap);
        for (index, secret) in secrets.iter().enumerate() {
            assert!(!cookie.expose().contains(secret.expose()));
            assert!(!secrets[..index].contains(secret));
        }
    }
}
