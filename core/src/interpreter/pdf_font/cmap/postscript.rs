//! A small PostScript tokenizer with what CMap files need.
//!
//! It reads numbers, literal and executable names, literal, hexadecimal and ASCII base-85
//! strings and procedures, whose bodies it skips. The `[`, `]`, `<<` and `>>` delimiters
//! are returned as executable names, so the CMap parser can read arrays itself. Nothing
//! is executed.

mod number;
mod string;

use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::trivia::{
    is_eol_character, is_regular_character, is_white_space_character,
};
use string::PsString;

/// A PostScript token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Token<'a> {
    /// An integer, including radix numbers such as `16#FF`.
    Integer(i64),
    /// A real number. CMaps only use integers, so its value is not kept.
    Real,
    /// A name.
    Name(Name<'a>),
    /// A string, still encoded.
    String(PsString<'a>),
    /// A procedure (`{...}`). Its body is skipped.
    Procedure,
}

/// A PostScript name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Name<'a> {
    bytes: &'a [u8],
    literal: bool,
}

impl<'a> Name<'a> {
    /// Whether this is a literal name (`/Name`) rather than an executable one (`name`).
    ///
    /// Immediately evaluated names (`//name`) count as executable.
    pub(super) fn is_literal(&self) -> bool {
        self.literal
    }

    /// The bytes of the name, without its slashes.
    pub(super) fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

/// Reads PostScript tokens from a byte string.
///
/// When a token is malformed, the scanner stays where reading it stopped: at the end of the
/// data for an unterminated string or procedure, behind a number that is out of range, and
/// before a stray `)`, `}` or `>`. CMap parsing continues from there when it ignores the
/// error.
pub(super) struct Scanner<'a> {
    reader: Reader<'a>,
}

impl<'a> Scanner<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            reader: Reader::new(data),
        }
    }

    /// Skip white space and comments and return whether the data has ended.
    pub(super) fn at_end(&mut self) -> bool {
        skip_white_space_and_comments(&mut self.reader);
        self.reader.at_end()
    }

    /// Read the next token; `None` at the end of the data or for a malformed token.
    pub(super) fn next_token(&mut self) -> Option<Token<'a>> {
        read_token(&mut self.reader)
    }

    /// Read the next token if it is a string.
    pub(super) fn next_string(&mut self) -> Option<PsString<'a>> {
        match self.next_token()? {
            Token::String(string) => Some(string),
            _ => None,
        }
    }

    /// Read the next token if it is an integer.
    pub(super) fn next_integer(&mut self) -> Option<i64> {
        match self.next_token()? {
            Token::Integer(value) => Some(value),
            _ => None,
        }
    }
}

fn read_token<'a>(r: &mut Reader<'a>) -> Option<Token<'a>> {
    skip_white_space_and_comments(r);

    match r.peek_byte()? {
        b'(' => string::read_literal(r).map(|data| Token::String(PsString::Literal(data))),
        b'<' => match r.peek_bytes(2) {
            Some(b"<~") => {
                string::read_ascii85(r).map(|data| Token::String(PsString::Ascii85(data)))
            }
            Some(b"<<") => read_delimiter(r, 2),
            _ => string::read_hex(r).map(|data| Token::String(PsString::Hex(data))),
        },
        b'>' => match r.peek_bytes(2) {
            Some(b">>") => read_delimiter(r, 2),
            _ => None,
        },
        b'[' | b']' => read_delimiter(r, 1),
        b'{' => skip_procedure(r).map(|()| Token::Procedure),
        b'/' => {
            r.forward();
            let literal = r.forward_tag(b"/").is_none();
            let bytes = read_regular(r)?;

            Some(Token::Name(Name { bytes, literal }))
        }
        b'.' | b'+' | b'-' | b'0'..=b'9' => {
            // The first byte is regular, so the token is never empty.
            let bytes = read_regular(r)?;

            match number::parse(bytes) {
                Ok(token) => Some(token),
                // Tokens such as `-`, `1st` or `16#` are names.
                Err(number::Error::NotANumber) => Some(Token::Name(Name {
                    bytes,
                    literal: false,
                })),
                Err(number::Error::LimitCheck) => None,
            }
        }
        _ => {
            let bytes = read_regular(r)?;

            (!bytes.is_empty()).then_some(Token::Name(Name {
                bytes,
                literal: false,
            }))
        }
    }
}

