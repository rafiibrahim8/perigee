use jiff::{
    Timestamp,
    civil::{Date, Time},
    tz::TimeZone,
};

/// Accepts a day such as `2026-12-24`, or a moment that names its time zone,
/// such as `2026-12-24T10:00:00Z`.
pub fn is_expiry(text: &str) -> bool {
    match text.split_once('T') {
        Some((day, time)) => is_day(day) && is_time_with_zone(time),
        None => is_day(text),
    }
}

/// Without a date, access never ends. A day ends it when it begins, in universal
/// time. A saved text that cannot be read counts as expired, so it never grants
/// access by accident.
pub fn has_expired(expires_at: Option<&str>, now: Timestamp) -> bool {
    expires_at
        .filter(|text| !text.is_empty())
        .is_some_and(|text| moment(text).is_none_or(|moment| now >= moment))
}

fn moment(text: &str) -> Option<Timestamp> {
    if text.contains('T') {
        return text.parse().ok();
    }
    let day: Date = text.parse().ok()?;
    let midnight = TimeZone::UTC.to_timestamp(day.to_datetime(Time::midnight()));
    midnight.ok()
}

fn is_day(text: &str) -> bool {
    let Some([year, month, day]) = split_digits(text, '-', [4, 2, 2]) else {
        return false;
    };
    let parts = (year.parse(), month.parse(), day.parse());
    matches!(parts, (Ok(year), Ok(month), Ok(day)) if Date::new(year, month, day).is_ok())
}

fn is_time_with_zone(text: &str) -> bool {
    if let Some(time) = text.strip_suffix('Z') {
        return is_time(time);
    }
    text.split_once(['+', '-']).is_some_and(|(time, offset)| {
        is_time(time) && split_digits(offset, ':', [2, 2]).is_some_and(is_hour_and_minute)
    })
}

fn is_time(text: &str) -> bool {
    let (whole, has_valid_fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, !fraction.is_empty() && is_digits(fraction)),
        None => (text, true),
    };
    has_valid_fraction
        && split_digits(whole, ':', [2, 2, 2]).is_some_and(|[hour, minute, second]| {
            is_hour_and_minute([hour, minute]) && second < "60"
        })
}

fn is_hour_and_minute([hour, minute]: [&str; 2]) -> bool {
    hour < "24" && minute < "60"
}

/// Splits text into groups of digits that have exactly the given widths.
fn split_digits<const N: usize>(
    text: &str,
    separator: char,
    widths: [usize; N],
) -> Option<[&str; N]> {
    let groups: Vec<_> = text.split(separator).collect();
    let groups: [&str; N] = groups.try_into().ok()?;
    let is_valid = groups
        .iter()
        .zip(widths)
        .all(|(group, width)| group.len() == width && is_digits(group));
    is_valid.then_some(groups)
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn access_ends_exactly_at_the_chosen_moment() {
        for (expires_at, last_valid, first_expired) in [
            ("2026-12-24", "2026-12-23T23:59:59Z", "2026-12-24T00:00:00Z"),
            (
                "2026-12-24T10:00:00+02:00",
                "2026-12-24T07:59:59Z",
                "2026-12-24T08:00:00Z",
            ),
        ] {
            assert!(!has_expired(Some(expires_at), at(last_valid)));
            assert!(has_expired(Some(expires_at), at(first_expired)));
        }
    }

    #[test]
    fn only_a_missing_expiry_lasts_forever() {
        assert!(!has_expired(None, Timestamp::MAX));
        assert!(!has_expired(Some(""), Timestamp::MAX));
        assert!(has_expired(Some("someday"), Timestamp::UNIX_EPOCH));
    }
}
