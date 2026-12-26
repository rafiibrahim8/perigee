//! What a single value may look like.

use std::ops::RangeInclusive;

use serde_json::Value;

use super::problem::{Label, Problem};
use crate::{
    address::{Address, Family, Subnet},
    endpoint::is_endpoint,
    expiry::is_expiry,
    firewall_target::FirewallTarget,
    interface_name::is_device_name,
    key::{ZERO_KEY, is_canonical_key},
    routing_table::RoutingTable,
    secret::Secret,
};

type Checked<T> = Result<T, Problem>;

/// wg-easy refuses these, and it must be able to open our database.
const RESERVED_WORDS: [&str; 3] = ["__proto__", "constructor", "prototype"];
const MALFORMED_KEY: &str = "validation.stringMalformed";
const MALFORMED: Problem = Problem::Explained(MALFORMED_KEY);
const LARGEST_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
const SHORTEST_PASSWORD: u32 = 12;
const TWO_FACTOR_CODE_LENGTH: u32 = 6;

pub fn nullable<T>(rule: impl Fn(&Value) -> Checked<T>) -> impl Fn(&Value) -> Checked<Option<T>> {
    move |value| match value {
        Value::Null => Ok(None),
        _ => rule(value).map(Some),
    }
}

pub fn list<T>(rule: impl Fn(&Value) -> Checked<T>) -> impl Fn(&Value) -> Checked<Vec<T>> {
    move |value| {
        let entries = value.as_array().ok_or(Problem::Required)?;
        entries.iter().map(&rule).collect()
    }
}

pub fn choice<T: Copy>(options: &[(&'static str, T)]) -> impl Fn(&Value) -> Checked<T> {
    move |value| {
        let chosen = value.as_str().ok_or(Problem::NotAnOption)?;
        let option = options.iter().find(|(name, _)| *name == chosen);
        option
            .map(|(_, meaning)| *meaning)
            .ok_or(Problem::NotAnOption)
    }
}

pub fn switch(value: &Value) -> Checked<bool> {
    value.as_bool().ok_or(Problem::Required)
}

pub fn whole_number(label: Label, limits: RangeInclusive<u32>) -> impl Fn(&Value) -> Checked<u32> {
    move |value| {
        let number = value.as_f64().ok_or(Problem::Required)?;
        if number.fract() != 0.0 {
            return Err(Problem::NotAWholeNumber);
        }
        if number < f64::from(*limits.start()) {
            return Err(Problem::TooSmall {
                label,
                minimum: *limits.start(),
            });
        }
        if number > f64::from(*limits.end()) {
            return Err(Problem::TooLarge {
                label,
                maximum: *limits.end(),
            });
        }
        whole(number).ok_or(Problem::NotAWholeNumber)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "converting back proves that nothing was lost"
)]
fn whole(number: f64) -> Option<u32> {
    let whole = number as u32;
    #[expect(clippy::float_cmp, reason = "only an exact match is a whole number")]
    let is_exact = f64::from(whole) == number;
    is_exact.then_some(whole)
}

pub fn mtu(value: &Value) -> Checked<u32> {
    whole_number(Some("validation.mtu"), 1024..=9000)(value)
}

pub fn keepalive(value: &Value) -> Checked<u32> {
    whole_number(Some("validation.persistentKeepalive"), 0..=65_535)(value)
}

pub fn allowed_ips(value: &Value) -> Checked<Vec<String>> {
    let entries = list(address_or_subnet)(value)?;
    if entries.is_empty() {
        return Err(Problem::Explained("validation.allowedIps"));
    }
    Ok(entries)
}

pub fn dns(value: &Value) -> Checked<Vec<String>> {
    list(filled_line("validation.address"))(value)
}

pub fn host(value: &Value) -> Checked<String> {
    filled_line("validation.userConfig.host")(value)
}

pub fn port(value: &Value) -> Checked<u16> {
    let port = whole_number(Some("validation.port"), 1..=u16::MAX.into())(value)?;
    u16::try_from(port).map_err(|_| Problem::Required)
}

/// Numbers in a web address arrive as text.
pub fn number_in_query(limits: RangeInclusive<u32>) -> impl Fn(&Value) -> Checked<u32> {
    move |value| {
        let text = text(value)?.trim();
        let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        if !is_number {
            return Err(Problem::NotAWholeNumber);
        }
        let too_large = Problem::TooLarge {
            label: None,
            maximum: *limits.end(),
        };
        let number: u32 = text.parse().map_err(|_| too_large)?;
        whole_number(None, limits.clone())(&number.into())
    }
}

pub fn free_text(value: &Value) -> Checked<String> {
    text(value).and_then(unreserved).map(str::to_owned)
}

pub fn filled_text(label: &'static str) -> impl Fn(&Value) -> Checked<String> {
    move |value| filled(value, label).and_then(unreserved).map(str::to_owned)
}

pub fn line(value: &Value) -> Checked<String> {
    text(value).and_then(one_line).map(str::to_owned)
}

pub fn filled_line(label: &'static str) -> impl Fn(&Value) -> Checked<String> {
    move |value| filled(value, label).and_then(one_line).map(str::to_owned)
}

/// Reserved words stay allowed, because existing accounts may use them.
pub fn username(value: &Value) -> Checked<String> {
    filled(value, "validation.user.username").map(str::to_owned)
}

pub fn password(value: &Value) -> Checked<Secret> {
    let label = "validation.user.password";
    let password = text(value)?;
    if length(password) < SHORTEST_PASSWORD {
        return Err(Problem::TooShort {
            label,
            minimum: SHORTEST_PASSWORD,
        });
    }
    Ok(Secret::new(password))
}

pub fn backup_file(value: &Value) -> Checked<Secret> {
    text(value).map(Secret::new)
}

pub fn metrics_password(value: &Value) -> Checked<Secret> {
    filled_text("validation.general.metricsPassword")(value).map(Secret::new)
}

pub fn two_factor_code(value: &Value) -> Checked<Secret> {
    let label = "validation.user.totpCode";
    let code = text(value)?;
    if length(code) < TWO_FACTOR_CODE_LENGTH {
        return Err(Problem::TooShort {
            label,
            minimum: TWO_FACTOR_CODE_LENGTH,
        });
    }
    if length(code) > TWO_FACTOR_CODE_LENGTH {
        return Err(Problem::TooLong {
            label,
            maximum: TWO_FACTOR_CODE_LENGTH,
        });
    }
    if !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Problem::Explained(label));
    }
    Ok(Secret::new(code))
}

