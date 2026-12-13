//! Строковые метки времени в API, журнале и событиях СВОД.
use jiff::{Timestamp, ZonedDateTime, fmt::temporal::DateTimePrinter, tz::Offset};

/// Текущий момент со смещением сервера, без имени зоны в квадратных скобках.
pub fn now_str() -> String {
    let now = ZonedDateTime::now();
    rfc3339(now.timestamp(), now.offset())
}

/// UTC с числовым смещением `+00:00` для строковых полей API.
pub fn utc_rfc3339(timestamp: Timestamp) -> String {
    rfc3339(timestamp, Offset::UTC)
}

fn rfc3339(timestamp: Timestamp, offset: Offset) -> String {
    // В старых метках доли секунды занимают 0, 3, 6 или 9 цифр.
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

    #[test]
    fn метка_сохраняет_точность_и_локальную_дату() {
        for fraction in ["", ".120", ".123450", ".123456780"] {
            let input = format!("2024-02-29T23:15:00{fraction}+00:00");
            let ts = input.parse().unwrap();
            assert_eq!(utc_rfc3339(ts), input);
            assert_eq!(
                rfc3339(ts, Offset::constant(3)),
                format!("2024-03-01T02:15:00{fraction}+03:00")
            );
        }
    }
}
