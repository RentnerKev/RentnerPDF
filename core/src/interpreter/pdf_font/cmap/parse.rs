//! Parsing text CMap files.
//!
//! The parser looks at the top-level tokens of the file and reacts to the keys and
//! operators that define the mapping; everything else, such as the resource setup around
//! `begincmap` and `endcmap`, is skipped. Any malformed token outside the metadata values
//! makes the whole CMap invalid.

use super::postscript::{Scanner, Token};
use super::{
    BfRange, CMap, CMapName, CharacterCollection, CidFamily, CidRange, CidRanges, Metadata, Ranges,
    WritingMode,
};

/// How many CMaps a `usecmap` chain may contain.
pub(super) const MAX_NESTING_DEPTH: u32 = 16;

/// How many CMaps one [`CMap::parse`] may read in all. The depth alone does not bound
/// the work: a CMap may use others several times, each of which may do the same.
pub(super) const MAX_CMAPS: u32 = 32;

/// Parse a CMap at `depth` in a `usecmap` chain, resolving the CMaps it uses with `get_cmap`.
/// Each CMap read takes one from `budget`. A `base` that is already read takes the place of
/// the CMaps that `data` names.
pub(super) fn parse<'a>(
    data: &[u8],
    base: Option<CMap>,
    get_cmap: &dyn Fn(CMapName<'_>) -> Option<&'a [u8]>,
    depth: u32,
    budget: &mut u32,
) -> Option<CMap> {
    if depth >= MAX_NESTING_DEPTH {
        return None;
    }
    *budget = budget.checked_sub(1)?;

    let mut scanner = Scanner::new(data);
    let mut buf = Vec::new();
    let mut cid_ranges = CidRanges::default();
    let mut notdef_ranges = CidRanges::default();
    let mut bf_entries = Ranges::default();
    let has_base = base.is_some();
    let mut base = base.map(Box::new);

    let mut registry = None;
    let mut ordering = None;
    let mut supplement = None;
    let mut writing_mode = None;
    let mut last = None;

    while !scanner.at_end() {
        let token = scanner.next_token()?;
        let previous = last.replace(token);

        let Token::Name(name) = token else {
            continue;
        };

        if name.is_literal() {
            // A later definition replaces an earlier one, even when its value is invalid.
            match name.as_bytes() {
                // Some generators write the registry and ordering as names.
                b"Registry" => registry = string_or_name(&mut scanner),
                b"Ordering" => ordering = string_or_name(&mut scanner),
                b"Supplement" => {
                    supplement = scanner.next_integer().and_then(|n| i32::try_from(n).ok());
                }
                // The name is not needed, but its value must not be read as a key.
                b"CMapName" => {
                    scanner.next_token();
                }
                b"WMode" => {
                    writing_mode = match scanner.next_integer() {
                        Some(0) => Some(WritingMode::Horizontal),
                        Some(1) => Some(WritingMode::Vertical),
                        _ => None,
                    };
                }
                _ => {}
            }

            continue;
        }

        match name.as_bytes() {
            b"begincodespacerange" => check_codespace_ranges(&mut scanner, &mut buf)?,
            b"begincidrange" => {
                read_cid_ranges(&mut scanner, &mut buf, &mut cid_ranges, b"endcidrange")?;
            }
            b"begincidchar" => {
                read_cid_chars(&mut scanner, &mut buf, &mut cid_ranges, b"endcidchar")?;
            }
            b"beginnotdefrange" => {
                read_cid_ranges(
                    &mut scanner,
                    &mut buf,
                    &mut notdef_ranges,
                    b"endnotdefrange",
                )?;
            }
            b"beginnotdefchar" => {
                read_cid_chars(&mut scanner, &mut buf, &mut notdef_ranges, b"endnotdefchar")?;
            }
            b"beginbfchar" => read_bf_chars(&mut scanner, &mut buf, &mut bf_entries)?,
            b"beginbfrange" => read_bf_ranges(&mut scanner, &mut buf, &mut bf_entries)?,
            b"usecmap" => {
                // The operand is the token the loop read before `usecmap`.
                let Some(Token::Name(operand)) = previous else {
                    return None;
                };

                if !operand.is_literal() {
                    return None;
                }

                if !has_base {
                    let data = get_cmap(CMapName::from_bytes(operand.as_bytes()))?;
                    base = Some(Box::new(parse(data, None, get_cmap, depth + 1, budget)?));
                }
            }
            _ => {}
        }
    }

    cid_ranges.index();
    notdef_ranges.index();
    bf_entries.index();

    // An incomplete CIDSystemInfo (PDFJS-3323) is ignored.
    let character_collection = match (registry, ordering, supplement) {
        (Some(registry), Some(ordering), Some(supplement)) => Some(CharacterCollection {
            family: CidFamily::from_registry_ordering(&registry, &ordering),
            supplement,
        }),
        _ => None,
    };

    Some(CMap {
        metadata: Metadata {
            character_collection,
            writing_mode,
        },
        cid_ranges,
        notdef_ranges,
        bf_entries,
        base,
    })
}

fn string_or_name(scanner: &mut Scanner<'_>) -> Option<Vec<u8>> {
    match scanner.next_token()? {
        Token::String(string) => string.decode(),
        Token::Name(name) => Some(name.as_bytes().to_vec()),
        _ => None,
    }
}

