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
