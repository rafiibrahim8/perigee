use axum::http::{HeaderMap, HeaderValue, header};
use perigee_core::secret::Secret;

use crate::failure::Failure;

/// The kinds of proof a browser keeps for us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cookie {
    Session,
    /// The password was correct, the second factor is still missing.
    UnfinishedLogin,
    /// The visitor was sent to an OAuth provider.
    OAuthAttempt,
    /// Someone signed in completely with this browser before.
    KnownDevice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifetime {
    UntilBrowserCloses,
    Seconds(i64),
}

impl Cookie {
    /// Browsers accept the `__Host-` prefix only from this exact site over
    /// HTTPS, so neighbouring subdomains cannot plant a session.
    fn name(self, insecure: bool) -> &'static str {
        match (self, insecure) {
            (Self::Session, false) => "__Host-perigee",
            (Self::Session, true) => "perigee",
            (Self::UnfinishedLogin, false) => "__Host-perigee-login",
            (Self::UnfinishedLogin, true) => "perigee-login",
            (Self::OAuthAttempt, false) => "__Host-perigee-oauth",
            (Self::OAuthAttempt, true) => "perigee-oauth",
            (Self::KnownDevice, false) => "__Host-perigee-device",
            (Self::KnownDevice, true) => "perigee-device",
        }
    }

    pub fn read(self, headers: &HeaderMap, insecure: bool) -> Option<Secret> {
        let name = self.name(insecure);
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|line| line.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find(|(key, value)| *key == name && !value.is_empty())
            .map(|(_, value)| Secret::new(value))
    }

    pub fn write(
        self,
        value: &Secret,
        lifetime: Lifetime,
        insecure: bool,
    ) -> Result<HeaderValue, Failure> {
        let max_age = match lifetime {
            Lifetime::UntilBrowserCloses => String::new(),
            Lifetime::Seconds(seconds) => format!("; Max-Age={seconds}"),
        };
        self.line(value.expose(), &max_age, insecure)
    }

    pub fn remove(self, insecure: bool) -> Result<HeaderValue, Failure> {
        self.line("", "; Max-Age=0", insecure)
    }

    fn line(self, value: &str, max_age: &str, insecure: bool) -> Result<HeaderValue, Failure> {
        let name = self.name(insecure);
        let secure = if insecure { "" } else { "; Secure" };
        let line = format!("{name}={value}{max_age}; Path=/; HttpOnly{secure}; SameSite=Lax");
        let mut line = HeaderValue::from_str(&line).map_err(Failure::internal)?;
        line.set_sensitive(true);
        Ok(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_out_of_reach_for_scripts_and_other_sites() {
        let token = Secret::new("token");
        let line = |lifetime, insecure| {
            let line = Cookie::Session.write(&token, lifetime, insecure);
            line.unwrap().to_str().unwrap().to_owned()
        };
        assert_eq!(
            line(Lifetime::UntilBrowserCloses, false),
            "__Host-perigee=token; Path=/; HttpOnly; Secure; SameSite=Lax"
        );
        assert_eq!(
            line(Lifetime::Seconds(3600), true),
            "perigee=token; Max-Age=3600; Path=/; HttpOnly; SameSite=Lax"
        );
    }

    #[test]
    fn only_the_cookie_of_that_kind_is_read() {
        let mut headers = HeaderMap::new();
        let value = "theme=dark; perigee=session;perigee-login=login; __Host-perigee=secure";
        headers.insert(header::COOKIE, HeaderValue::from_static(value));
        let read = |cookie: Cookie, insecure| {
            let value = cookie.read(&headers, insecure);
            value.map(|value| value.expose().to_owned())
        };
        assert_eq!(read(Cookie::Session, true).as_deref(), Some("session"));
        assert_eq!(read(Cookie::Session, false).as_deref(), Some("secure"));
        assert_eq!(
            read(Cookie::UnfinishedLogin, true).as_deref(),
            Some("login")
        );
        assert_eq!(read(Cookie::OAuthAttempt, true), None);
    }
}
