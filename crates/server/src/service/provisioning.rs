//! Getting a configuration onto a device.

use axum::http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use perigee_core::{
    config::{ConfigOptions, client_config},
    expiry::has_expired,
    model::{Client, ClientId},
    secret::Secret,
};
use perigee_store::Tables;
use qrcode::{
    EcLevel, QrCode,
    render::{svg, unicode},
    types::QrError,
};

use super::{
    clients::{change, permitted, view},
    session::SignedIn,
};
use crate::{
    failure::{Failure, explain, refuse},
    http::call::Call,
    security::{
        log::{self, Attempt},
        throttle::Target,
        token::random_token,
    },
};

/// wg-easy uses eight, which is within reach of someone who can try often.
const TOKEN_LENGTH: usize = 16;
const LINK_LIFETIME: SignedDuration = SignedDuration::from_mins(5);
/// Some programs open a link twice before they save the file.
const LIFETIME_AFTER_USE: SignedDuration = SignedDuration::from_secs(10);

pub const NO_QR_CODE: &str = "This client keeps its private key on the device. Download the configuration template from Perigee.";

#[derive(Debug)]
pub struct NewLink {
    pub token: Secret,
    pub expires_at: String,
}

#[derive(Debug)]
pub struct Configuration {
    pub client: Client,
    pub contents: Secret,
}

pub fn configuration(call: &Call, me: &SignedIn, id: ClientId) -> Result<Configuration, Failure> {
    call.panel.read(|tables| {
        let client = permitted(tables, me, id, view)?.client;
        write(tables, client, call.panel.settings.config_options())
    })
}

pub fn write(
    tables: &Tables,
    client: Client,
    options: ConfigOptions,
) -> Result<Configuration, Failure> {
    let interface = tables.interfaces().get()?;
    let defaults = tables.interfaces().defaults()?;
    let contents = client_config(&interface, &defaults, &client, options);
    Ok(Configuration { client, contents })
}

impl Configuration {
    /// A device cannot connect with a template.
    pub fn for_qr_code(&self) -> Result<&Secret, Failure> {
        match self.client.private_key {
            Some(_) => Ok(&self.contents),
            None => Err(explain(StatusCode::CONFLICT, NO_QR_CODE)),
        }
    }
}

pub fn qr_code_as_svg(contents: &Secret) -> Result<Secret, Failure> {
    let code = qr_code(contents)?;
    let image = code.render::<svg::Color>().module_dimensions(2, 2).build();
    Ok(Secret::new(image))
}

/// Readable by a phone on a dark terminal, where letters are light.
pub fn qr_code_for_terminal(contents: &Secret) -> Result<Secret, Failure> {
    let code = qr_code(contents)?;
    let image = code
        .render::<unicode::Dense1x2>()
        .dark_color(unicode::Dense1x2::Light)
        .light_color(unicode::Dense1x2::Dark)
        .build();
    Ok(Secret::new(image))
}

/// Uses as much error correction as fits.
fn qr_code(contents: &Secret) -> Result<QrCode, Failure> {
    let mut result = Err(QrError::DataTooLong);
    for level in [EcLevel::H, EcLevel::Q, EcLevel::M, EcLevel::L] {
        result = QrCode::with_error_correction_level(contents.expose(), level);
        if !matches!(result, Err(QrError::DataTooLong)) {
            break;
        }
    }
    result.map_err(|error| match error {
        QrError::DataTooLong => explain(
            StatusCode::UNPROCESSABLE_ENTITY,
            "This configuration is too long for a QR code. Download it instead.",
        ),
        other => Failure::internal(other),
    })
}

pub fn create_one_time_link(call: &Call, me: &SignedIn, id: ClientId) -> Result<NewLink, Failure> {
    let token = random_token(TOKEN_LENGTH)?;
    let expires_at = in_milliseconds(call.now + LINK_LIFETIME);
    call.panel.save(|tables| {
        permitted(tables, me, id, change)?;
        let links = tables.one_time_links();
        Ok::<_, Failure>(links.save(id, &token, &expires_at)?)
    })?;
    Ok(NewLink { token, expires_at })
}

/// Whoever has the token gets the file, without signing in.
pub fn redeem_one_time_link(call: &Call, token: &str) -> Result<Configuration, Failure> {
    let visitor = [call.visitor_as_subject(Target::OneTimeLink)];
    call.panel.throttle.check(&visitor, call.now)?;
    let configuration = call.panel.save(|tables| {
        let Some(link) = tables.one_time_links().find(token)? else {
            return Ok(None);
        };
        if has_expired(Some(&link.expires_at), call.now) {
            let title = "One Time Link has expired";
            return Err(refuse(StatusCode::GONE, title));
        }
        let Some(saved) = tables.clients().get(link.client)? else {
            return Ok(None);
        };
        let soon = in_milliseconds(call.now + LIFETIME_AFTER_USE);
        if !has_expired(Some(&link.expires_at), call.now + LIFETIME_AFTER_USE) {
            tables.one_time_links().update_expiry(link.client, &soon)?;
        }
        write(tables, saved.client, call.panel.settings.config_options()).map(Some)
    })?;
    configuration.ok_or_else(|| {
        call.panel.throttle.failed(&visitor, call.now);
        log::report_failure(call, Attempt::OneTimeLink, None);
        refuse(StatusCode::NOT_FOUND, "Invalid One Time Link")
    })
}

/// As JavaScript writes moments, because wg-easy reads them too.
fn in_milliseconds(moment: Timestamp) -> String {
    format!("{moment:.3}")
}
