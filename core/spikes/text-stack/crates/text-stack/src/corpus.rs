//! Typography correctness corpus and benchmark input.

use crate::fonts::{ARABIC, CJK, DEVANAGARI, EMOJI, FALLBACKS, HEBREW, SANS, SERIF, THAI};
use crate::model::{FontId, ParagraphStyle};

pub const FONT_SIZE: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub name: &'static str,
    pub text: &'static str,
    pub language: &'static str,
    pub primary: FontId,
    /// Line width in points.
    pub width: f32,
    pub rtl: Option<bool>,
}

impl Sample {
    pub fn font_stack(&self) -> Vec<FontId> {
        let mut stack = vec![self.primary];
        stack.extend(FALLBACKS.iter().copied().filter(|&id| id != self.primary));
        stack
    }

    pub fn style<'a>(&'a self, stack: &'a [FontId]) -> ParagraphStyle<'a> {
        ParagraphStyle {
            font_size: FONT_SIZE,
            fonts: stack,
            emoji_font: Some(EMOJI),
            language: self.language,
            rtl: self.rtl,
        }
    }
}

pub const SAMPLES: [Sample; 10] = [
    Sample {
        name: "latin-ligatures-kerning",
        text: "Office affairs: the official fluffy waffle flow. AVATAR, To, Ty, Yo, WAVE. Fjord fifty-fifty.",
        language: "en",
        primary: SERIF,
        width: 220.0,
        rtl: None,
    },
    Sample {
        name: "german-hyphenation",
        text: "Die Donaudampfschifffahrtsgesellschaft beschäftigt Rechtsschutzversicherungsangestellte, deren Arbeitsunfähigkeitsbescheinigungen grundsätzlich unverzüglich weitergeleitet werden.",
        language: "de",
        primary: SANS,
        width: 150.0,
        rtl: None,
    },
    Sample {
        name: "english-hyphenation",
        text: "Hyphenation algorithms determine permissible breakpoints within extraordinarily long words such as internationalization and characteristically.",
        language: "en",
        primary: SANS,
        width: 140.0,
        rtl: None,
    },
    Sample {
        name: "arabic",
        text: "النص العربي يتصل حروفه ببعضها، ويكتب من اليمين إلى اليسار مع الأرقام 2026 والكلمات English.",
        language: "ar",
        primary: ARABIC,
        width: 200.0,
        rtl: None,
    },
    Sample {
        name: "hebrew-mixed",
        text: "שלום עולם! הגרסה 2.5 של RentnerPDF תומכת בטקסט דו-כיווני (bidi) ובמספרים כמו 1,234.",
        language: "he",
        primary: HEBREW,
        width: 200.0,
        rtl: None,
    },
    Sample {
        name: "bidi-in-ltr",
        text: "The phrases «مرحبا بالعالم» and «שלום עולם» both mean hello world; the numbers 123 and ٤٥٦ stay intact.",
        language: "en",
        primary: SANS,
        width: 220.0,
        rtl: None,
    },
    Sample {
        name: "devanagari",
        text: "हिन्दी में संयुक्ताक्षर जैसे क्ष, त्र, ज्ञ और श्र तथा मात्राएँ जैसे कि, की, कृ सही ढंग से बनने चाहिए।",
        language: "hi",
        primary: DEVANAGARI,
        width: 200.0,
        rtl: None,
    },
    Sample {
        name: "thai",
        text: "ภาษาไทยเขียนต่อกันโดยไม่มีการเว้นวรรคระหว่างคำ จึงต้องใช้พจนานุกรมในการตัดคำเพื่อขึ้นบรรทัดใหม่",
        language: "th",
        primary: THAI,
        width: 150.0,
        rtl: None,
    },
    Sample {
        name: "cjk",
        text: "中文排版需要在汉字之间断行，但标点符号不能出现在行首。日本語の文章も、句読点の禁則処理が必要です。",
        language: "zh",
        primary: CJK,
        width: 150.0,
        rtl: None,
    },
    Sample {
        name: "emoji",
        text: "Status ✅ done 👍🏽 team 👨‍👩‍👧 Germany 🇩🇪 love ❤️ keycap 1️⃣ text-style ☺ end.",
        language: "en",
        primary: SANS,
        width: 200.0,
        rtl: None,
    },
];

/// Representative business-document paragraphs for throughput measurements.
pub const BUSINESS_PARAGRAPHS: [(&str, &str); 4] = [
    (
        "de",
        "Sehr geehrte Damen und Herren, hiermit bestätigen wir den Eingang Ihrer Bestellung vom 28.11.2026. Die Lieferung erfolgt voraussichtlich innerhalb von fünf Werktagen. Bitte überweisen Sie den Rechnungsbetrag in Höhe von 1.234,56 € unter Angabe der Rechnungsnummer innerhalb von 14 Tagen auf das unten genannte Konto. Bei Rückfragen steht Ihnen unser Kundenservice gerne zur Verfügung.",
    ),
    (
        "en",
        "Thank you for your order. This invoice covers all services delivered between 1 November and 30 November 2026, including on-site support, software maintenance and the quarterly infrastructure review. Payment is due within thirty days of the invoice date. Please include the invoice number with your transfer so that we can allocate the payment correctly.",
    ),
    (
        "de",
        "Gemäß den Allgemeinen Geschäftsbedingungen bleibt die Ware bis zur vollständigen Bezahlung unser Eigentum. Gewährleistungsansprüche verjähren nach Ablauf von zwölf Monaten ab Gefahrübergang. Abweichende Vereinbarungen bedürfen der Schriftform; mündliche Nebenabreden bestehen nicht.",
    ),
    (
        "en",
        "Line items are listed with their net price, the applicable tax rate and the gross amount. Discounts are applied per line before tax. Totals are rounded commercially to two decimal places; rounding differences of up to one cent per line are therefore possible and do not constitute an error.",
    ),
];
