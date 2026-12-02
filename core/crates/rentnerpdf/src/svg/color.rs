//! Colors (CSS Color 4 as SVG uses it): the named colors, `transparent`,
//! hex notation, `rgb()`/`rgba()`, `hsl()`/`hsla()` and `currentColor`.
//! Only arithmetic is used, so every platform computes the same channels.

use super::number::Scanner;

/// A parsed color value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Color {
    /// Gamma-encoded sRGB channels and alpha, each `0.0..=1.0`.
    Rgba([f32; 3], f32),
    /// The element's `color` property.
    Current,
}

impl Color {
    pub(super) const BLACK: Self = Self::Rgba([0.0, 0.0, 0.0], 1.0);
}

pub(super) fn parse_color(text: &str) -> Option<Color> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("currentcolor") {
        return Some(Color::Current);
    }
    if text.eq_ignore_ascii_case("transparent") {
        return Some(Color::Rgba([0.0, 0.0, 0.0], 0.0));
    }
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some(open) = text.find('(') {
        let name = text.get(..open)?.trim().to_ascii_lowercase();
        let arguments = text.get(open + 1..)?.strip_suffix(')')?;
        return match name.as_str() {
            "rgb" | "rgba" => parse_rgb(arguments),
            "hsl" | "hsla" => parse_hsl(arguments),
            _ => None,
        };
    }
    let name = text.to_ascii_lowercase();
    let index = NAMED
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name.as_str()))
        .ok()?;
    let (_, rgb) = NAMED.get(index)?;
    Some(Color::Rgba(rgb.map(channel_from_byte), 1.0))
}

fn channel_from_byte(value: u8) -> f32 {
    f32::from(value) / 255.0
}

fn parse_hex(hex: &str) -> Option<Color> {
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |index: usize| {
        hex.as_bytes()
            .get(index)
            .and_then(|byte| char::from(*byte).to_digit(16))
            .and_then(|value| u8::try_from(value).ok())
    };
    let short = |index: usize| digit(index).map(|value| value * 17);
    let long = |index: usize| Some(digit(index)? * 16 + digit(index + 1)?);
    let (r, g, b, a) = match hex.len() {
        3 => (short(0)?, short(1)?, short(2)?, 255),
        4 => (short(0)?, short(1)?, short(2)?, short(3)?),
        6 => (long(0)?, long(2)?, long(4)?, 255),
        8 => (long(0)?, long(2)?, long(4)?, long(6)?),
        _ => return None,
    };
    Some(Color::Rgba(
        [r, g, b].map(channel_from_byte),
        channel_from_byte(a),
    ))
}

/// The arguments of a color function: comma-separated (legacy) or
/// space-separated with an optional `/ alpha`. Values keep their `%`.
fn arguments(text: &str) -> Option<Vec<(f64, bool)>> {
    let mut scanner = Scanner::new(text);
    let mut values = Vec::new();
    scanner.skip_spaces();
    while !scanner.is_end() {
        let value = scanner.number()?;
        let percent = scanner.eat(b'%');
        // Hue units: `deg` is the default; others are rare.
        if !percent && scanner.rest().starts_with("deg") {
            for _ in 0..3 {
                scanner.advance();
            }
        }
        values.push((value, percent));
        scanner.skip_spaces();
        if !scanner.eat(b',') {
            scanner.eat(b'/');
        }
        scanner.skip_spaces();
    }
    Some(values)
}

fn alpha(value: Option<&(f64, bool)>) -> f32 {
    match value {
        None => 1.0,
        Some((value, true)) => (*value / 100.0).clamp(0.0, 1.0) as f32,
        Some((value, false)) => value.clamp(0.0, 1.0) as f32,
    }
}

fn parse_rgb(text: &str) -> Option<Color> {
    let values = arguments(text)?;
    if !(3..=4).contains(&values.len()) {
        return None;
    }
    let channel = |(value, percent): &(f64, bool)| {
        let fraction = if *percent {
            value / 100.0
        } else {
            value / 255.0
        };
        fraction.clamp(0.0, 1.0) as f32
    };
    Some(Color::Rgba(
        [
            channel(values.first()?),
            channel(values.get(1)?),
            channel(values.get(2)?),
        ],
        alpha(values.get(3)),
    ))
}