pub fn email(value: &Value) -> Checked<String> {
    let email = text(value)?;
    let is_email = email
        .rsplit_once('@')
        .is_some_and(|(user, domain)| is_email_user(user) && is_email_domain(domain));
    if !is_email {
        return Err(Problem::Explained("validation.user.emailInvalid"));
    }
    Ok(email.to_owned())
}

fn is_email_user(user: &str) -> bool {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"_'+-.".contains(&byte);
    !user.is_empty()
        && user.bytes().all(is_allowed)
        && !user.starts_with('.')
        && !user.ends_with(['.', '\''])
        && !user.contains("..")
}

fn is_email_domain(domain: &str) -> bool {
    let Some((parents, top_level)) = domain.rsplit_once('.') else {
        return false;
    };
    let has_valid_top_level =
        top_level.len() >= 2 && top_level.bytes().all(|byte| byte.is_ascii_alphabetic());
    let is_label = |label: &str| {
        label.starts_with(|first: char| first.is_ascii_alphanumeric())
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    has_valid_top_level && parents.split('.').all(is_label)
}

pub fn expiry(value: &Value) -> Checked<String> {
    value
        .as_str()
        .filter(|text| is_expiry(text))
        .map(str::to_owned)
        .ok_or(Problem::Explained("validation.client.expiresAtInvalid"))
}

pub fn address(family: Family, label: &'static str) -> impl Fn(&Value) -> Checked<Address> {
    move |value| {
        let address = filled(value, label)
            .and_then(one_line)?
            .parse::<Address>()
            .ok();
        address
            .filter(|address| address.family() == family)
            .ok_or(Problem::Explained(label))
    }
}

pub fn subnet(family: Family) -> impl Fn(&Value) -> Checked<Subnet> {
    move |value| {
        let text = filled(value, "validation.interface.cidr")?;
        let subnet = text.parse::<Subnet>().ok().filter(|_| text.contains('/'));
        subnet
            .filter(|subnet| subnet.family() == family)
            .ok_or(Problem::Explained("validation.interface.cidrValid"))
    }
}

pub fn address_or_subnet(value: &Value) -> Checked<String> {
    filled_line("validation.address")(value).and_then(|text| {
        let is_valid = text.parse::<Subnet>().is_ok();
        keep_if(is_valid, text, "validation.allowedIpsInvalid")
    })
}

pub fn firewall_target(value: &Value) -> Checked<String> {
    let text = filled(value, "validation.client.firewallIps")?;
    let is_valid = text.parse::<FirewallTarget>().is_ok();
    keep_if(
        is_valid,
        text.to_owned(),
        "validation.client.firewallIpsInvalid",
    )
}

pub fn endpoint(value: &Value) -> Checked<String> {
    filled_line("validation.address")(value).and_then(|text| {
        let is_valid = is_endpoint(&text);
        keep_if(is_valid, text, "validation.endpointInvalid")
    })
}

pub fn routing_table(value: &Value) -> Checked<String> {
    line(value).and_then(|text| {
        let is_valid = RoutingTable::parse(&text).is_some();
        keep_if(is_valid, text, "validation.interface.routingTable")
    })
}

pub fn device(value: &Value) -> Checked<String> {
    filled_text("validation.interface.device")(value)
        .and_then(|text| keep_if(is_device_name(&text), text, MALFORMED_KEY))
}

pub fn secret_key(value: &Value) -> Checked<Secret> {
    line(value).and_then(|text| {
        let is_valid = is_canonical_key(&text);
        keep_if(is_valid, text, "validation.keyMalformed").map(Secret::new)
    })
}

/// A key to compare with the saved one, which older releases did not check.
pub fn saved_key(value: &Value) -> Checked<String> {
    filled(value, "validation.client.publicKey").map(str::to_owned)
}

pub fn public_key(value: &Value) -> Checked<String> {
    let key = text(value)?.trim();
    let is_valid = is_canonical_key(key) && key != ZERO_KEY;
    keep_if(is_valid, key.to_owned(), "validation.client.publicKey")
}

/// A blank public key asks the panel to create the keys.
pub fn public_key_or_blank(value: &Value) -> Checked<Option<String>> {
    if text(value)?.trim().is_empty() {
        Ok(None)
    } else {
        public_key(value).map(Some)
    }
}

/// `AmneziaWG` accepts one number or an inclusive range, and silently shortens
/// numbers that do not fit.
pub fn number_range(limits: RangeInclusive<u64>) -> impl Fn(&Value) -> Checked<String> {
    move |value| {
        let compact: String = text(value)?.split_whitespace().collect();
        let (lower, upper) = compact.split_once('-').unwrap_or((&compact, &compact));
        let (Some(lower), Some(upper)) = (safe_integer(lower), safe_integer(upper)) else {
            return Err(Problem::NotANumberRange);
        };
        if lower > upper || !limits.contains(&lower) || !limits.contains(&upper) {
            Err(Problem::NotANumberRange)
        } else if lower == upper {
            Ok(lower.to_string())
        } else {
            Ok(format!("{lower}-{upper}"))
        }
    }
}

fn safe_integer(text: &str) -> Option<u64> {
    let only_digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let number = text.parse().ok().filter(|_| only_digits);
    number.filter(|number| *number <= LARGEST_SAFE_INTEGER)
}

fn keep_if(is_valid: bool, text: String, explanation: &'static str) -> Checked<String> {
    if is_valid {
        Ok(text)
    } else {
        Err(Problem::Explained(explanation))
    }
}

fn text(value: &Value) -> Checked<&str> {
    value.as_str().ok_or(Problem::Required)
}

fn filled<'a>(value: &'a Value, label: &'static str) -> Checked<&'a str> {
    match text(value)? {
        "" => Err(Problem::TooShort { label, minimum: 1 }),
        text => Ok(text),
    }
}

fn unreserved(text: &str) -> Checked<&str> {
    if RESERVED_WORDS.contains(&text) {
        Err(MALFORMED)
    } else {
        Ok(text)
    }
}

fn one_line(text: &str) -> Checked<&str> {
    if text.bytes().any(|byte| byte.is_ascii_control()) {
        Err(MALFORMED)
    } else {
        unreserved(text)
    }
}

fn length(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn number_ranges_are_saved_in_their_shortest_form() {
        let range = number_range(0..=65535);
        for (written, saved) in [
            ("7-7", "7"),
            ("007", "7"),
            (" 1 0 - 2 0 ", "10-20"),
            ("0-0", "0"),
        ] {
            assert_eq!(range(&json!(written)), Ok(saved.to_owned()), "{written}");
        }
    }

    #[test]
    fn public_keys_lose_the_spaces_around_them() {
        let key = "JPJ2DWzJbwrRkY6cPbZaJasL6bHQOM6J2Ollx4D/OHU=";
        assert_eq!(public_key(&json!(format!(" {key}\n"))), Ok(key.to_owned()));
        assert_eq!(public_key_or_blank(&json!("  ")), Ok(None));
    }

    #[test]
    fn password_length_counts_characters_instead_of_bytes() {
        assert!(password(&json!("éééééééééééé")).is_ok());
        assert!(password(&json!("ééééééééééé")).is_err());
    }
}
