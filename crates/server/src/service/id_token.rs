//! Checks the token in which an `OpenID Connect` provider says who signed in.

use jiff::Timestamp;
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{Jwk, JwkSet, PublicKeyUse},
};
use perigee_core::secret::Secret;
use serde::Deserialize;
use serde_json::Value;

use crate::failure::Failure;

/// Clocks of different computers never agree exactly.
const CLOCK_TOLERANCE_SECONDS: i64 = 60;

const SIGNED_WITH_CLIENT_SECRET: [Algorithm; 3] =
    [Algorithm::HS256, Algorithm::HS384, Algorithm::HS512];

pub struct Expected<'a> {
    pub issuer: &'a str,
    pub audience: &'a str,
    pub client_secret: &'a Secret,
    pub nonce: &'a str,
    pub now: Timestamp,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: Audience,
    azp: Option<String>,
    exp: i64,
    nonce: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Several(Vec<String>),
}

/// Returns the provider's own name for the user.
pub fn subject(
    token: &str,
    expected: &Expected,
    provider_keys: impl FnOnce() -> Result<Value, Failure>,
) -> Result<String, String> {
    let header = decode_header(token).map_err(|_| "the ID token is malformed")?;
    let algorithm = header.alg;
    // The algorithm decides which key counts, so a public key can never be
    // mistaken for the shared secret.
    let key = if SIGNED_WITH_CLIENT_SECRET.contains(&algorithm) {
        DecodingKey::from_secret(expected.client_secret.expose().as_bytes())
            .map_err(|_| "the client secret is too short for this signature")?
    } else {
        let keys = provider_keys().map_err(|_| "its keys are unavailable")?;
        public_key(keys, header.kid.as_deref(), algorithm)?
    };
    let claims: Claims = decode(token, &key, &signature_only(algorithm))
        .map_err(|_| "the ID token has an invalid signature")?
        .claims;
    check(&claims, expected)?;
    Ok(claims.sub)
}

/// The library checks the signature, and [`check`] the rest with our clock.
fn signature_only(algorithm: Algorithm) -> Validation {
    let mut validation = Validation::new(algorithm);
    validation.validate_exp = false;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();
    validation
}

fn public_key(
    keys: Value,
    wanted: Option<&str>,
    algorithm: Algorithm,
) -> Result<DecodingKey, &'static str> {
    let keys: JwkSet = serde_json::from_value(keys).map_err(|_| "its keys are malformed")?;
    let is_suitable = |key: &&Jwk| {
        let is_for_signatures =
            !matches!(key.common.public_key_use, Some(PublicKeyUse::Encryption));
        let has_name = wanted.is_none_or(|name| key.common.key_id.as_deref() == Some(name));
        is_for_signatures && has_name && fits(key, algorithm)
    };
    let mut suitable = keys.keys.iter().filter(is_suitable);
    let key = suitable
        .next()
        .ok_or("its key for this ID token is missing")?;
    if wanted.is_none() && suitable.next().is_some() {
        return Err("the ID token does not say which key signed it");
    }
    DecodingKey::from_jwk(key).map_err(|_| "its key is unusable")
}

fn fits(key: &Jwk, algorithm: Algorithm) -> bool {
    DecodingKey::from_jwk(key).is_ok_and(|key| key.family() == algorithm.family())
}

fn check(claims: &Claims, expected: &Expected) -> Result<(), &'static str> {
    let is_for_us = match &claims.aud {
        Audience::One(audience) => audience == expected.audience,
        // Others who may use this token could pass it on to us.
        Audience::Several(audiences) => {
            audiences
                .iter()
                .any(|audience| audience == expected.audience)
                && (audiences.len() == 1 || claims.azp.is_some())
        }
    };
    let is_requested_by_us = claims
        .azp
        .as_ref()
        .is_none_or(|party| party == expected.audience);
    if claims.iss != expected.issuer {
        Err("the ID token comes from someone else")
    } else if !is_for_us || !is_requested_by_us {
        Err("the ID token is for someone else")
    } else if claims.nonce.as_deref() != Some(expected.nonce) {
        Err("the ID token belongs to another login")
    } else if claims.exp.saturating_add(CLOCK_TOLERANCE_SECONDS) <= expected.now.as_second() {
        Err("the ID token has expired")
    } else if claims.sub.is_empty() {
        Err("the ID token names nobody")
    } else {
        Ok(())
    }
}
