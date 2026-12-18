use super::*;

const KHMER: &[u8] = include_bytes!("../../../../fixtures/fonts/shaping/Khmer.ttf");

/// Arabic letters keep their isolated forms in vertical text, and Khmer keeps
/// `clig` in both directions.
#[test]
fn vertical_arabic_and_khmer_cases_match_reference() {
    compare(&[
        Case {
            bytes: ARABIC,
            script: *b"Arab",
            language: "ar",
            rtl: false,
            vertical: true,
            text: &["مرحبا بالعالم", "السَّلَامُ", "لا", "فاتورة"],
        },
        Case {
            bytes: KHMER,
            script: *b"Khmr",
            language: "km",
            rtl: false,
            vertical: true,
            text: &["សួស្តី", "ភាសាខ្មែរ", "កម្ពុជា", "កិំ", "ក្រែ"],
        },
    ]);
}

#[test]
fn southeast_asian_and_hangul_cases_match_reference() {
    compare(&[
        Case {
            bytes: KHMER,
            script: *b"Khmr",
            language: "km",
            rtl: false,
            vertical: false,
            text: &["សួស្តី", "ភាសាខ្មែរ", "កម្ពុជា", "កិំ", "ក្រែ"],
        },
        Case {
            bytes: include_bytes!("../../../../fixtures/fonts/shaping/Myanmar.ttf"),
            script: *b"Mymr",
            language: "my",
            rtl: false,
            vertical: false,
            text: &["မြန်မာ", "မင်္ဂလာပါ", "ကျောင်း", "နိုင်ငံ"],
        },
        Case {
            bytes: include_bytes!("../../../../fixtures/fonts/shaping/Lao.ttf"),
            script: *b"Laoo",
            language: "lo",
            rtl: false,
            vertical: false,
            text: &["ສະບາຍດີ", "ນ້ຳ", "ແຂວງ"],
        },
        Case {
            bytes: include_bytes!("../../../../fixtures/fonts/shaping/Hangul.ttf"),
            script: *b"Hang",
            language: "ko",
            rtl: false,
            vertical: false,
            text: &[
                "한글",
                "\u{1100}\u{1161}",
                "\u{1100}\u{1161}\u{11a8}",
                "가\u{11a8}",
                "한\u{302e}글\u{302f}",
            ],
        },
        Case {
            bytes: include_bytes!("../../../../fixtures/fonts/shaping/Bengali.ttf"),
            script: *b"Beng",
            language: "bn",
            rtl: false,
            vertical: false,
            text: &["বাংলা", "নমস্কার", "প্রিন্ট", "শ্রেণি"],
        },
    ]);
}
