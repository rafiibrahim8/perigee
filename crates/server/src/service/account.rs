//! What people change about their own account.

use axum::http::{HeaderValue, StatusCode};
use perigee_core::{
    form::{PasswordChange, Profile},
    permission::UserId,
    secret::Secret,
};
use perigee_store::{Session, SessionId, Tables};

use super::{
    login,
    session::{self, SignedIn},
};
use crate::{
    failure::{Failure, refuse},
    http::call::Call,
    security::{
        log::{self, Success},
        password::Applicant,
        throttle::Subject,
        two_factor,
    },
};

pub fn update_profile(call: &Call, me: &SignedIn, profile: &Profile) -> Result<(), Failure> {
    let id = me.user().id;
    let email = profile.email.as_deref();
    // Whoever controls the address at an OAuth provider can sign in.
    let is_new_email = me.user().email.as_deref() != email;
    if is_new_email {
        me.ensure_confirmed(call)?;
    }
    call.panel.save(|tables| {
        ensure_email_is_free(tables, id, email)?;
        tables.users().update_profile(id, &profile.name, email)?;
        if is_new_email {
            log::record(call, tables, me.user(), Success::EmailChange)?;
        }
        Ok(())
    })
}

/// Allows changes that need [`SignedIn::ensure_confirmed`] for a while.
pub fn confirm(call: &Call, me: &SignedIn, password: &Secret) -> Result<(), Failure> {
    ensure_password(call, me, Some(password))?;
    if let Some(session) = me.session() {
        call.panel
            .save(|tables| tables.sessions().confirm(session.id, call.now))?;
    }
    Ok(())
}

/// Other sessions end, because someone else may have used the old password.
pub fn change_password(
    call: &Call,
    me: &SignedIn,
    change: &PasswordChange,
) -> Result<Option<HeaderValue>, Failure> {
    if me.user().password_hash.is_some() {
        ensure_password(call, me, change.current.as_ref())?;
    } else {
        me.ensure_confirmed(call)?;
    }
    let hash = call
        .panel
        .passwords
        .hash(&change.new, Applicant::known(call.visitor))?;
    let id = me.user().id;
    call.panel.save(|tables| {
        ensure_unchanged(me, tables.users().get(id)?.as_ref())?;
        tables.users().update_password(id, &hash)?;
        log::record(call, tables, me.user(), Success::PasswordChange)?;
        session::renew(call, tables, me)
    })
}

/// The new key, which does nothing until the user proves that their app has it.
pub fn prepare_two_factor(call: &Call, me: &SignedIn) -> Result<Secret, Failure> {
    me.ensure_confirmed(call)?;
    let id = me.user().id;
    let key = two_factor::generate_key()?;
    call.panel.save(|tables| {
        let user = tables.users().get(id)?;
        if user.is_none_or(|user| user.two_factor_enabled) {
            return Err(refuse(StatusCode::CONFLICT, "TOTP is already enabled"));
        }
        tables.users().prepare_two_factor(id, &key)?;
        Ok(key)
    })
}

pub fn enable_two_factor(
    call: &Call,
    me: &SignedIn,
    code: &Secret,
) -> Result<Option<HeaderValue>, Failure> {
    me.ensure_confirmed(call)?;
    let id = me.user().id;
    let subjects = [Subject::SecondFactor(id)];
    call.panel.throttle.charge(&subjects, call.now)?;
    let session = call.panel.save(|tables| {
        let user = tables.users().get(id)?;
        let user = user.filter(|user| !user.two_factor_enabled);
        let user = user.ok_or_else(|| refuse(StatusCode::CONFLICT, "TOTP is already verified"))?;
        let key = user
            .two_factor_key
            .ok_or_else(|| refuse(StatusCode::CONFLICT, "TOTP key is not set"))?;
        let period = two_factor::period_of(code, &key, call.now)
            .ok_or_else(|| refuse(StatusCode::BAD_REQUEST, "Invalid TOTP code"))?;
        tables.used_codes().forget(id)?;
        tables.used_codes().use_once(id, period)?;
        tables.users().enable_two_factor(id)?;
        log::record(call, tables, me.user(), Success::SecondFactorEnabled)?;
        session::renew(call, tables, me)
    })?;
    call.panel.throttle.succeeded(&subjects);
    Ok(session)
}

