//! How the records write a time and a date, and which ones they are read with.
//!
//! The records are read by other tools and by older versions of this library. So what is
//! accepted here is RFC 3339 for a time and year, month and day for a date, and not
//! everything that the date library can read.
use jiff::{Timestamp, civil::Date, tz::TimeZone};

/// The most digits of a fraction of a second that are kept.
const NANOSECOND_DIGITS: usize = 9;

/// The time in UTC, to the second. A fraction of a second is cut off, never rounded up.
pub(crate) fn to_the_second(time: Timestamp) -> String {
    format!("{time:.0}")
}

/// The time in UTC with its fraction of a second, if it has one, in three, six or nine
/// digits: as few of these as lose nothing.
pub(crate) fn in_full(time: Timestamp) -> String {
    let digits = match time.subsec_nanosecond() {
        0 => 0,
        nanos if nanos % 1_000_000 == 0 => 3,
        nanos if nanos % 1_000 == 0 => 6,
        _ => 9,
    };
    format!("{time:.digits$}")
}

/// The date in UTC, as the records have it: `2026-12-04`.
pub(crate) fn date_in_utc(time: Timestamp) -> String {
    time.strftime(DATE).to_string()
}

const DATE: &str = "%Y-%m-%d";

/// How a date is shown to people: `4 Dec 2026`.
pub(crate) const FOR_PEOPLE: &str = "%-d %b %Y";

/// Read an RFC 3339 time: a date, `T` or a space, a time with seconds, and `Z` or an
/// offset in hours and minutes. Anything else is `None`.
///
/// Digits past the nanosecond are dropped. A leap second, `:60`, is read as the second
/// before it, because a [`Timestamp`] has none.
pub(crate) fn read_time(text: &str) -> Option<Timestamp> {
    let (to_the_second, rest) = text.split_at_checked("0000-00-00T00:00:00".len())?;
    let separated = [
        "0000-00-00T00:00:00",
        "0000-00-00t00:00:00",
        "0000-00-00 00:00:00",
    ];
    if !separated.iter().any(|shape| has_shape(to_the_second, shape)) {
        return None;
    }
    let (fraction, zone) = match rest.strip_prefix('.') {
        Some(rest) => rest.split_at(rest.find(|c: char| !c.is_ascii_digit())?),
        None => ("0", rest),
    };
    if fraction.is_empty() {
        return None;
    }
    let fraction = &fraction[..fraction.len().min(NANOSECOND_DIGITS)];
    // RFC 3339 lets a sign be the real minus, which ISO 8601 prefers.
    let zone = zone.replacen('\u{2212}', "-", 1);
    let is_offset = (has_shape(&zone, "+00:00") || has_shape(&zone, "-00:00"))
        && zone[1..3].parse::<u8>().is_ok_and(|hours| hours < 24);
    if !is_offset && !zone.eq_ignore_ascii_case("z") {
        return None;
    }
    let time: Timestamp = format!("{to_the_second}.{fraction}{zone}").parse().ok()?;
    // An offset can put the time before the year 0 in UTC, and RFC 3339 cannot write that.
    (TimeZone::UTC.to_datetime(time).year() >= 0).then_some(time)
}

/// Read a date: year, month and day, with or without zeros in front.
pub(crate) fn read_date(text: &str) -> Option<Date> {
    Date::strptime(DATE, text).ok()
}

