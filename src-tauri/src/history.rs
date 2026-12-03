use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, PartialEq, Eq)]
pub enum HistorySchema {
    Extended,
    Standard,
}

impl HistorySchema {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Extended => "EXTENDED",
            Self::Standard => "STANDARD",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct HistoryRecord {
    pub ended_at: OffsetDateTime,
    pub ms_played: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub media_uri: Option<String>,
    pub platform: Option<String>,
    pub shuffle: Option<bool>,
    pub skipped: Option<bool>,
    pub offline: Option<bool>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    InvalidJson,
    InvalidRoot,
    UnsupportedSchema,
    MissingTimestamp,
    InvalidTimestamp,
    InvalidDuration,
}

pub fn parse_history(input: &str) -> Result<(HistorySchema, Vec<HistoryRecord>), ParseError> {
    let root: Value = serde_json::from_str(input).map_err(|_| ParseError::InvalidJson)?;
    let rows = root.as_array().ok_or(ParseError::InvalidRoot)?;
    let schema = rows
        .first()
        .and_then(Value::as_object)
        .ok_or(ParseError::UnsupportedSchema)?;
    let extended = schema.contains_key("ts") || schema.contains_key("ms_played");
    let (schema_kind, timestamp, duration, title, artist, album, uri) = if extended {
        (
            HistorySchema::Extended,
            "ts",
            "ms_played",
            "master_metadata_track_name",
            "master_metadata_album_artist_name",
            "master_metadata_album_album_name",
            "spotify_track_uri",
        )
    } else if schema.contains_key("endTime") || schema.contains_key("msPlayed") {
        (
            HistorySchema::Standard,
            "endTime",
            "msPlayed",
            "trackName",
            "artistName",
            "",
            "",
        )
    } else {
        return Err(ParseError::UnsupportedSchema);
    };
    let records = rows
        .iter()
        .map(|row| {
            let get_string = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_owned);
            let raw_timestamp = row
                .get(timestamp)
                .and_then(Value::as_str)
                .ok_or(ParseError::MissingTimestamp)?;
            let ended_at = if schema_kind == HistorySchema::Standard {
                let mut parts = raw_timestamp.split_whitespace();
                let month = match parts.next().ok_or(ParseError::InvalidTimestamp)? {
                    "Jan" => 1,
                    "Feb" => 2,
                    "Mar" => 3,
                    "Apr" => 4,
                    "May" => 5,
                    "Jun" => 6,
                    "Jul" => 7,
                    "Aug" => 8,
                    "Sep" => 9,
                    "Oct" => 10,
                    "Nov" => 11,
                    "Dec" => 12,
                    _ => return Err(ParseError::InvalidTimestamp),
                };
                let day: u8 = parts
                    .next()
                    .ok_or(ParseError::InvalidTimestamp)?
                    .trim_end_matches(',')
                    .parse()
                    .map_err(|_| ParseError::InvalidTimestamp)?;
                let year: i32 = parts
                    .next()
                    .ok_or(ParseError::InvalidTimestamp)?
                    .parse()
                    .map_err(|_| ParseError::InvalidTimestamp)?;
                let clock = parts.next().ok_or(ParseError::InvalidTimestamp)?;
                if parts.next().is_some() {
                    return Err(ParseError::InvalidTimestamp);
                }
                let (hour_minute, period) = clock.split_at(
                    clock
                        .len()
                        .checked_sub(2)
                        .ok_or(ParseError::InvalidTimestamp)?,
                );
                let (hour, minute) = hour_minute
                    .split_once(':')
                    .ok_or(ParseError::InvalidTimestamp)?;
                let hour: u8 = hour.parse().map_err(|_| ParseError::InvalidTimestamp)?;
                let hour = match (hour, period) {
                    (12, "am") => 0,
                    (1..=11, "am") => hour,
                    (12, "pm") => 12,
                    (1..=11, "pm") => hour + 12,
                    _ => return Err(ParseError::InvalidTimestamp),
                };
                let date = time::Date::from_calendar_date(
                    year,
                    time::Month::try_from(month).map_err(|_| ParseError::InvalidTimestamp)?,
                    day,
                )
                .map_err(|_| ParseError::InvalidTimestamp)?;
                date.with_time(
                    time::Time::from_hms(
                        hour,
                        minute.parse().map_err(|_| ParseError::InvalidTimestamp)?,
                        0,
                    )
                    .map_err(|_| ParseError::InvalidTimestamp)?,
                )
                .assume_utc()
            } else {
                OffsetDateTime::parse(raw_timestamp, &Rfc3339)
                    .map_err(|_| ParseError::InvalidTimestamp)?
                    .to_offset(time::UtcOffset::UTC)
            };
            let ms_played = row
                .get(duration)
                .and_then(Value::as_i64)
                .filter(|value| *value >= 0)
                .ok_or(ParseError::InvalidDuration)?;
            Ok(HistoryRecord {
                ended_at,
                ms_played,
                title: get_string(title),
                artist: get_string(artist),
                album: get_string(album),
                media_uri: get_string(uri),
                platform: get_string("platform"),
                shuffle: row.get("shuffle").and_then(Value::as_bool),
                skipped: row.get("skipped").and_then(Value::as_bool),
                offline: row.get("offline").and_then(Value::as_bool),
            })
        })
        .collect::<Result<Vec<_>, ParseError>>()?;
    Ok((schema_kind, records))
}