pub fn disable_two_factor(
    call: &Call,
    me: &SignedIn,
    password: &Secret,
) -> Result<Option<HeaderValue>, Failure> {
    if !me.user().two_factor_enabled {
        return Err(refuse(StatusCode::CONFLICT, "TOTP is not enabled"));
    }
    ensure_password(call, me, Some(password))?;
    let id = me.user().id;
    call.panel.save(|tables| {
        ensure_unchanged(me, tables.users().get(id)?.as_ref())?;
        tables.users().remove_two_factor(id)?;
        log::record(call, tables, me.user(), Success::SecondFactorDisabled)?;
        tables.used_codes().forget(id)?;
        session::renew(call, tables, me)
    })
}

/// Refused if it was the only way to sign in.
pub fn unlink_oauth(call: &Call, me: &SignedIn) -> Result<(), Failure> {
    let id = me.user().id;
    call.panel.save(|tables| {
        let user = tables.users().get(id)?;
        let has_password = user.is_some_and(|user| user.password_hash.is_some());
        if !has_password || !call.panel.settings.password_login {
            let reason = "Password login not enabled";
            return Err(refuse(StatusCode::CONFLICT, reason));
        }
        tables.users().update_oauth(id, None)?;
        Ok(log::record(
            call,
            tables,
            me.user(),
            Success::AccountUnlinked,
        )?)
    })
}

pub fn sessions(call: &Call, me: &SignedIn) -> Result<Vec<Session>, Failure> {
    Ok(call
        .panel
        .read(|tables| tables.sessions().of_user(me.user(), call.now))?)
}

pub fn end_session(call: &Call, me: &SignedIn, id: SessionId) -> Result<(), Failure> {
    let has_ended = call
        .panel
        .save(|tables| tables.sessions().end_one(me.user().id, id))?;
    if has_ended {
        Ok(())
    } else {
        Err(refuse(StatusCode::NOT_FOUND, "Session not found"))
    }
}

pub fn end_other_sessions(call: &Call, me: &SignedIn) -> Result<(), Failure> {
    let user = me.user().id;
    let current = me.session().map(|session| session.id);
    Ok(call.panel.save(|tables| {
        tables.sessions().end_all(user, current)?;
        session::forget_other_devices(call, tables, user)
    })?)
}

/// A stolen session must not be enough to take over the account.
fn ensure_password(call: &Call, me: &SignedIn, password: Option<&Secret>) -> Result<(), Failure> {
    let username = &me.user().username;
    let user = match password {
        Some(password) => login::user_with_password(call, username, password)?,
        None => None,
    };
    if user.is_some_and(|user| user.id == me.user().id) {
        Ok(())
    } else {
        Err(refuse(StatusCode::BAD_REQUEST, "Invalid password"))
    }
}

fn ensure_email_is_free(tables: &Tables, me: UserId, email: Option<&str>) -> Result<(), Failure> {
    let owner = email.map(|email| tables.users().by_email(email));
    let owner = owner.transpose()?.flatten();
    if owner.is_none_or(|owner| owner.id == me) {
        Ok(())
    } else {
        let message = "Another user already has this email address.";
        Err(refuse(StatusCode::CONFLICT, message))
    }
}

/// Someone may have changed the credentials while this password was checked.
fn ensure_unchanged(me: &SignedIn, now: Option<&perigee_core::model::User>) -> Result<(), Failure> {
    let before = me.user();
    let is_unchanged = now.is_some_and(|now| {
        now.password_hash == before.password_hash
            && now.two_factor_enabled == before.two_factor_enabled
    });
    if is_unchanged {
        Ok(())
    } else {
        let message = "The account has changed. Refresh and try again.";
        Err(refuse(StatusCode::CONFLICT, message))
    }
}
