//! Finds out who is asking.

use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use base64::{Engine, prelude::BASE64_STANDARD};
use jiff::SignedDuration;
use perigee_core::{
    model::User,
    permission::{Action, Actor, Role, UserId},
    secret::Secret,
};
use perigee_store::{DeviceId, KnownDevices, NewSession, Session, Sessions, StoreError, Tables};
use zeroize::Zeroizing;

use super::login;
use crate::{
    failure::{Failure, refuse},
    http::{
        call::Call,
        cookie::{Cookie, Lifetime},
    },
    security::{
        log::{self, Attempt, Success},
        throttle::{Subject, Target},
        token::random_token,
        waiting::Found,
    },
};

const TOKEN_LENGTH: usize = 43;
/// Someone who takes over a browser later has to know the password.
const CONFIRMED_FOR: SignedDuration = SignedDuration::from_mins(10);
const LONGEST_BROWSER_NAME: usize = 200;
/// What our own pages say about their requests. Without them, a request counts
/// as deliberate and meant for whoever is signed in.
const SHOWN_ACCOUNT: HeaderName = HeaderName::from_static("panel-account");
const AUTOMATIC: HeaderName = HeaderName::from_static("panel-automatic");

/// Proves that someone signed in. Only this module can make one.
#[derive(Debug)]
pub struct SignedIn {
    user: User,
    session: Option<Session>,
}

/// Proves that an administrator signed in.
#[derive(Debug)]
pub struct Administrator(SignedIn);

impl SignedIn {
    pub fn user(&self) -> &User {
        &self.user
    }

    pub fn actor(&self) -> Actor {
        Actor {
            id: self.user.id,
            role: self.user.role,
        }
    }

    /// Absent for scripts, which send the password with every request.
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    /// For changes that would let a thief of this session stay for good.
    pub fn ensure_confirmed(&self, call: &Call) -> Result<(), Failure> {
        let is_recent = self
            .session
            .as_ref()
            .is_none_or(|session| call.now.duration_since(session.confirmed_at) < CONFIRMED_FOR);
        if is_recent {
            return Ok(());
        }
        Err(refuse(
            StatusCode::FORBIDDEN,
            if self.user.password_hash.is_some() {
                "Confirm your password first"
            } else {
                "Sign in again first"
            },
        ))
    }

    /// Receiving a request can take a while, in which the access may have ended.
    pub fn recheck(self, call: &Call) -> Result<Self, Failure> {
        if self.session.is_some() {
            return authenticate_session(call);
        }
        let user = call.panel.read(|tables| tables.users().get(self.user.id))?;
        if user.is_some_and(|user| user == self.user) {
            Ok(self)
        } else {
            Err(refuse(StatusCode::UNAUTHORIZED, "Session failed"))
        }
    }

    pub fn ensure_may(&self, action: Action) -> Result<(), Failure> {
        if self.actor().may(action) {
            Ok(())
        } else {
            Err(refuse(StatusCode::FORBIDDEN, "Permission denied"))
        }
    }

    pub fn into_administrator(self) -> Result<Administrator, Failure> {
        self.ensure_may(Action::Administer)?;
        Ok(Administrator(self))
    }

    pub fn is_administrator(&self) -> bool {
        self.user.role == Role::Admin
    }
}

impl Administrator {
    pub fn signed_in(&self) -> &SignedIn {
        &self.0
    }

    pub fn recheck(self, call: &Call) -> Result<Self, Failure> {
        self.0.recheck(call)?.into_administrator()
    }
}

/// Accepts a session, or a password in every request for scripts.
pub fn authenticate(call: &Call) -> Result<SignedIn, Failure> {
    if let Some(me) = from_session(call)? {
        return Ok(me);
    }
    if let Some(token) = call.cookie(Cookie::UnfinishedLogin)
        && let Found::InTime(_) = call.panel.unfinished_logins.find(&token, call.now)
    {
        return Err(refuse(StatusCode::UNAUTHORIZED, "Authentication pending"));
    }
    match call.header(header::AUTHORIZATION) {
        Some(credentials) => with_password(call, credentials),
        None => Err(refuse(
            StatusCode::UNAUTHORIZED,
            "Session failed. No Authorization",
        )),
    }
}

