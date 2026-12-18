//! Cells as the SDK contract describes them: what JavaScript can hold exactly
//! stays plain, everything else is a tagged string.

use serde::Serialize;
use tiberius::{numeric::Numeric, time, ColumnData};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SqlValue {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Tagged { r#type: &'static str, value: String },
}

impl SqlValue {
    pub fn as_text(&self) -> String {
        match self {
            SqlValue::Null => String::new(),
            SqlValue::Bool(b) => b.to_string(),
            SqlValue::Number(n) => n.to_string(),
            SqlValue::Text(text) => text.clone(),
            SqlValue::Tagged { value, .. } => value.clone(),
        }
    }
}

fn tagged(r#type: &'static str, value: String) -> SqlValue {
    SqlValue::Tagged { r#type, value }
}

pub fn to_value(data: &ColumnData<'_>, sql_type: &str) -> SqlValue {
    if sql_type == "sql_variant" {
        return match data {
            ColumnData::Binary(None) => SqlValue::Null,
            _ => tagged("unsupported", sql_type.to_string()),
        };
    }
    match data {
        ColumnData::U8(v) => v.map_or(SqlValue::Null, |v| SqlValue::Number(v as f64)),
        ColumnData::I16(v) => v.map_or(SqlValue::Null, |v| SqlValue::Number(v as f64)),
        ColumnData::I32(v) => v.map_or(SqlValue::Null, |v| SqlValue::Number(v as f64)),
        ColumnData::I64(v) => v.map_or(SqlValue::Null, |v| tagged("bigint", v.to_string())),
        ColumnData::F32(v) => v.map_or(SqlValue::Null, |v| float(v.to_string().parse().unwrap_or(f64::NAN), v.is_finite(), v.to_string())),
        ColumnData::F64(v) => v.map_or(SqlValue::Null, |v| float(v, v.is_finite(), v.to_string())),
        ColumnData::Bit(v) => v.map_or(SqlValue::Null, SqlValue::Bool),
        ColumnData::String(v) => v.as_ref().map_or(SqlValue::Null, |v| SqlValue::Text(v.to_string())),
        ColumnData::Guid(v) => v.map_or(SqlValue::Null, |v| tagged("uniqueidentifier", v.to_string().to_uppercase())),
        ColumnData::Binary(v) => v.as_ref().map_or(SqlValue::Null, |v| tagged("binary", hex(v))),
        ColumnData::Numeric(v) => v.map_or(SqlValue::Null, |v| {
            let kind = if matches!(sql_type, "money" | "smallmoney") { "money" } else { "decimal" };
            tagged(kind, decimal_text(v))
        }),
        ColumnData::Xml(v) => v.as_ref().map_or(SqlValue::Null, |v| tagged("xml", v.to_string())),
        ColumnData::DateTime(v) => v.map_or(SqlValue::Null, |v| tagged("datetime", legacy_datetime(v.days() as i64, (v.seconds_fragments() as i64 * 10 + 1) / 3, 3))),
        ColumnData::SmallDateTime(v) => v.map_or(SqlValue::Null, |v| tagged("datetime", legacy_datetime(v.days() as i64, v.seconds_fragments() as i64 * 60_000, 0))),
        ColumnData::Time(v) => v.map_or(SqlValue::Null, |v| tagged("time", time_text(v))),
        ColumnData::Date(v) => v.map_or(SqlValue::Null, |v| tagged("date", date_text(v.days() as i64 - DAYS_0001_TO_1970))),
        ColumnData::DateTime2(v) => v.map_or(SqlValue::Null, |v| tagged("datetime2", datetime2_text(v))),
        ColumnData::DateTimeOffset(v) => v.map_or(SqlValue::Null, |v| tagged("datetimeoffset", offset_text(v))),
    }
}

fn float(value: f64, finite: bool, text: String) -> SqlValue {
    if finite {
        SqlValue::Number(value)
    } else {
        let name = if text == "NaN" { "NaN" } else if value > 0.0 { "Infinity" } else { "-Infinity" };
        tagged("nonFiniteFloat", name.to_string())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Exact digits with the column's scale: 12345 at scale 4 is "1.2345".
fn decimal_text(n: Numeric) -> String {
    let scale = n.scale() as usize;
    let value = n.value();
    let digits = value.unsigned_abs().to_string();
    let sign = if value < 0 { "-" } else { "" };
    if scale == 0 {
        return format!("{sign}{digits}");
    }
    let padded = format!("{digits:0>width$}", width = scale + 1);
    let (whole, fraction) = padded.split_at(padded.len() - scale);
    format!("{sign}{whole}.{fraction}")
}

const DAYS_0001_TO_1970: i64 = 719_162;
const DAYS_1900_TO_1970: i64 = 25_567;

/// Days since 1970-01-01 to "YYYY-MM-DD" (proleptic Gregorian).
fn date_text(days_since_1970: i64) -> String {
    let z = days_since_1970 + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn clock(seconds_of_day: u64, fraction: Option<(u64, u8)>) -> String {
    let (h, m, s) = (seconds_of_day / 3600, seconds_of_day / 60 % 60, seconds_of_day % 60);
    match fraction {
        Some((value, digits)) if digits > 0 => format!("{h:02}:{m:02}:{s:02}.{value:0>width$}", width = digits as usize),
        _ => format!("{h:02}:{m:02}:{s:02}"),
    }
}

fn time_text(t: time::Time) -> String {
    let scale = t.scale();
    let per_second = 10u64.pow(scale as u32);
    let increments = t.increments();
    clock(increments / per_second, Some((increments % per_second, scale)))
}

/// `datetime` (to the millisecond, 3 digits) and `smalldatetime` (0 digits),
/// given as days since 1900-01-01 and milliseconds since midnight.
fn legacy_datetime(days_since_1900: i64, millis: i64, digits: u8) -> String {
    let millis = millis.max(0);
    let (extra_days, millis) = (millis / 86_400_000, millis % 86_400_000);
    let date = date_text(days_since_1900 + extra_days - DAYS_1900_TO_1970);
    let time = clock((millis / 1000) as u64, Some(((millis % 1000) as u64, digits)));
    format!("{date}T{time}")
}

fn datetime2_text(v: time::DateTime2) -> String {
    format!("{}T{}", date_text(v.date().days() as i64 - DAYS_0001_TO_1970), time_text(v.time()))
}

/// The wire form is UTC plus an offset in minutes; the text is the local time.
fn offset_text(v: time::DateTimeOffset) -> String {
    let offset = v.offset() as i64;
    let utc = v.datetime2();
    let time = utc.time();
    let per_second = 10u64.pow(time.scale() as u32) as i64;
    let local_increments = time.increments() as i64 + offset * 60 * per_second;
    let day_increments = 86_400 * per_second;
    let day_shift = local_increments.div_euclid(day_increments);
    let local_time = time::Time::new(local_increments.rem_euclid(day_increments) as u64, time.scale());
    let date = date_text(utc.date().days() as i64 - DAYS_0001_TO_1970 + day_shift);
    let sign = if offset < 0 { '-' } else { '+' };
    format!("{date}T{}{sign}{:02}:{:02}", time_text(local_time), offset.abs() / 60, offset.abs() % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_keep_every_digit() {
        let thirty_digits = 123_456_789_012_345_678_901_234_567_890_i128;
        assert_eq!(decimal_text(Numeric::new_with_scale(thirty_digits, 10)), "12345678901234567890.1234567890");
        assert_eq!(decimal_text(Numeric::new_with_scale(12_345, 4)), "1.2345");
        assert_eq!(decimal_text(Numeric::new_with_scale(-5, 4)), "-0.0005");
        assert_eq!(decimal_text(Numeric::new_with_scale(42, 0)), "42");
    }

    #[test]
    fn dates_are_proleptic_gregorian() {
        assert_eq!(date_text(0), "1970-01-01");
        assert_eq!(date_text(DAYS_0001_TO_1970 * -1), "0001-01-01");
        assert_eq!(date_text(20_453), "2025-12-31");
        assert_eq!(date_text(11_016), "2000-02-29");
    }

    #[test]
    fn datetime_rounds_to_the_milliseconds_sql_server_shows() {
        assert_eq!(legacy_datetime(25_567, 3, 3), "1970-01-01T00:00:00.003");
        assert_eq!(legacy_datetime(25_567, 90_000, 0), "1970-01-01T00:01:30");
    }

    #[test]
    fn offset_text_shows_local_time_for_a_utc_wire_value() {
        let utc = time::DateTime2::new(time::Date::new(DAYS_0001_TO_1970 as u32 + 20_453), time::Time::new(18 * 3600 * 10_000_000 + 5, 7));
        assert_eq!(offset_text(time::DateTimeOffset::new(utc, 7 * 60)), "2026-01-01T01:00:00.0000005+07:00");
        assert_eq!(offset_text(time::DateTimeOffset::new(utc, -90)), "2025-12-31T16:30:00.0000005-01:30");
    }
}
