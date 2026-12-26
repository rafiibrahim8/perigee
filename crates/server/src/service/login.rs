//! Proving who you are: a password, then perhaps a code from an app.

use axum::http::{HeaderValue, StatusCode};
use perigee_core::{
    form::{Login, TwoFactorCode},
    model::User,
    permission::UserId,
    secret::Secret,
};

use super::session;
use crate::{
    failure::{Failure, refuse},
    http::{
        call::Call,
        cookie::{Cookie, Lifetime},
    },
    security::{
        log::{self, Attempt},
        password::Applicant,
        throttle::{Subject, Target},
        two_factor,
        waiting::Found,
    },
};

const NOBODY: UserId = UserId(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Password,
    OAuth,
}

/// Someone who proved the first factor, and still has to prove the second.
#[derive(Debug, Clone)]
pub struct UnfinishedLogin {
    user: User,
    method: Method,
    is_remembered: bool,
}

/// How far a login got, and the cookies that remember it.
#[derive(Debug)]
pub struct Progress {
    pub needs_second_factor: bool,
    pub cookies: Vec<HeaderValue>,
}

#[derive(Debug)]
pub enum SecondFactor {
    Correct(Vec<HeaderValue>),
    Wrong,
    TooLate(Vec<HeaderValue>),
}

pub fn ensure_password_login(call: &Call) -> Result<(), Failure> {
    if call.panel.settings.password_login {
        Ok(())
    } else {
        Err(refuse(
            StatusCode::FORBIDDEN,
            "Password authentication is disabled",
        ))
    }
}

pub fn with_password(call: &Call, login: &Login) -> Result<Progress, Failure> {
    ensure_password_login(call)?;
    let Some(user) = user_with_password(call, &login.username, &login.password)? else {
        log::report_failure(call, Attempt::Password, Some(&login.username));
        return Err(refuse(
            StatusCode::UNAUTHORIZED,
            "Invalid username or password",
        ));
    };
    proceed(call, user, Method::Password, login.remember)
}

/// Continues after the first factor was proven.
pub fn proceed(
    call: &Call,
    user: User,
    method: Method,
    is_remembered: bool,
) -> Result<Progress, Failure> {
    ensure_enabled(&user)?;
    let insecure = call.panel.settings.insecure;
    if user.two_factor_enabled {
        let end_of_session = session::end(call)?;
        let unfinished = UnfinishedLogin {
            user,
            method,
            is_remembered,
        };
        let token = call.panel.unfinished_logins.add(unfinished, call.now)?;
        let lifetime = Lifetime::UntilBrowserCloses;
        let unfinished = Cookie::UnfinishedLogin.write(&token, lifetime, insecure)?;
        return Ok(Progress {
            needs_second_factor: true,
            cookies: vec![end_of_session, unfinished],
        });
    }
    let mut cookies = call
        .panel
        .save(|tables| session::start(call, tables, &user, is_remembered))?;
    cookies.push(Cookie::UnfinishedLogin.remove(insecure)?);
    Ok(Progress {
        needs_second_factor: false,
        cookies,
    })
}

/// Finds the user if the password is correct. A wrong name takes as long as a
/// wrong password, and both slow down whoever keeps trying.
pub fn user_with_password(
    call: &Call,
    username: &str,
    password: &Secret,
) -> Result<Option<User>, Failure> {
    let panel = call.panel;
    let turn = panel.passwords.take_turn(applicant(call, username)?)?;
    let now = panel.now();
    let user = panel.read(|tables| tables.users().by_username(username))?;
    // Asked even if the user does not exist, so that the time tells nothing.
    let id = user.as_ref().map_or(NOBODY, |user| user.id);
    let device = session::known_device(call, id)?;
    let address = call.visitor_as_subject(Target::Password);
    let account = Subject::account(username);
    let is_familiar = panel.throttle.is_familiar(&account, &address, now);
    let counted = match device {
        Some(device) => vec![Subject::KnownDevice(device)],
        None => vec![address.clone(), account.clone()],
    };
    let slowed_down = if device.is_none() && is_familiar {
        std::slice::from_ref(&address)
    } else {
        &counted
    };
    panel.throttle.check(slowed_down, now)?;

    let hash = user.as_ref().and_then(|user| user.password_hash.as_ref());
    if !turn.is_correct(password, hash) {
        panel.throttle.failed(&counted, now);
        return Ok(None);
    }
    // Failures of the address stay. Otherwise someone with an account here
    // could sign in after every few guesses at another one.
    let proven = device.map_or_else(|| account.clone(), Subject::KnownDevice);
    panel.throttle.succeeded(&[proven]);
    panel.throttle.becomes_familiar(&account, &address, now);
    Ok(user)
}