/// Accepts a session only. The web interface asks this to see whether it has to
/// show the login page.
pub fn authenticate_session(call: &Call) -> Result<SignedIn, Failure> {
    from_session(call)?.ok_or_else(|| refuse(StatusCode::UNAUTHORIZED, "Not authenticated"))
}

fn from_session(call: &Call) -> Result<Option<SignedIn>, Failure> {
    let Some(token) = call.cookie(Cookie::Session) else {
        return Ok(None);
    };
    let found = call
        .panel
        .read(|tables| tables.sessions().find(&token, call.now))?;
    let Some((session, user)) = found else {
        return Ok(None);
    };
    ensure_shown_account(call, &user)?;
    if !is_automatic(call) && Sessions::needs_touch(&session, call.now) {
        call.panel
            .save(|tables| tables.sessions().touch(session.id, call.now))?;
    }
    ensure_enabled(&user)?;
    Ok(Some(SignedIn {
        user,
        session: Some(session),
    }))
}

/// Another tab may have signed in as somebody else. A page that still shows the
/// first account must not change the second one.
fn ensure_shown_account(call: &Call, user: &User) -> Result<(), Failure> {
    let shown = call.header(SHOWN_ACCOUNT);
    if shown.is_none_or(|shown| shown == user.id.0.to_string()) {
        Ok(())
    } else {
        Err(refuse(
            StatusCode::UNAUTHORIZED,
            "Another account signed in",
        ))
    }
}

/// An open page asks again and again by itself, which does not mean that anyone
/// is there.
fn is_automatic(call: &Call) -> bool {
    call.header(AUTOMATIC).is_some()
}

fn ensure_enabled(user: &User) -> Result<(), Failure> {
    if user.enabled {
        Ok(())
    } else {
        Err(refuse(StatusCode::FORBIDDEN, "User is disabled"))
    }
}

fn with_password(call: &Call, credentials: &str) -> Result<SignedIn, Failure> {
    login::ensure_password_login(call)?;
    let (username, password) = match basic_credentials(credentials) {
        Ok(credentials) => credentials,
        Err(username) => {
            let visitor = [call.visitor_as_subject(Target::Password)];
            call.panel.throttle.charge(&visitor, call.now)?;
            log::report_failure(call, Attempt::MalformedBasic, username.as_deref());
            let reason = "Invalid Basic Authorization";
            return Err(refuse(StatusCode::BAD_REQUEST, reason));
        }
    };
    // A second factor would be worthless if the password alone were enough.
    let user = login::user_with_password(call, &username, &password)?
        .filter(|user| !user.two_factor_enabled);
    let Some(user) = user else {
        log::report_failure(call, Attempt::Basic, Some(&username));
        return Err(refuse(StatusCode::UNAUTHORIZED, "Session failed"));
    };
    if let Err(refusal) = ensure_enabled(&user) {
        log::report_failure(call, Attempt::Basic, Some(&username));
        return Err(refusal);
    }
    Ok(SignedIn {
        user,
        session: None,
    })
}

/// Without a password, only the name is returned, if there is one.
fn basic_credentials(header: &str) -> Result<(String, Secret), Option<String>> {
    let encoded = header.strip_prefix("Basic ").ok_or(None)?;
    let decoded = Zeroizing::new(BASE64_STANDARD.decode(encoded).map_err(|_| None)?);
    let text = std::str::from_utf8(&decoded).map_err(|_| None)?;
    let (username, password) = text.split_once(':').ok_or(None)?;
    if username.is_empty() {
        return Err(None);
    }
    if password.is_empty() {
        return Err(Some(username.to_owned()));
    }
    Ok((username.to_owned(), Secret::new(password)))
}

/// Whether this user signed in completely with this browser before.
pub fn known_device(call: &Call, user: UserId) -> Result<Option<DeviceId>, Failure> {
    let known = call.panel.read(|tables| find_device(call, tables, user))?;
    Ok(known.map(|(device, _)| device))
}

fn find_device(
    call: &Call,
    tables: &Tables,
    user: UserId,
) -> Result<Option<(DeviceId, Secret)>, StoreError> {
    let token = call.cookie(Cookie::KnownDevice);
    let Some(token) = token.filter(|token| token.expose().len() == TOKEN_LENGTH) else {
        return Ok(None);
    };
    let device = tables.known_devices().find(&token, user, call.now)?;
    Ok(device.map(|device| (device, token)))
}