/// Read a delimiter of `len` bytes as an executable name.
fn read_delimiter<'a>(r: &mut Reader<'a>, len: usize) -> Option<Token<'a>> {
    r.read_bytes(len).map(|bytes| {
        Token::Name(Name {
            bytes,
            literal: false,
        })
    })
}

/// Read a run of regular characters, which may be empty.
fn read_regular<'a>(r: &mut Reader<'a>) -> Option<&'a [u8]> {
    let start = r.offset();
    r.forward_while(is_regular_character);

    r.range(start..r.offset())
}

/// Skip a procedure with its nested procedures, strings and comments.
fn skip_procedure(r: &mut Reader<'_>) -> Option<()> {
    r.forward_tag(b"{")?;
    let mut depth = 1_usize;

    while depth > 0 {
        match r.peek_byte()? {
            b'{' => {
                r.forward();
                depth += 1;
            }
            b'}' => {
                r.forward();
                depth -= 1;
            }
            b'(' => {
                string::read_literal(r)?;
            }
            b'<' => match r.peek_bytes(2) {
                Some(b"<~") => {
                    string::read_ascii85(r)?;
                }
                Some(b"<<") => r.forward_tag(b"<<")?,
                _ => {
                    string::read_hex(r)?;
                }
            },
            b'%' => skip_white_space_and_comments(r),
            _ => r.forward(),
        }
    }

    Some(())
}