/// True when the text is the shape with any digit in the place of each `0`.
fn has_shape(text: &str, shape: &str) -> bool {
    text.len() == shape.len()
        && text.bytes().zip(shape.bytes()).all(|(found, expected)| match expected {
            b'0' => found.is_ascii_digit(),
            _ => found == expected,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// 12:17:13 UTC on 4 December 2026, and so many nanoseconds.
    fn time(nanos: i32) -> Timestamp {
        Timestamp::new(1_796_386_633, nanos).unwrap()
    }

    #[test]
    fn a_time_is_written_to_the_second_and_never_rounded_up() {
        for nanos in [0, 1, 500_000_000, 999_999_999] {
            assert_eq!(to_the_second(time(nanos)), "2026-12-04T12:17:13Z", "{nanos}");
        }
        let before_1970 = Timestamp::from_millisecond(-500).unwrap();
        assert_eq!(to_the_second(before_1970), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn a_time_in_full_has_no_fraction_or_three_six_or_nine_digits_of_it() {
        for (nanos, written) in [
            (0, "2026-12-04T12:17:13Z"),
            (500_000_000, "2026-12-04T12:17:13.500Z"),
            (120_000, "2026-12-04T12:17:13.000120Z"),
            (999_999_999, "2026-12-04T12:17:13.999999999Z"),
            (1, "2026-12-04T12:17:13.000000001Z"),
        ] {
            assert_eq!(in_full(time(nanos)), written);
        }
        assert_eq!(in_full(Timestamp::from_millisecond(-500).unwrap()), "1969-12-31T23:59:59.500Z");
    }

    #[test]
    fn a_date_is_the_one_in_utc() {
        for (at, written) in [
            ("2026-12-04T23:59:59.999Z", "2026-12-04"),
            ("2026-12-04T23:30:00-05:00", "2026-12-05"),
            ("2027-01-01T00:30:00+05:00", "2026-12-31"),
        ] {
            assert_eq!(date_in_utc(read_time(at).unwrap()), written, "{at}");
        }
    }

    #[test]
    fn a_time_is_read_with_any_offset_and_fraction_of_rfc_3339() {
        for (text, read) in [
            ("2026-12-04T12:17:13Z", "2026-12-04T12:17:13Z"),
            ("2026-12-04t12:17:13z", "2026-12-04T12:17:13Z"),
            ("2026-12-04 12:17:13Z", "2026-12-04T12:17:13Z"),
            ("2026-12-04T12:17:13-00:00", "2026-12-04T12:17:13Z"),
            ("2026-12-04T12:17:13+05:30", "2026-12-04T06:47:13Z"),
            ("2026-12-04T12:17:13-23:59", "2026-12-05T12:16:13Z"),
            ("2026-12-04T12:17:13\u{2212}05:00", "2026-12-04T17:17:13Z"),
            ("2026-12-04T12:17:13.5Z", "2026-12-04T12:17:13.500Z"),
            ("2026-12-04T12:17:13.1234567899Z", "2026-12-04T12:17:13.123456789Z"),
            ("2024-02-29T00:00:00Z", "2024-02-29T00:00:00Z"),
            ("2026-12-31T23:59:60Z", "2026-12-31T23:59:59Z"),
        ] {
            assert_eq!(read_time(text).map(in_full).as_deref(), Some(read), "{text}");
        }
    }

    #[test]
    fn a_time_in_another_form_is_not_read() {
        for text in [
            "",
            "Z",
            "2026-12-04",
            "2026-12-04T12:17:13",
            "2026-12-04T12:17Z",
            "2026-12-04T12Z",
            "20261204T121713Z",
            "20261204T121713.123Z",
            "2026-12-04T121713Z",
            "+002026-12-04T12:17:13Z",
            "2026-1-4T12:17:13Z",
            " 2026-12-04T12:17:13Z",
            "2026-12-04T12:17:13Z ",
            "2026-12-04T12:17:13 Z",
            "2026-12-04T12:17:13.Z",
            "2026-12-04T12:17:13.5",
            "2026-12-04T12:17:13,5Z",
            "2026-12-04T12:17:13+05",
            "2026-12-04T12:17:13+0530",
            "2026-12-04T12:17:13+05:30:15",
            "2026-12-04T12:17:13+24:00",
            "2026-12-04T12:17:13+05:60",
            "2026-12-04T12:17:13Z[UTC]",
            "2026-12-04T12:17:13-05:00[America/Toronto]",
            "2026-02-29T00:00:00Z",
            "2026-12-04T24:00:00Z",
            "2026-12-04T12:17:61Z",
            "2026-12-04T12:17:1\u{e9}Z",
        ] {
            assert_eq!(read_time(text), None, "{text}");
        }
    }

    /// Such a time would be written with a sign and six digits, which is not read.
    #[test]
    fn a_time_before_the_year_0_in_utc_is_not_read() {
        assert_eq!(read_time("0000-01-01T00:00:00+00:01"), None);
        let first = read_time("0000-01-01T00:00:00Z").unwrap();
        assert_eq!(read_time(&to_the_second(first)), Some(first));
    }

    #[test]
    fn a_date_is_read_with_or_without_zeros_and_with_nothing_after_it() {
        for text in ["2026-12-04", "2026-12-4", " 2026-12-04", "+2026-12-04"] {
            assert_eq!(read_date(text), Some(date(2026, 12, 4)), "{text}");
        }
        for text in [
            "",
            "20261204",
            "2026-12",
            "2026/12/04",
            "2026-02-29",
            "2026-13-01",
            "2026-12-04 ",
            "2026-12-04Z",
            "2026-12-04[UTC]",
            "2026-12-04T12:00:00",
        ] {
            assert_eq!(read_date(text), None, "{text}");
        }
    }

    #[test]
    fn a_day_is_shown_to_people_with_no_zero_in_front() {
        assert_eq!(time(0).strftime(FOR_PEOPLE).to_string(), "4 Dec 2026");
        assert_eq!(date(2026, 12, 23).strftime(FOR_PEOPLE).to_string(), "23 Dec 2026");
    }
}