/// Only decides where to wait. Whatever counts for the login is read afterwards,
/// because it may have changed by then.
fn applicant(call: &Call, username: &str) -> Result<Applicant, Failure> {
    let user = call
        .panel
        .read(|tables| tables.users().by_username(username))?;
    let id = user.map_or(NOBODY, |user| user.id);
    Ok(match session::known_device(call, id)? {
        Some(_) => Applicant::known(call.visitor),
        None => Applicant::stranger(call.visitor),
    })
}

pub fn with_second_factor(call: &Call, form: &TwoFactorCode) -> Result<SecondFactor, Failure> {
    let panel = call.panel;
    let Some(token) = call.cookie(Cookie::UnfinishedLogin) else {
        return Err(no_unfinished_login());
    };
    let forget = Cookie::UnfinishedLogin.remove(panel.settings.insecure)?;
    let login = match panel.unfinished_logins.find(&token, call.now) {
        Found::Unknown => return Err(no_unfinished_login()),
        Found::TooLate => return Ok(SecondFactor::TooLate(vec![forget])),
        Found::InTime(login) => login,
    };

    // Whoever knows the password could otherwise keep its owner waiting.
    let device = session::known_device(call, login.user.id)?;
    let subjects = [device.map_or(
        Subject::SecondFactor(login.user.id),
        Subject::SecondFactorOnKnownDevice,
    )];
    panel.throttle.charge(&subjects, call.now)?;
    let cookies = panel.save(|tables| {
        let user = tables.users().get(login.user.id)?;
        // Whoever changed the password meanwhile did so to keep others out.
        let user = user.filter(|user| {
            user.password_hash == login.user.password_hash
                && user.two_factor_key == login.user.two_factor_key
        });
        let Some(user) = user else {
            return Ok(None);
        };
        let key = user.two_factor_key.as_ref();
        let period = key.and_then(|key| two_factor::period_of(&form.code, key, call.now));
        let is_correct = match period {
            Some(period) => tables.used_codes().use_once(user.id, period)?,
            None => false,
        };
        if !is_correct {
            return Ok(None);
        }
        ensure_enabled(&user)?;
        session::start(call, tables, &user, login.is_remembered).map(Some)
    })?;
    let Some(mut cookies) = cookies else {
        let username = &login.user.username;
        log::report_failure(call, Attempt::SecondFactor, Some(username));
        return Ok(SecondFactor::Wrong);
    };
    panel.throttle.succeeded(&subjects);
    panel.unfinished_logins.take(&token, call.now);
    cookies.push(forget);
    Ok(SecondFactor::Correct(cookies))
}

/// How the visitor started a login that still needs a second factor.
pub fn unfinished(call: &Call) -> Result<Method, Failure> {
    let token = call.cookie(Cookie::UnfinishedLogin);
    let found = token.map(|token| call.panel.unfinished_logins.find(&token, call.now));
    match found {
        Some(Found::InTime(login)) => Ok(login.method),
        _ => Err(no_unfinished_login()),
    }
}

pub fn cancel(call: &Call) -> Result<HeaderValue, Failure> {
    if let Some(token) = call.cookie(Cookie::UnfinishedLogin) {
        call.panel.unfinished_logins.take(&token, call.now);
    }
    Cookie::UnfinishedLogin.remove(call.panel.settings.insecure)
}

fn ensure_enabled(user: &User) -> Result<(), Failure> {
    if user.enabled {
        Ok(())
    } else {
        Err(refuse(StatusCode::UNAUTHORIZED, "User disabled"))
    }
}

fn no_unfinished_login() -> Failure {
    refuse(StatusCode::UNAUTHORIZED, "No pending authentication")
}
