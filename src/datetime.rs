//! String timestamps in the API, logs, and SVOD events.
#[cfg(unix)]
use std::ffi::OsStr;

#[cfg(unix)]
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime, fmt::temporal::DateTimePrinter, tz::Offset};

/// Current time in the server's local time zone.
pub fn server_now() -> ZonedDateTime {
    #[cfg(unix)]
    {
        Timestamp::now().to_zoned_datetime(server_zone(
            std::env::var_os("TZ").as_deref(),
            OsStr::new("/etc/localtime"),
        ))
    }
    #[cfg(not(unix))]
    {
        ZonedDateTime::now()
    }
}

#[cfg(unix)]
fn server_zone(tz_env: Option<&OsStr>, localtime: &OsStr) -> TimeZone {
    // Chrono treated TZ=localtime as /etc/localtime, while Jiff looks for a relative path.
    if tz_env == Some(OsStr::new("localtime")) {
        return TimeZone::try_system_with_tz_env(Some(localtime.as_encoded_bytes()))
            .unwrap_or(TimeZone::UTC);
    }
    TimeZone::system()
}

/// Current time with the server's offset, without a time zone name in square brackets.
pub fn now_str() -> String {
    let now = server_now();
    rfc3339(now.timestamp(), now.offset())
}

/// UTC with the numeric offset `+00:00` for API string fields.
pub fn utc_rfc3339(timestamp: Timestamp) -> String {
    rfc3339(timestamp, Offset::UTC)
}

fn rfc3339(timestamp: Timestamp, offset: Offset) -> String {
    // In legacy timestamps, fractional seconds have 0, 3, 6, or 9 digits.
    let digits = match timestamp.subsec_nanosecond() {
        0 => 0,
        ns if ns % 1_000_000 == 0 => 3,
        ns if ns % 1_000 == 0 => 6,
        _ => 9,
    };
    DateTimePrinter::new()
        .precision(Some(digits))
        .timestamp_with_offset_to_string(&timestamp, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn localtime_preserves_date_and_year_across_midnight() -> anyhow::Result<()> {
        let path = std::env::temp_dir().join(format!("svod-tz-{}", uuid::Uuid::new_v4()));
        // TZif v1: one UTC+3 zone with no transitions.
        let mut tzif = [0; 54];
        tzif[..4].copy_from_slice(b"TZif");
        tzif[39] = 1;
        tzif[43] = 4;
        tzif[44..48].copy_from_slice(&10_800_i32.to_be_bytes());
        tzif[50..].copy_from_slice(b"MSK\0");
        std::fs::write(&path, tzif)?;

        let zone = server_zone(Some(OsStr::new("localtime")), path.as_os_str());
        std::fs::remove_file(path)?;

        let ts: Timestamp = "2025-12-31T21:30:00Z".parse()?;
        let local = ts.to_zoned_datetime(zone);
        assert_eq!(local.date().to_string(), "2026-01-01");
        assert_eq!(
            rfc3339(local.timestamp(), local.offset()),
            "2026-01-01T00:30:00+03:00"
        );
        Ok(())
    }

    #[test]
    fn timestamp_preserves_precision_and_local_date() -> anyhow::Result<()> {
        for fraction in ["", ".120", ".123450", ".123456780"] {
            let input = format!("2024-02-29T23:15:00{fraction}+00:00");
            let ts = input.parse()?;
            assert_eq!(utc_rfc3339(ts), input);
            assert_eq!(
                rfc3339(ts, Offset::constant(3)),
                format!("2024-03-01T02:15:00{fraction}+03:00")
            );
        }
        Ok(())
    }
}
