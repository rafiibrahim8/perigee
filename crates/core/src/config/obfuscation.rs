use std::fmt::Display;

use super::setting;
use crate::{
    model::{PeerObfuscation, SharedObfuscation},
    number::Number,
    secret::Secret,
};

pub(super) fn obfuscation_lines(shared: &SharedObfuscation, own: &PeerObfuscation) -> Vec<String> {
    let [s1, s2, s3, s4] = &shared.padding_sizes;
    let [h1, h2, h3, h4] = &shared.magic_headers;
    let [i1, i2, i3, i4, i5] = &own.signature_packets;
    [
        number("Jc", own.junk_count),
        number("Jmin", own.junk_min_size),
        number("Jmax", own.junk_max_size),
        number("S1", *s1),
        number("S2", *s2),
        number("S3", *s3),
        number("S4", *s4),
        text("H1", h1.as_deref()),
        text("H2", h2.as_deref()),
        text("H3", h3.as_deref()),
        text("H4", h4.as_deref()),
        text("I1", i1.as_deref()),
        text("I2", i2.as_deref()),
        text("I3", i3.as_deref()),
        text("I4", i4.as_deref()),
        text("I5", i5.as_deref()),
        secret("HeaderProtectionKey", shared.header_protection_key.as_ref()),
        text(
            "ContentPaddingAddition",
            own.content_padding_addition.as_deref(),
        ),
        text("RekeyAfterTime", own.rekey_after_time.as_deref()),
        text("RekeyTimeout", own.rekey_timeout.as_deref()),
        text("RejectAfterTime", own.reject_after_time.as_deref()),
        text("KeepaliveTimeout", own.keepalive_timeout.as_deref()),
        text(
            "MaxHandshakeAttempts",
            own.max_handshake_attempts.as_deref(),
        ),
        switch("RandomTrailers", shared.random_trailers),
        switch("DisableCookies", own.disable_cookies),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Zero means "not used", which the file expresses by leaving the line out.
fn number(name: &str, value: Option<Number>) -> Option<String> {
    line(name, value.filter(|value| !value.is_zero()))
}

fn text(name: &str, value: Option<&str>) -> Option<String> {
    line(name, value.filter(|value| !value.is_empty()))
}

fn secret(name: &str, value: Option<&Secret>) -> Option<String> {
    line(
        name,
        value.map(Secret::expose).filter(|value| !value.is_empty()),
    )
}

fn switch(name: &str, value: Option<bool>) -> Option<String> {
    line(name, value.map(|on| if on { "on" } else { "off" }))
}

fn line(name: &str, value: Option<impl Display>) -> Option<String> {
    value.map(|value| setting(name, value))
}
