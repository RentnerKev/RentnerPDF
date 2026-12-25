use super::{Date, parse_date};

#[test]
fn dates_parse_with_optional_time_and_offset() {
    let date = |time, offset| Date {
        year: 2026,
        month: 12,
        day: 1,
        time,
        offset,
    };
    assert_eq!(parse_date("2026-12-01"), Some(date(None, None)));
    assert_eq!(
        parse_date("2026-12-01T09:30Z"),
        Some(date(Some((9, 30, 0)), Some(0)))
    );
    assert_eq!(
        parse_date("2026-12-01T09:30:15.250+01:00"),
        Some(date(Some((9, 30, 15)), Some(60)))
    );
    assert_eq!(
        parse_date("2026-12-01T09:30:15-05:30"),
        Some(date(Some((9, 30, 15)), Some(-330)))
    );
    assert_eq!(
        parse_date("2026-12-01T09:30:15"),
        Some(date(Some((9, 30, 15)), None))
    );
    assert!(parse_date("2028-02-29").is_some());
    for invalid in [
        "",
        "2026",
        "2026-12",
        "26-12-01",
        "2026-13-01",
        "2026-02-29",
        "2026-04-31",
        "2026-12-01T24:00Z",
        "2026-12-01T09:60Z",
        "2026-12-01T09",
        "2026-12-01T09:30:15.Z",
        "2026-12-01T09:30+1:00",
        "2026-12-01T09:30+24:00",
        "01.12.2026",
    ] {
        assert_eq!(parse_date(invalid), None, "{invalid}");
    }
}

#[test]
fn offsets_under_an_hour_behind_utc_move_to_utc() {
    let utc = |text| parse_date(text).map(|date| date.utc_from_behind(30));
    let date = |year, month, day, time| Date {
        year,
        month,
        day,
        time: Some(time),
        offset: Some(0),
    };
    assert_eq!(
        utc("2026-12-01T09:30:15-00:30"),
        Some(date(2026, 12, 1, (10, 0, 15)))
    );
    assert_eq!(
        utc("2026-11-30T23:45-00:30"),
        Some(date(2026, 12, 1, (0, 15, 0)))
    );
    assert_eq!(
        utc("2028-02-28T23:30-00:30"),
        Some(date(2028, 2, 29, (0, 0, 0)))
    );
    assert_eq!(
        utc("2026-12-31T23:59:59-00:30"),
        Some(date(2027, 1, 1, (0, 29, 59)))
    );
    // A PDF date has four-digit years.
    assert_eq!(
        utc("9999-12-31T23:40-00:30"),
        Some(date(9999, 12, 31, (23, 59, 59)))
    );
}
