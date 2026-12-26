use std::ops::RangeInclusive;

use super::{Fields, Valid, problem::Problem, rule};
use crate::{
    model::{PeerObfuscation, SharedObfuscation},
    number::Number,
};

/// Header protection takes its nonce from the first bytes of the padding.
const SMALLEST_PROTECTED_PADDING: u32 = 12;
const LARGEST_PADDING: u32 = 1132;
/// Lower numbers are WireGuard's own message types.
const MAGIC_HEADERS: RangeInclusive<u64> = 5..=2_147_483_647;
const SIXTEEN_BITS: RangeInclusive<u64> = 0..=65_535;

/// Submitted names of the junk settings, followed by the signature packets.
pub struct ShapeNames(pub [&'static str; 3], pub [&'static str; 5]);

const OWN_SHAPE: ShapeNames = ShapeNames(["jC", "jMin", "jMax"], ["i1", "i2", "i3", "i4", "i5"]);

/// Reads the settings that new clients inherit.
pub fn packet_shape(fields: &mut Fields, names: &ShapeNames) -> Valid<PeerObfuscation> {
    let ShapeNames([count, min_size, max_size], signature_names) = names;
    let junk_count = nullable_number(fields, count, 1..=128);
    let junk_min_size = nullable_number(fields, min_size, 0..=1279);
    let junk_max_size = nullable_number(fields, max_size, 0..=1280);
    let signature_packets =
        signature_names.map(|name| fields.required(name, rule::nullable(rule::line)));
    let [i1, i2, i3, i4, i5] = signature_packets;
    Some(PeerObfuscation {
        junk_count: junk_count?,
        junk_min_size: junk_min_size?,
        junk_max_size: junk_max_size?,
        signature_packets: [i1?, i2?, i3?, i4?, i5?],
        ..PeerObfuscation::default()
    })
}

pub fn peer(fields: &mut Fields) -> Valid<PeerObfuscation> {
    let shape = packet_shape(fields, &OWN_SHAPE);
    let content_padding_addition = nullable_range(fields, "contentPaddingAddition", SIXTEEN_BITS);
    let rekey_after_time = nullable_range(fields, "rekeyAfterTime", SIXTEEN_BITS);
    let rekey_timeout = nullable_range(fields, "rekeyTimeout", SIXTEEN_BITS);
    let reject_after_time = nullable_range(fields, "rejectAfterTime", SIXTEEN_BITS);
    let keepalive_timeout = nullable_range(fields, "keepaliveTimeout", SIXTEEN_BITS);
    let max_handshake_attempts = nullable_range(fields, "maxHandshakeAttempts", SIXTEEN_BITS);
    let disable_cookies = fields.required("disableCookies", rule::nullable(rule::switch));
    Some(PeerObfuscation {
        content_padding_addition: content_padding_addition?,
        rekey_after_time: rekey_after_time?,
        rekey_timeout: rekey_timeout?,
        reject_after_time: reject_after_time?,
        keepalive_timeout: keepalive_timeout?,
        max_handshake_attempts: max_handshake_attempts?,
        disable_cookies: disable_cookies?,
        ..shape?
    })
}

pub fn shared(fields: &mut Fields) -> Valid<SharedObfuscation> {
    let header_protection_key =
        fields.required("headerProtectionKey", rule::nullable(rule::secret_key));
    let is_protected = matches!(header_protection_key, Some(Some(_)));
    let [s1, s2, s3, s4] =
        ["s1", "s2", "s3", "s4"].map(|name| padding_size(fields, name, is_protected));
    let [h1, h2, h3, h4] =
        ["h1", "h2", "h3", "h4"].map(|name| nullable_range(fields, name, MAGIC_HEADERS));
    let random_trailers = fields.required("randomTrailers", rule::nullable(rule::switch));
    Some(SharedObfuscation {
        padding_sizes: [s1?, s2?, s3?, s4?],
        magic_headers: [h1?, h2?, h3?, h4?],
        header_protection_key: header_protection_key?,
        random_trailers: random_trailers?,
    })
}

fn padding_size(
    fields: &mut Fields,
    name: &'static str,
    is_protected: bool,
) -> Valid<Option<Number>> {
    let size = nullable_number(fields, name, 0..=LARGEST_PADDING)?;
    let is_large_enough = size >= Some(Number::from(SMALLEST_PROTECTED_PADDING));
    if is_protected && !is_large_enough {
        let too_small = Problem::Explained("validation.interface.headerProtectionJunkSize");
        fields.report(name, too_small);
    }
    Some(size)
}

fn nullable_number(
    fields: &mut Fields,
    name: &str,
    limits: RangeInclusive<u32>,
) -> Valid<Option<Number>> {
    let number = fields.required(name, rule::nullable(rule::whole_number(None, limits)));
    number.map(|number| number.map(Number::from))
}

fn nullable_range(
    fields: &mut Fields,
    name: &str,
    limits: RangeInclusive<u64>,
) -> Valid<Option<String>> {
    fields.required(name, rule::nullable(rule::number_range(limits)))
}