fn skip_white_space_and_comments(r: &mut Reader<'_>) {
    loop {
        match r.peek_byte() {
            Some(b) if is_white_space_character(b) => r.forward(),
            Some(b'%') => {
                r.forward();
                r.forward_while(|b| !is_eol_character(b));
            }
            _ => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Name, PsString, Scanner, Token};

    fn tokens(data: &[u8]) -> Vec<Option<Token<'_>>> {
        let mut scanner = Scanner::new(data);
        let mut tokens = Vec::new();

        while !scanner.at_end() {
            let token = scanner.next_token();
            let failed = token.is_none();
            tokens.push(token);

            if failed {
                break;
            }
        }

        tokens
    }

    fn name(bytes: &[u8], literal: bool) -> Option<Token<'_>> {
        Some(Token::Name(Name { bytes, literal }))
    }

    fn decoded(token: Option<Token<'_>>) -> Option<Vec<u8>> {
        match token? {
            Token::String(string) => string.decode(),
            _ => None,
        }
    }

    fn decode_one(data: &[u8]) -> Option<Vec<u8>> {
        decoded(Scanner::new(data).next_token())
    }

    #[test]
    fn cmap_snippet() {
        let data = b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
            /CMapName /Test-H def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\nendcmap";

        assert_eq!(
            tokens(data),
            vec![
                name(b"CIDInit", true),
                name(b"ProcSet", true),
                name(b"findresource", false),
                name(b"begin", false),
                Some(Token::Integer(12)),
                name(b"dict", false),
                name(b"begin", false),
                name(b"begincmap", false),
                name(b"CMapName", true),
                name(b"Test-H", true),
                name(b"def", false),
                Some(Token::Integer(1)),
                name(b"begincodespacerange", false),
                Some(Token::String(PsString::Hex(b"00"))),
                Some(Token::String(PsString::Hex(b"FF"))),
                name(b"endcodespacerange", false),
                name(b"endcmap", false),
            ]
        );
    }

    #[test]
    fn delimiters_are_executable_names() {
        assert_eq!(
            tokens(b"[1]]<<<41>>>"),
            vec![
                name(b"[", false),
                Some(Token::Integer(1)),
                name(b"]", false),
                name(b"]", false),
                name(b"<<", false),
                Some(Token::String(PsString::Hex(b"41"))),
                name(b">>", false),
            ]
        );
    }

    #[test]
    fn immediate_and_empty_names() {
        assert_eq!(
            tokens(b"//add/x / "),
            vec![name(b"add", false), name(b"x", true), name(b"", true)]
        );
    }

    #[test]
    fn numbers() {
        assert_eq!(
            tokens(b"42 -7 +17 4000000001"),
            vec![
                Some(Token::Integer(42)),
                Some(Token::Integer(-7)),
                Some(Token::Integer(17)),
                Some(Token::Integer(4_000_000_001)),
            ]
        );
        assert_eq!(
            tokens(b"8#1777 16#FFFE 36#ZZ 16#FFFFFFFFFFFFFFFF"),
            vec![
                Some(Token::Integer(0o1777)),
                Some(Token::Integer(0xFFFE)),
                Some(Token::Integer(1295)),
                Some(Token::Integer(-1)),
            ]
        );
        assert_eq!(
            tokens(b"-.002 34.5 1E6 1.e5 9223372036854775808"),
            vec![Some(Token::Real); 5]
        );
    }

    #[test]
    fn number_like_names() {
        for bytes in [
            &b"-"[..],
            b"+",
            b".",
            b"1e",
            b"23A",
            b"13-456",
            b"-16#FF",
            b"16#",
            b"37#1",
            b"8#9",
            b"16#FFFFFFFFFFFFFFFFFFZ",
        ] {
            assert_eq!(tokens(bytes), vec![name(bytes, false)], "{bytes:?}");
        }
    }

    #[test]
    fn numbers_out_of_range_fail() {
        for bytes in [&b"1e400"[..], b"-1e400", b"16#10000000000000000"] {
            let mut scanner = Scanner::new(bytes);
            assert_eq!(scanner.next_token(), None);
            assert!(scanner.at_end(), "the scanner moves behind {bytes:?}");
        }
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(
            tokens(b"% comment\n42 % another\n/Name"),
            vec![Some(Token::Integer(42)), name(b"Name", true)]
        );
    }

    #[test]
    fn procedures_are_skipped() {
        assert_eq!(
            tokens(b"{dup 0 lt {neg} if (}) <7D> <~Ac~> % }\n} /After"),
            vec![Some(Token::Procedure), name(b"After", true)]
        );
    }

    #[test]
    fn unterminated_tokens_fail_at_the_end() {
        for data in [&b"{1 {2}"[..], b"(abc", b"<414", b"<~abc"] {
            let mut scanner = Scanner::new(data);
            assert_eq!(scanner.next_token(), None);
            assert!(scanner.at_end(), "{data:?}");
        }

        let deep = b"{".repeat(100_000);
        assert_eq!(Scanner::new(&deep).next_token(), None);
    }

    #[test]
    fn stray_delimiters_fail_in_place() {
        for data in [&b")"[..], b"}", b">x"] {
            let mut scanner = Scanner::new(data);
            assert_eq!(scanner.next_token(), None);
            assert!(!scanner.at_end(), "{data:?}");
        }
    }

    #[test]
    fn literal_strings() {
        assert_eq!(decode_one(b"()"), Some(b"".to_vec()));
        assert_eq!(
            decode_one(b"(Hi (()) there)"),
            Some(b"Hi (()) there".to_vec())
        );
        assert_eq!(
            decode_one(b"(\\n\\r\\t\\b\\f\\\\\\(\\)\\q)"),
            Some(b"\n\r\t\x08\x0c\\()q".to_vec())
        );
        assert_eq!(decode_one(b"(\\053\\36\\3x)"), Some(b"+\x1e\x03x".to_vec()));
        // Octal values above 255 produce no byte.
        assert_eq!(decode_one(b"(a\\777b)"), Some(b"ab".to_vec()));
        assert_eq!(decode_one(b"(\\0539)"), Some(b"+9".to_vec()));
        assert_eq!(
            decode_one(b"(Hi \\\r\n\nthere)"),
            Some(b"Hi there".to_vec())
        );
        assert_eq!(decode_one(b"(a\r\n\rb)"), Some(b"a\nb".to_vec()));
    }

    #[test]
    fn hex_strings() {
        assert_eq!(decode_one(b"<48 65\n6C6C 6F>"), Some(b"Hello".to_vec()));
        assert_eq!(decode_one(b"<ABC>"), Some(vec![0xAB, 0xC0]));
        assert_eq!(decode_one(b"<aB3e>"), Some(vec![0xAB, 0x3E]));
        assert_eq!(decode_one(b"<>"), Some(Vec::new()));
        assert_eq!(decode_one(b"<4G>"), None);
    }

    #[test]
    fn ascii85_strings() {
        assert_eq!(decode_one(b"<~87cU RDZ~>"), Some(b"Hello".to_vec()));
        assert_eq!(decode_one(b"<~~>"), Some(Vec::new()));
        assert_eq!(decode_one(b"<~z~>"), Some(vec![0; 4]));
        assert_eq!(decode_one(b"<~87~>").map(|d| d.len()), Some(1));
        // A single digit, a group above 2^32 and a byte outside the alphabet are invalid.
        assert_eq!(decode_one(b"<~8~>"), None);
        assert_eq!(decode_one(b"<~uuuuu~>"), None);
        assert_eq!(decode_one(b"<~87{~>"), None);
        // `~` without `>` ends the token there.
        assert_eq!(Scanner::new(b"<~87~").next_token(), None);
    }
}
