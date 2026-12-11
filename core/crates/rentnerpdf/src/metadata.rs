//! Document metadata for the info dictionary and XMP (D-20): title, author,
//! subject, keywords, language, creator, the producer and the optional
//! creation date, the Factur-X / ZUGFeRD descriptor with its PDF/A
//! extension schema, and custom XMP schemas (`xmp`).
//!
//! The engine never reads the clock: without `creationDate` the PDF has no
//! date, so the same input always gives the same bytes.

use rentnerpdf_pdf::metadata::xmp::{Namespace, PropertyDescription, Schema, SimpleType};
use rentnerpdf_pdf::metadata::{DateTime, Metadata};

use crate::error::{Error, ErrorCode};
use crate::ir::{FacturX, Meta};

mod xmp;

/// The Factur-X XMP namespace, which ZUGFeRD uses since version 2.1. The
/// descriptor's `fx:Version` stays `1.0` in every later version of both
/// (Factur-X 1.0x, ZUGFeRD 2.x).
const FACTUR_X_URI: &str = "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#";

/// The PDF metadata of a validated document: `meta` with its custom XMP
/// schemas and, for an electronic invoice, its Factur-X descriptor.
pub(crate) fn metadata(meta: &Meta, factur_x: Option<&FacturX>) -> Metadata {
    let mut metadata = xmp::add(info(meta), &meta.xmp);
    if let Some(factur_x) = factur_x {
        let namespace = Namespace::new("fx", FACTUR_X_URI);
        // The property descriptions of the Factur-X specification (1.0,
        // annex A); PDF/A-3 needs every custom property described.
        let property = |name: &str, description: &str| {
            PropertyDescription::new(name, SimpleType::Text, description)
        };
        let schema = Schema::new(namespace.clone())
            .name("Factur-X PDFA Extension Schema")
            .property(property(
                "DocumentFileName",
                "The name of the embedded XML document",
            ))
            .property(property(
                "DocumentType",
                "The type of the hybrid document in capital letters, e.g. INVOICE or ORDER",
            ))
            .property(property(
                "Version",
                "The actual version of the standard applying to the embedded XML document",
            ))
            .property(property(
                "ConformanceLevel",
                "The conformance level of the embedded XML document",
            ));
        metadata = metadata
            .custom_xmp_schema(schema)
            .custom_xmp_property(namespace.property("DocumentType", "INVOICE"))
            .custom_xmp_property(namespace.property("DocumentFileName", factur_x.file_name()))
            .custom_xmp_property(namespace.property("Version", "1.0"))
            .custom_xmp_property(
                namespace.property("ConformanceLevel", factur_x.conformance_level.as_str()),
            );
    }
    metadata
}

/// Title, author and the other fields of `meta`.
fn info(meta: &Meta) -> Metadata {
    let mut metadata = Metadata::new().producer(format!("RentnerPDF {}", crate::engine_version()));
    if let Some(title) = &meta.title {
        metadata = metadata.title(title.clone());
    }
    if let Some(author) = &meta.author {
        metadata = metadata.authors(vec![author.clone()]);
    }
    if let Some(subject) = &meta.subject {
        metadata = metadata.description(subject.clone());
    }
    if !meta.keywords.is_empty() {
        metadata = metadata.keywords(meta.keywords.clone());
    }
    if let Some(lang) = &meta.lang {
        metadata = metadata.language(lang.clone());
    }
    if let Some(creator) = &meta.creator {
        metadata = metadata.creator(creator.clone());
    }
    if let Some(date) = meta.creation_date.as_deref().and_then(parse_date) {
        metadata = metadata.creation_date(date.to_pdf());
    }
    metadata
}

/// Checks the metadata while decoding. The fields end up in the XMP packet
/// as XML text, where control characters are not allowed; the PDF output writes
/// the language without escaping, so it must be a well-formed tag.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] at `meta.creationDate` for a date that is
/// not `YYYY-MM-DD` with an optional time and offset, at `meta.lang` for a
/// value that is not a BCP 47 language tag, at a text field with a control
/// character other than tab, line feed and carriage return, and at the
/// field of a custom XMP schema the PDF output would refuse.
pub(crate) fn validate(meta: &Meta) -> Result<(), Error> {
    xmp::validate(&meta.xmp)?;
    if let Some(lang) = meta.lang.as_deref()
        && !is_language_tag(lang)
    {
        return Err(Error::new(
            ErrorCode::InvalidDocument,
            format!(
                "lang \"{}\" is not a language tag like de-DE or en",
                lang.escape_debug()
            ),
        )
        .at("meta.lang"));
    }
    let fields = [
        ("title", meta.title.as_deref()),
        ("author", meta.author.as_deref()),
        ("subject", meta.subject.as_deref()),
        ("creator", meta.creator.as_deref()),
    ];
    let keywords = meta
        .keywords
        .iter()
        .map(|keyword| ("keywords", Some(keyword.as_str())));
    for (field, text) in fields.into_iter().chain(keywords) {
        if text.is_some_and(|text| text.chars().any(is_forbidden_in_xml)) {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!("meta.{field} contains a control character, which metadata cannot hold"),
            )
            .at(format!("meta.{field}")));
        }
    }
    match meta.creation_date.as_deref() {
        Some(date) => check_date(date, "creationDate", "meta.creationDate"),
        None => Ok(()),
    }
}

