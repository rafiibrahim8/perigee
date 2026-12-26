use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};

/// What a value inside a web address must escape.
pub const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