fn parse_hsl(text: &str) -> Option<Color> {
    let values = arguments(text)?;
    if !(3..=4).contains(&values.len()) {
        return None;
    }
    let (hue, _) = values.first()?;
    let (saturation, _) = values.get(1)?;
    let (lightness, _) = values.get(2)?;
    let hue = hue.rem_euclid(360.0) / 60.0;
    let saturation = (saturation / 100.0).clamp(0.0, 1.0);
    let lightness = (lightness / 100.0).clamp(0.0, 1.0);
    // CSS Color 4, §7.1.
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match hue {
        h if h < 1.0 => (chroma, x, 0.0),
        h if h < 2.0 => (x, chroma, 0.0),
        h if h < 3.0 => (0.0, chroma, x),
        h if h < 4.0 => (0.0, x, chroma),
        h if h < 5.0 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |value: f64| (value + m).clamp(0.0, 1.0) as f32;
    Some(Color::Rgba(
        [channel(r), channel(g), channel(b)],
        alpha(values.get(3)),
    ))
}

/// The CSS named colors, sorted by name for binary search.
const NAMED: [(&str, [u8; 3]); 148] = [
    ("aliceblue", [240, 248, 255]),
    ("antiquewhite", [250, 235, 215]),
    ("aqua", [0, 255, 255]),
    ("aquamarine", [127, 255, 212]),
    ("azure", [240, 255, 255]),
    ("beige", [245, 245, 220]),
    ("bisque", [255, 228, 196]),
    ("black", [0, 0, 0]),
    ("blanchedalmond", [255, 235, 205]),
    ("blue", [0, 0, 255]),
    ("blueviolet", [138, 43, 226]),
    ("brown", [165, 42, 42]),
    ("burlywood", [222, 184, 135]),
    ("cadetblue", [95, 158, 160]),
    ("chartreuse", [127, 255, 0]),
    ("chocolate", [210, 105, 30]),
    ("coral", [255, 127, 80]),
    ("cornflowerblue", [100, 149, 237]),
    ("cornsilk", [255, 248, 220]),
    ("crimson", [220, 20, 60]),
    ("cyan", [0, 255, 255]),
    ("darkblue", [0, 0, 139]),
    ("darkcyan", [0, 139, 139]),
    ("darkgoldenrod", [184, 134, 11]),
    ("darkgray", [169, 169, 169]),
    ("darkgreen", [0, 100, 0]),
    ("darkgrey", [169, 169, 169]),
    ("darkkhaki", [189, 183, 107]),
    ("darkmagenta", [139, 0, 139]),
    ("darkolivegreen", [85, 107, 47]),
    ("darkorange", [255, 140, 0]),
    ("darkorchid", [153, 50, 204]),
    ("darkred", [139, 0, 0]),
    ("darksalmon", [233, 150, 122]),
    ("darkseagreen", [143, 188, 143]),
    ("darkslateblue", [72, 61, 139]),
    ("darkslategray", [47, 79, 79]),
    ("darkslategrey", [47, 79, 79]),
    ("darkturquoise", [0, 206, 209]),
    ("darkviolet", [148, 0, 211]),
    ("deeppink", [255, 20, 147]),
    ("deepskyblue", [0, 191, 255]),
    ("dimgray", [105, 105, 105]),
    ("dimgrey", [105, 105, 105]),
    ("dodgerblue", [30, 144, 255]),
    ("firebrick", [178, 34, 34]),
    ("floralwhite", [255, 250, 240]),
    ("forestgreen", [34, 139, 34]),
    ("fuchsia", [255, 0, 255]),
    ("gainsboro", [220, 220, 220]),
    ("ghostwhite", [248, 248, 255]),
    ("gold", [255, 215, 0]),
    ("goldenrod", [218, 165, 32]),
    ("gray", [128, 128, 128]),
    ("green", [0, 128, 0]),
    ("greenyellow", [173, 255, 47]),
    ("grey", [128, 128, 128]),
    ("honeydew", [240, 255, 240]),
    ("hotpink", [255, 105, 180]),
    ("indianred", [205, 92, 92]),
    ("indigo", [75, 0, 130]),
    ("ivory", [255, 255, 240]),
    ("khaki", [240, 230, 140]),
    ("lavender", [230, 230, 250]),
    ("lavenderblush", [255, 240, 245]),
    ("lawngreen", [124, 252, 0]),
    ("lemonchiffon", [255, 250, 205]),
    ("lightblue", [173, 216, 230]),
    ("lightcoral", [240, 128, 128]),
    ("lightcyan", [224, 255, 255]),
    ("lightgoldenrodyellow", [250, 250, 210]),
    ("lightgray", [211, 211, 211]),
    ("lightgreen", [144, 238, 144]),
    ("lightgrey", [211, 211, 211]),
    ("lightpink", [255, 182, 193]),
    ("lightsalmon", [255, 160, 122]),
    ("lightseagreen", [32, 178, 170]),
    ("lightskyblue", [135, 206, 250]),
    ("lightslategray", [119, 136, 153]),
    ("lightslategrey", [119, 136, 153]),
    ("lightsteelblue", [176, 196, 222]),
    ("lightyellow", [255, 255, 224]),
    ("lime", [0, 255, 0]),
    ("limegreen", [50, 205, 50]),
    ("linen", [250, 240, 230]),
    ("magenta", [255, 0, 255]),
    ("maroon", [128, 0, 0]),
    ("mediumaquamarine", [102, 205, 170]),
    ("mediumblue", [0, 0, 205]),
    ("mediumorchid", [186, 85, 211]),
    ("mediumpurple", [147, 112, 219]),
    ("mediumseagreen", [60, 179, 113]),
    ("mediumslateblue", [123, 104, 238]),
    ("mediumspringgreen", [0, 250, 154]),
    ("mediumturquoise", [72, 209, 204]),
    ("mediumvioletred", [199, 21, 133]),
    ("midnightblue", [25, 25, 112]),
    ("mintcream", [245, 255, 250]),
    ("mistyrose", [255, 228, 225]),
    ("moccasin", [255, 228, 181]),
    ("navajowhite", [255, 222, 173]),
    ("navy", [0, 0, 128]),
    ("oldlace", [253, 245, 230]),
    ("olive", [128, 128, 0]),
    ("olivedrab", [107, 142, 35]),
    ("orange", [255, 165, 0]),
    ("orangered", [255, 69, 0]),
    ("orchid", [218, 112, 214]),
    ("palegoldenrod", [238, 232, 170]),
    ("palegreen", [152, 251, 152]),
    ("paleturquoise", [175, 238, 238]),
    ("palevioletred", [219, 112, 147]),
    ("papayawhip", [255, 239, 213]),
    ("peachpuff", [255, 218, 185]),
    ("peru", [205, 133, 63]),
    ("pink", [255, 192, 203]),
    ("plum", [221, 160, 221]),
    ("powderblue", [176, 224, 230]),
    ("purple", [128, 0, 128]),
    ("rebeccapurple", [102, 51, 153]),
    ("red", [255, 0, 0]),
    ("rosybrown", [188, 143, 143]),
    ("royalblue", [65, 105, 225]),
    ("saddlebrown", [139, 69, 19]),
    ("salmon", [250, 128, 114]),
    ("sandybrown", [244, 164, 96]),
    ("seagreen", [46, 139, 87]),
    ("seashell", [255, 245, 238]),
    ("sienna", [160, 82, 45]),
    ("silver", [192, 192, 192]),
    ("skyblue", [135, 206, 235]),
    ("slateblue", [106, 90, 205]),
    ("slategray", [112, 128, 144]),
    ("slategrey", [112, 128, 144]),
    ("snow", [255, 250, 250]),
    ("springgreen", [0, 255, 127]),
    ("steelblue", [70, 130, 180]),
    ("tan", [210, 180, 140]),
    ("teal", [0, 128, 128]),
    ("thistle", [216, 191, 216]),
    ("tomato", [255, 99, 71]),
    ("turquoise", [64, 224, 208]),
    ("violet", [238, 130, 238]),
    ("wheat", [245, 222, 179]),
    ("white", [255, 255, 255]),
    ("whitesmoke", [245, 245, 245]),
    ("yellow", [255, 255, 0]),
    ("yellowgreen", [154, 205, 50]),
];