/// Parse a history export while retaining row-level validation failures for an import report.
pub fn parse_history_report(
    input: &str,
) -> Result<(HistorySchema, Vec<HistoryRecord>, Vec<(usize, ParseError)>), ParseError> {
    let root: Value = serde_json::from_str(input).map_err(|_| ParseError::InvalidJson)?;
    let rows = root.as_array().ok_or(ParseError::InvalidRoot)?;
    let schema = rows
        .first()
        .and_then(Value::as_object)
        .ok_or(ParseError::UnsupportedSchema)?;
    let extended = schema.contains_key("ts") || schema.contains_key("ms_played");
    let schema_keys = if extended {
        ["ts", "ms_played"]
    } else {
        ["endTime", "msPlayed"]
    };
    if !schema_keys.iter().any(|key| schema.contains_key(*key)) {
        return Err(ParseError::UnsupportedSchema);
    }
    let mut valid = Vec::new();
    let mut invalid = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let single = Value::Array(vec![row.clone()]);
        match parse_history(&single.to_string()) {
            Ok((_, mut records)) => valid.append(&mut records),
            Err(error) => invalid.push((index + 1, error)),
        }
    }
    let schema = if extended {
        HistorySchema::Extended
    } else {
        HistorySchema::Standard
    };
    Ok((schema, valid, invalid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_keeps_valid_rows_and_indexes_invalid_rows() {
        let input = r#"[{"ts":"2024-01-02T03:04:05Z","ms_played":10},{"ts":"bad","ms_played":5},{"ts":"2024-01-02T03:04:05Z","ms_played":20}]"#;
        let (schema, valid, errors) = parse_history_report(input).unwrap();
        assert_eq!(schema, HistorySchema::Extended);
        assert_eq!(valid.len(), 2);
        assert_eq!(errors, vec![(2, ParseError::InvalidTimestamp)]);
    }

    #[test]
    fn parses_both_fixture_schemas_and_preserves_false_flags() {
        let ext = include_str!("../../fixtures/spotify-history/extended-audio.json");
        let (schema, rows) = parse_history(ext).unwrap();
        assert_eq!(schema, HistorySchema::Extended);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].ms_played, 18_342);
        assert_eq!(rows[0].shuffle, Some(false));
        assert_eq!(rows[0].skipped, Some(true));
        assert_eq!(rows[1].shuffle, None);
        assert!(rows[0].ended_at.offset().is_utc());
        assert!(!format!("{rows:?}").contains("192.0.2.10"));

        let standard = include_str!("../../fixtures/spotify-history/standard-history.json");
        let (schema, rows) = parse_history(standard).unwrap();
        assert_eq!(schema, HistorySchema::Standard);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title.as_deref(), Some("Fictional Song"));
    }

    #[test]
    fn rejects_invalid_timestamps_and_durations() {
        assert_eq!(
            parse_history(r#"[{"ts":"bad","ms_played":1}]"#),
            Err(ParseError::InvalidTimestamp)
        );
        assert_eq!(
            parse_history(r#"[{"ts":"2024-01-02T03:04:05Z","ms_played":-1}]"#),
            Err(ParseError::InvalidDuration)
        );
        assert_eq!(
            parse_history(r#"[{"ts":"2024-01-02T03:04:05Z","ms_played":1.5}]"#),
            Err(ParseError::InvalidDuration)
        );
    }

    #[test]
    fn rejects_missing_required_fields_and_accepts_null_unknown_optional_fields() {
        assert_eq!(
            parse_history(r#"[{"ts":"2024-01-02T03:04:05Z"}]"#),
            Err(ParseError::InvalidDuration)
        );
        assert_eq!(
            parse_history(r#"[{"ms_played":1}]"#),
            Err(ParseError::MissingTimestamp)
        );
        let (schema, rows) = parse_history(r#"[{"ts":"2024-01-02T03:04:05Z","ms_played":1,"shuffle":null,"unknown":"ignored","username":"private"}]"#).unwrap();
        assert_eq!(schema, HistorySchema::Extended);
        assert_eq!(rows[0].shuffle, None);
        let serialized = format!("{:?}", rows);
        assert!(!serialized.contains("private"));
        assert!(!serialized.contains("unknown"));
    }
}