/// Starts a session and returns its cookies. An earlier session of the same
/// browser ends, so nobody can prepare one for someone else.
pub fn start(
    call: &Call,
    tables: &Tables,
    user: &User,
    is_remembered: bool,
) -> Result<Vec<HeaderValue>, Failure> {
    if let Some(earlier) = call.cookie(Cookie::Session) {
        tables.sessions().end(&earlier)?;
    }
    let lifetime = if is_remembered {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "too large values become the largest one"
        )]
        Lifetime::Seconds(tables.general().session_timeout()? as i64)
    } else {
        Lifetime::UntilBrowserCloses
    };
    log::record(call, tables, user, Success::Login)?;
    Ok(vec![
        save(call, tables, user, lifetime)?,
        remember_device(call, tables, user)?,
    ])
}

fn remember_device(call: &Call, tables: &Tables, user: &User) -> Result<HeaderValue, Failure> {
    let devices = tables.known_devices();
    let token = if let Some((device, token)) = find_device(call, tables, user.id)? {
        devices.touch(device, call.now)?;
        token
    } else {
        let token = random_token(TOKEN_LENGTH)?;
        let device = devices.add(&token, user.id, call.now)?;
        // It may have the number of a browser that was forgotten.
        call.panel.throttle.succeeded(&[
            Subject::KnownDevice(device),
            Subject::SecondFactorOnKnownDevice(device),
        ]);
        token
    };
    let lifetime = Lifetime::Seconds(KnownDevices::REMEMBERED_FOR.as_secs());
    Cookie::KnownDevice.write(&token, lifetime, call.panel.settings.insecure)
}

/// Replaces the session after the password or the second factor changed, which
/// ends all others. Scripts have no session to replace.
pub fn renew(
    call: &Call,
    tables: &Tables,
    signed_in: &SignedIn,
) -> Result<Option<HeaderValue>, Failure> {
    let user_id = signed_in.user.id;
    tables.sessions().end_all(user_id, None)?;
    forget_other_devices(call, tables, user_id)?;
    let Some(session) = &signed_in.session else {
        return Ok(None);
    };
    let user = tables.users().get(user_id)?;
    let user = user.ok_or_else(|| Failure::internal("the signed-in user is gone"))?;
    let lifetime = session
        .expires_at
        .map_or(Lifetime::UntilBrowserCloses, |end| {
            Lifetime::Seconds(end.duration_since(call.now).as_secs())
        });
    save(call, tables, &user, lifetime).map(Some)
}

/// Someone else may have signed in with them.
pub fn forget_other_devices(call: &Call, tables: &Tables, user: UserId) -> Result<(), StoreError> {
    let this_one = find_device(call, tables, user)?;
    let this_one = this_one.map(|(device, _)| device);
    tables.known_devices().forget_all(user, this_one)
}

fn save(
    call: &Call,
    tables: &Tables,
    user: &User,
    lifetime: Lifetime,
) -> Result<HeaderValue, Failure> {
    let token = random_token(TOKEN_LENGTH)?;
    let expires_at = match lifetime {
        Lifetime::UntilBrowserCloses => None,
        Lifetime::Seconds(seconds) => Some(
            call.now
                .saturating_add(SignedDuration::from_secs(seconds))
                .map_err(Failure::internal)?,
        ),
    };
    let browser = call.header(header::USER_AGENT).unwrap_or_default();
    let browser: String = browser.chars().take(LONGEST_BROWSER_NAME).collect();
    let session = NewSession {
        token: &token,
        user,
        expires_at,
        address: &call.visitor.to_string(),
        browser: &browser,
    };
    tables.sessions().start(&session, call.now)?;
    Cookie::Session.write(&token, lifetime, call.panel.settings.insecure)
}

pub fn end(call: &Call) -> Result<HeaderValue, Failure> {
    if let Some(token) = call.cookie(Cookie::Session) {
        call.panel.save(|tables| tables.sessions().end(&token))?;
    }
    Cookie::Session.remove(call.panel.settings.insecure)
}