/// A well-formed BCP 47 tag as far as its syntax goes: subtags of 1 to 8
/// ASCII letters and digits joined by hyphens, starting with letters
/// (`de`, `de-DE`, `zh-Hant-TW`, `x-private`).
pub(crate) fn is_language_tag(tag: &str) -> bool {
    let mut subtags = tag.split('-');
    let primary = subtags.next().unwrap_or_default();
    (1..=8).contains(&primary.len())
        && primary.bytes().all(|byte| byte.is_ascii_alphabetic())
        && subtags.all(|subtag| {
            (1..=8).contains(&subtag.len())
                && subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// Characters XML 1.0 does not allow in text: C0 controls other than tab,
/// line feed and carriage return, and the noncharacters U+FFFE and U+FFFF.
pub(crate) fn is_forbidden_in_xml(character: char) -> bool {
    matches!(character, '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}')
}

/// Checks a date field such as `creationDate`; `path` is its IR path.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] at `path` for a date that is not
/// `YYYY-MM-DD` with an optional time and offset.
pub(crate) fn check_date(date: &str, field: &str, path: &str) -> Result<(), Error> {
    if parse_date(date).is_some() {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::InvalidDocument,
        format!("{field} \"{date}\" is not a date like 2026-12-01 or 2026-12-01T09:30:00Z"),
    )
    .at(path))
}

/// A validated date field as the PDF output's date.
pub(crate) fn date(text: &str) -> Option<DateTime> {
    parse_date(text).map(Date::to_pdf)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Date {
    year: u16,
    month: u8,
    day: u8,
    /// Hour, minute and second.
    time: Option<(u8, u8, u8)>,
    /// Offset from UTC in minutes; `Z` is 0.
    offset: Option<i16>,
}

impl Date {
    fn to_pdf(self) -> DateTime {
        // The PDF output carries the offset's sign on its hour, which has no
        // negative zero: -00:30 would come out as +00:30. Such a date is
        // written as the same instant in UTC instead.
        let this = match self.offset {
            Some(offset @ -59..=-1) => self.utc_from_behind(offset.unsigned_abs()),
            _ => self,
        };
        let mut date = DateTime::new(this.year).month(this.month).day(this.day);
        if let Some((hour, minute, second)) = this.time {
            date = date.hour(hour).minute(minute).second(second);
        }
        if let Some(offset) = this.offset {
            let hours = i8::try_from(offset / 60).unwrap_or(0);
            let minutes = u8::try_from((offset % 60).unsigned_abs()).unwrap_or(0);
            date = date.utc_offset_hour(hours).utc_offset_minute(minutes);
        }
        date
    }

    /// The same instant in UTC for a time `behind` minutes (less than an
    /// hour) behind UTC. Past the end of 9999, which a PDF date cannot
    /// hold, it stays at that year's last second.
    fn utc_from_behind(self, behind: u16) -> Self {
        const DAY: u16 = 24 * 60;
        let Some((hour, minute, second)) = self.time else {
            return self;
        };
        let (mut year, mut month, mut day) = (self.year, self.month, self.day);
        let mut minutes = u16::from(hour) * 60 + u16::from(minute) + behind;
        if minutes >= DAY {
            minutes -= DAY;
            if day < days_in_month(year, month) {
                day += 1;
            } else if month < 12 {
                (month, day) = (month + 1, 1);
            } else if year < 9999 {
                (year, month, day) = (year + 1, 1, 1);
            } else {
                return Self {
                    time: Some((23, 59, 59)),
                    offset: Some(0),
                    ..self
                };
            }
        }
        let time = (
            u8::try_from(minutes / 60).unwrap_or(23),
            u8::try_from(minutes % 60).unwrap_or(59),
            second,
        );
        Self {
            year,
            month,
            day,
            time: Some(time),
            offset: Some(0),
        }
    }
}

/// The days of `month` (1 to 12) in `year` of the Gregorian calendar.
fn days_in_month(year: u16, month: u8) -> u8 {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A run of exactly `digits` ASCII digits.
fn number(text: &str, digits: usize) -> Option<u16> {
    (text.len() == digits && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// Parses `YYYY-MM-DD[THH:MM[:SS[.fraction]][Z|±HH:MM]]`; the fraction is
/// dropped, since PDF dates have whole seconds.
fn parse_date(text: &str) -> Option<Date> {
    let (date, time) = match text.split_once(['T', 't']) {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    let mut parts = date.split('-');
    let year = number(parts.next()?, 4)?;
    let month = u8::try_from(number(parts.next()?, 2)?).ok()?;
    let day = u8::try_from(number(parts.next()?, 2)?).ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) {
        return None;
    }
    if !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    let mut result = Date {
        year,
        month,
        day,
        time: None,
        offset: None,
    };
    let Some(time) = time else {
        return Some(result);
    };
    let (clock, offset) = if let Some(clock) = time.strip_suffix(['Z', 'z']) {
        (clock, Some(0))
    } else if let Some(position) = time.rfind(['+', '-']) {
        let (clock, offset) = time.split_at(position);
        let sign = if offset.starts_with('-') { -1 } else { 1 };
        let (hours, minutes) = offset.get(1..)?.split_once(':')?;
        let (hours, minutes) = (number(hours, 2)?, number(minutes, 2)?);
        if hours > 23 || minutes > 59 {
            return None;
        }
        let minutes = i16::try_from(hours * 60 + minutes).ok()?;
        (clock, Some(sign * minutes))
    } else {
        (time, None)
    };
    let clock = clock.split_once('.').map_or(clock, |(whole, fraction)| {
        if !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit()) {
            whole
        } else {
            // Not a fraction: makes the seconds invalid below.
            clock
        }
    });
    let mut fields = clock.split(':');
    let hour = u8::try_from(number(fields.next()?, 2)?).ok()?;
    let minute = u8::try_from(number(fields.next()?, 2)?).ok()?;
    let second = match fields.next() {
        Some(second) => u8::try_from(number(second, 2)?).ok()?,
        None => 0,
    };
    if fields.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    result.time = Some((hour, minute, second));
    result.offset = offset;
    Some(result)
}

#[cfg(test)]
mod tests {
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
}