/// Check the ranges of a `begincodespacerange` section up to `endcodespacerange`.
///
/// Character codes are looked up by their length, not by codespace (like Acrobat does),
/// so the ranges are not kept. Bounds that are not strings of 1 to 4 bytes of the same
/// length still make the whole CMap invalid.
fn check_codespace_ranges(scanner: &mut Scanner<'_>, buf: &mut Vec<u8>) -> Option<()> {
    loop {
        let token = scanner.next_token()?;

        if is_operator(&token, b"endcodespacerange") {
            return Some(());
        }

        code_from_token(&token, buf)?;
        let len = buf.len();
        read_code(scanner, buf)?;

        if buf.len() != len {
            return None;
        }
    }
}

/// Read `<start> <end> cid` lines up to `end_marker`.
fn read_cid_ranges(
    scanner: &mut Scanner<'_>,
    buf: &mut Vec<u8>,
    ranges: &mut CidRanges,
    end_marker: &[u8],
) -> Option<()> {
    loop {
        let token = scanner.next_token()?;

        if is_operator(&token, end_marker) {
            return Some(());
        }

        let start = code_from_token(&token, buf)?;
        let byte_len = buf.len();
        let end = read_code(scanner, buf)?;
        let cid_start = u32::try_from(scanner.next_integer()?).ok()?;

        ranges.push(
            byte_len,
            CidRange {
                start,
                end,
                cid_start,
            },
        );
    }
}

/// Read `<code> cid` lines up to `end_marker`.
fn read_cid_chars(
    scanner: &mut Scanner<'_>,
    buf: &mut Vec<u8>,
    ranges: &mut CidRanges,
    end_marker: &[u8],
) -> Option<()> {
    loop {
        let token = scanner.next_token()?;

        if is_operator(&token, end_marker) {
            return Some(());
        }

        let code = code_from_token(&token, buf)?;
        let byte_len = buf.len();
        let cid = u32::try_from(scanner.next_integer()?).ok()?;

        ranges.push(
            byte_len,
            CidRange {
                start: code,
                end: code,
                cid_start: cid,
            },
        );
    }
}

/// Read `<code> <utf16be>` lines up to `endbfchar`.
fn read_bf_chars(
    scanner: &mut Scanner<'_>,
    buf: &mut Vec<u8>,
    entries: &mut Ranges<BfRange>,
) -> Option<()> {
    loop {
        let token = scanner.next_token()?;

        if is_operator(&token, b"endbfchar") {
            return Some(());
        }

        let code = code_from_token(&token, buf)?;
        scanner.next_string()?.decode_into(buf)?;

        // An empty destination maps nothing, but the section goes on.
        if let Some(destination) = utf16_units(buf) {
            entries.push(BfRange {
                start: code,
                end: code,
                destination,
            });
        }
    }
}

/// Read `<start> <end> <utf16be>` and `<start> <end> [<utf16be> ...]` lines up to
/// `endbfrange`.
fn read_bf_ranges(
    scanner: &mut Scanner<'_>,
    buf: &mut Vec<u8>,
    entries: &mut Ranges<BfRange>,
) -> Option<()> {
    loop {
        let token = scanner.next_token()?;

        if is_operator(&token, b"endbfrange") {
            return Some(());
        }

        let start = code_from_token(&token, buf)?;
        let end = read_code(scanner, buf)?;
        let destination = scanner.next_token()?;

        match destination {
            Token::String(string) => {
                string.decode_into(buf)?;

                // The last unit counts up from the first code of the range.
                if let Some(destination) = utf16_units(buf) {
                    entries.push(BfRange {
                        start,
                        end,
                        destination,
                    });
                }
            }
            // One destination per code. Every code reads a token, so even the largest
            // range ends with the data.
            _ if is_operator(&destination, b"[") => {
                for code in start..=end {
                    scanner.next_string()?.decode_into(buf)?;

                    if let Some(destination) = utf16_units(buf) {
                        entries.push(BfRange {
                            start: code,
                            end: code,
                            destination,
                        });
                    }
                }

                if !is_operator(&scanner.next_token()?, b"]") {
                    return None;
                }
            }
            _ => return None,
        }
    }
}

/// Split UTF-16BE bytes into code units; `None` if there are none.
///
/// Some files have bf strings of odd length; their first byte is a unit of its own.
fn utf16_units(bytes: &[u8]) -> Option<Box<[u16]>> {
    let (first, rest) = match bytes.len() {
        0 => return None,
        len if len.is_multiple_of(2) => (None, bytes),
        _ => (bytes.first().copied().map(u16::from), bytes.get(1..)?),
    };

    let (pairs, _) = rest.as_chunks::<2>();
    let units = first
        .into_iter()
        .chain(pairs.iter().map(|&pair| u16::from_be_bytes(pair)));

    Some(units.collect())
}

/// Read the next token as a character code, decoding it into `buf`.
fn read_code(scanner: &mut Scanner<'_>, buf: &mut Vec<u8>) -> Option<u32> {
    scanner.next_string()?.decode_into(buf)?;

    code_from_bytes(buf)
}

/// Read a string token as a character code, decoding it into `buf`.
fn code_from_token(token: &Token<'_>, buf: &mut Vec<u8>) -> Option<u32> {
    let Token::String(string) = token else {
        return None;
    };

    string.decode_into(buf)?;

    code_from_bytes(buf)
}

/// A big-endian character code of 1 to 4 bytes.
fn code_from_bytes(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 4 {
        return None;
    }

    Some(
        bytes
            .iter()
            .fold(0, |code, &byte| code << 8 | u32::from(byte)),
    )
}

/// Whether the token is the executable name `operator`.
fn is_operator(token: &Token<'_>, operator: &[u8]) -> bool {
    matches!(token, Token::Name(name) if !name.is_literal() && name.as_bytes() == operator)
}
