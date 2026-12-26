//! Settings of the server, for administrators only.

use axum::http::StatusCode;
use perigee_core::{
    form::{DefaultsUpdate, GeneralUpdate, InterfaceUpdate, SubnetUpdate},
    model::Hooks,
    secret::Secret,
};
use perigee_store::SavedSecurityEvent;

use super::{changes::Outcome, session::Administrator};
use crate::{
    failure::{Failure, refuse},
    http::call::Call,
    security::password::{Applicant, is_hash},
};

pub fn update_general(
    call: &Call,
    _: &Administrator,
    update: &GeneralUpdate,
) -> Result<(), Failure> {
    let hash = metrics_password_hash(call, update.metrics_password.as_ref())?;
    Ok(call
        .panel
        .save(|tables| tables.general().update(update, hash.as_ref()))?)
}

/// The web interface sends an unchanged password back as the hash it got.
fn metrics_password_hash(
    call: &Call,
    password: Option<&Secret>,
) -> Result<Option<Secret>, Failure> {
    match password {
        None => Ok(None),
        Some(hash) if is_hash(hash) => Ok(Some(hash.clone())),
        Some(password) => {
            let applicant = Applicant::known(call.visitor);
            call.panel.passwords.hash(password, applicant).map(Some)
        }
    }
}

pub fn update_interface(
    call: &Call,
    _: &Administrator,
    update: &InterfaceUpdate,
) -> Result<(), Failure> {
    if update.firewall_enabled && !call.panel.tunnel.can_filter_clients() {
        let tools = if call.panel.settings.ipv6 {
            "iptables and ip6tables"
        } else {
            "iptables"
        };
        return Err(refuse(
            StatusCode::BAD_REQUEST,
            format!(
                "Per-Client Firewall requires {tools} to be installed on the host system. \
                 Please install {tools} before enabling this feature."
            ),
        ));
    }
    call.panel.commit(|tables| {
        tables.interfaces().update(update)?;
        Ok(Outcome::Changed(()))
    })
}

/// Only saves the subnets. Clients move at the next restart, because they lose
/// their connection until they get their new configuration.
pub fn stage_subnets(
    call: &Call,
    _: &Administrator,
    subnets: &SubnetUpdate,
) -> Result<(), Failure> {
    // Clients that are created during a restart use the saved subnets.
    let _turn = call.panel.wait_for_other_changes();
    call.panel.ensure_working()?;
    call.panel.save(|tables| {
        let clients = tables.clients().all()?.len();
        subnets.ipv4.ensure_room_for(clients)?;
        subnets.ipv6.ensure_room_for(clients)?;
        Ok(tables.interfaces().update_subnets(subnets)?)
    })
}

pub fn restart(call: &Call, _: &Administrator) -> Result<(), Failure> {
    call.panel.commit_and_restart(|_| Ok(()))
}

pub fn update_hooks(call: &Call, me: &Administrator, hooks: &Hooks) -> Result<(), Failure> {
    call.panel.commit(|tables| {
        if tables.interfaces().hooks()? == *hooks {
            return Ok(Outcome::Unchanged(()));
        }
        if call.panel.settings.hooks_are_locked {
            let reason = "Hooks are locked by the environment variable LOCK_HOOKS";
            return Err(refuse(StatusCode::FORBIDDEN, reason));
        }
        // Hooks can do everything on the server, even undo all other limits.
        me.signed_in().ensure_confirmed(call)?;
        tables.interfaces().update_hooks(hooks)?;
        Ok(Outcome::Changed(()))
    })
}

pub fn update_defaults(
    call: &Call,
    _: &Administrator,
    update: &DefaultsUpdate,
) -> Result<(), Failure> {
    call.panel.commit(|tables| {
        tables.interfaces().update_defaults(update)?;
        Ok(Outcome::Changed(()))
    })
}

pub fn security_events(call: &Call, _: &Administrator) -> Result<Vec<SavedSecurityEvent>, Failure> {
    Ok(call
        .panel
        .read(|tables| tables.security_log().newest_first())?)
}
