use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::interpreter::syntax::content::TypedIter;
use crate::interpreter::syntax::content::ops::{TextFont, TypedInstruction};
use crate::interpreter::syntax::object::Number;
use crate::pdf::syntax::object::{Array, Dict, Object};
use crate::viewer::UPPER_HEX;

use super::fonts::{Fonts, Glyph, Resource};
use super::shaped::{Align, Need, Request};
use super::{Error, FieldType, Update, Widget};

/// A hard cap for rows of zero-width characters.
const MAX_ROW_CHARACTERS: usize = 512;

/// The text of a field as its default appearance describes it.
#[derive(Clone, Copy, Default)]
pub(super) struct TextStyle {
    /// `None` if the text takes the size that fits.
    size: Option<f64>,
    color: Option<Color>,
    align: Align,
}

impl TextStyle {
    /// Reads the operators `Tf`, `g`, `rg` and `k` of the `DA` string. The
    /// font stays out: it is often not in the file.
    pub(super) fn new(appearance: Option<Object>, quadding: Option<Object>) -> Self {
        let mut style = Self {
            align: match quadding {
                Some(Object::Number(value)) => Align::new(value as u32),
                _ => Align::Start,
            },
            ..Self::default()
        };
        let Some(Object::String(operators)) = appearance else {
            return style;
        };
        let channel = |number: Number| number.as_f64().clamp(0.0, 1.0);
        let mut operators = TypedIter::new(&operators);
        while let Some(operator) = operators.next() {
            match operator {
                TypedInstruction::TextFont(TextFont(_, size)) => {
                    style.size = Some(size.as_f64()).filter(|size| *size > 0.0);
                }
                TypedInstruction::NonStrokeColorDeviceGray(color) => {
                    style.color = Some(Color::Gray(channel(color.0)));
                }
                TypedInstruction::NonStrokeColorDeviceRgb(color) => {
                    let channels = [color.0, color.1, color.2];
                    style.color = Some(Color::Rgb(channels.map(channel)));
                }
                TypedInstruction::NonStrokeColorCmyk(color) => {
                    let channels = [color.0, color.1, color.2, color.3];
                    style.color = Some(Color::Cmyk(channels.map(channel)));
                }
                _ => {}
            }
        }
        style
    }
}

/// The appearance of `value`; for a choice field, `choices` are the selected
/// options in their order.
pub(super) fn text(
    widget: &Widget,
    value: &str,
    choices: &[usize],
    fonts: &mut Fonts<'_>,
    update: &mut Update,
) -> Result<Vec<u8>, Error> {
    let mask;
    let value = if widget.region.password {
        mask = "\u{2022}".repeat(value.chars().take(MAX_ROW_CHARACTERS).count());
        &mask
    } else {
        value
    };
    let style = Style::new(widget);
    let mut content = style.background();
    let mut resources = BTreeSet::new();
    let fitting = (style.height * 0.63).clamp(1.0, 12.0);
    let size = widget
        .text
        .size
        .map_or(fitting, |size| size.clamp(1.0, 1000.0));
    let baseline = ((style.height - size) / 2.0 + size * 0.23).max(0.0);
    content.push_str("/Tx BMC\n");
    let mut draw_text = |content: &mut String, value: &str, baseline, multiline| {
        write_color(content, widget.text.color.unwrap_or(Color::Gray(0.0)), true);
        write_text(
            content,
            value,
            &style,
            (baseline, size, multiline),
            fonts,
            update,
            &mut resources,
        )
    };
    if widget.region.list && !widget.region.options.is_empty() {
        let line_height = size * 1.18;
        let rows = ((style.height - 2.0 * style.inset) / line_height)
            .floor()
            .clamp(1.0, 50.0) as usize;
        let start = choices
            .first()
            .map_or(0, |selected| selected.saturating_sub(rows - 1));
        for (row, option) in widget
            .region
            .options
            .iter()
            .enumerate()
            .skip(start)
            .take(rows)
        {
            let baseline = style.height - style.inset - size - (row - start) as f64 * line_height;
            if choices.contains(&row) {
                let _ = writeln!(
                    content,
                    "0.78 0.87 1 rg {:.4} {:.4} {:.4} {:.4} re f",
                    style.inset,
                    baseline - size * 0.24,
                    style.width - 2.0 * style.inset,
                    line_height,
                );
            }
            draw_text(&mut content, &option.label, baseline, false)?;
        }
    } else if widget.region.multiline {
        let first = style.height - style.inset - size;
        draw_text(&mut content, value, first, true)?;
    } else {
        let choice = choices
            .first()
            .and_then(|&index| widget.region.options.get(index));
        let display = choice.map_or(value, |option| &option.label);
        draw_text(&mut content, display, baseline, false)?;
    }
    content.push_str("EMC\nQ\n");
    Ok(stream(widget, &content, &resources))
}

pub(super) fn button(widget: &Widget, selected: bool) -> Vec<u8> {
    let style = Style::new(widget);
    let mut content = style.background();
    if selected {
        let (w, h) = (style.width, style.height);
        if widget.region.field_type == FieldType::Radio {
            let x = w * 0.5;
            let y = h * 0.5;
            let r = w.min(h) * 0.23;
            let k = r * 0.552_284_75;
            let _ = writeln!(
                content,
                "0 g {:.4} {y:.4} m {:.4} {:.4} {:.4} {:.4} {x:.4} {:.4} c \
                {:.4} {:.4} {:.4} {:.4} {:.4} {y:.4} c \
                {:.4} {:.4} {:.4} {:.4} {x:.4} {:.4} c \
                {:.4} {:.4} {:.4} {:.4} {:.4} {y:.4} c f",
                x + r,
                x + r,
                y + k,
                x + k,
                y + r,
                y + r,
                x - k,
                y + r,
                x - r,
                y + k,
                x - r,
                x - r,
                y - k,
                x - k,
                y - r,
                y - r,
                x + k,
                y - r,
                x + r,
                y - k,
                x + r,
            );
        } else {
            let _ = writeln!(
                content,
                "0 G {:.4} w 1 J 1 j {:.4} {:.4} m {:.4} {:.4} l {:.4} {:.4} l S",
                w.min(h) * 0.11,
                w * 0.20,
                h * 0.48,
                w * 0.40,
                h * 0.28,
                w * 0.80,
                h * 0.73,
            );
        }
    }
    content.push_str("Q\n");
    stream(widget, &content, &BTreeSet::new())
}

fn stream(widget: &Widget, content: &str, resources: &BTreeSet<Resource>) -> Vec<u8> {
    let mut out = String::with_capacity(content.len() + 128);
    let _ = write!(
        out,
        "<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 {:.4} {:.4}]",
        widget.width, widget.height,
    );
    if !resources.is_empty() {
        out.push_str(" /Resources << /Font << ");
        for resource in resources {
            resource.write_font(&mut out);
        }
        out.push_str(" >> >>");
    }
    let _ = write!(out, " /Length {} >>\nstream\n", content.len(),);
    out.push_str(content);
    out.push_str("endstream");
    out.into_bytes()
}

#[derive(Clone, Copy)]
enum Color {
    Gray(f64),
    Rgb([f64; 3]),
    Cmyk([f64; 4]),
}

impl Color {
    fn as_slice(&self) -> &[f64] {
        match self {
            Self::Gray(v) => std::slice::from_ref(v),
            Self::Rgb(v) => v,
            Self::Cmyk(v) => v,
        }
    }
}

struct Style {
    width: f64,
    height: f64,
    rotation: i32,
    inset: f64,
    background: Option<Color>,
    border: Option<Color>,
    border_width: f64,
    align: Align,
}

impl Style {
    fn new(widget: &Widget) -> Self {
        let characteristics = widget.annotation.get::<Dict>(b"MK");
        // Without this dictionary, a field gets colors that show where it is.
        let is_unknown = characteristics.is_none();
        let properties = characteristics.unwrap_or_default();
        let rotation = properties.get::<i32>(b"R").unwrap_or(0).rem_euclid(360);
        let (width, height) = if matches!(rotation, 90 | 270) {
            (widget.height, widget.width)
        } else {
            (widget.width, widget.height)
        };
        let border_width = widget
            .annotation
            .get::<Dict>(b"BS")
            .and_then(|style| style.get::<f64>(b"W"))
            .filter(|value| value.is_finite())
            .unwrap_or(0.6)
            .clamp(0.0, width.min(height) * 0.25);
        let color = |key: &[u8], default: Color| -> Option<Color> {
            let default = is_unknown.then_some(default);
            let Some(array) = properties.get::<Array>(key) else {
                return default;
            };
            let mut vals = [0.0f64; 5];
            let mut len = 0usize;
            for value in array.iter::<f64>().take(5) {
                if !value.is_finite() {
                    return default;
                }
                vals[len] = value.clamp(0.0, 1.0);
                len += 1;
            }
            match len {
                1 => Some(Color::Gray(vals[0])),
                3 => Some(Color::Rgb([vals[0], vals[1], vals[2]])),
                4 => Some(Color::Cmyk([vals[0], vals[1], vals[2], vals[3]])),
                _ => default,
            }
        };
        Self {
            width,
            height,
            rotation,
            inset: (border_width + 1.5).min(width * 0.25).min(height * 0.25),
            background: color(b"BG", Color::Gray(1.0)),
            border: color(b"BC", Color::Gray(0.35)),
            border_width,
            align: widget.text.align,
        }
    }

    fn background(&self) -> String {
        let mut content = String::with_capacity(256);
        content.push_str("q\n");
        let (w, h) = (self.width, self.height);
        match self.rotation {
            90 => {
                let _ = writeln!(content, "0 1 -1 0 {h:.4} 0 cm");
            }
            180 => {
                let _ = writeln!(content, "-1 0 0 -1 {w:.4} {h:.4} cm");
            }
            270 => {
                let _ = writeln!(content, "0 -1 1 0 0 {w:.4} cm");
            }
            _ => {}
        }
        if let Some(background) = self.background {
            write_color(&mut content, background, true);
            let _ = writeln!(content, "0 0 {w:.4} {h:.4} re f");
        }
        if let Some(border) = self.border.filter(|_| self.border_width > 0.0) {
            write_color(&mut content, border, false);
            let inset = self.border_width * 0.5;
            let _ = writeln!(
                content,
                "{:.4} w {inset:.4} {inset:.4} {:.4} {:.4} re S",
                self.border_width,
                w - self.border_width,
                h - self.border_width,
            );
        }
        let i = self.inset;
        let _ = writeln!(
            content,
            "{i:.4} {i:.4} {:.4} {:.4} re W n",
            w - 2.0 * i,
            h - 2.0 * i
        );
        content
    }
}

fn write_color(content: &mut String, color: Color, fill: bool) {
    let channels = color.as_slice();
    let operator = match (channels.len(), fill) {
        (3, true) => "rg",
        (3, false) => "RG",
        (4, true) => "k",
        (4, false) => "K",
        (_, true) => "g",
        (_, false) => "G",
    };
    for channel in channels {
        let _ = write!(content, "{channel:.4} ");
    }
    content.push_str(operator);
    content.push('\n');
}

fn write_text(
    content: &mut String,
    value: &str,
    style: &Style,
    (baseline, size, multiline): (f64, f64, bool),
    fonts: &mut Fonts<'_>,
    update: &mut Update,
    resources: &mut BTreeSet<Resource>,
) -> Result<(), Error> {
    let line_height = size * 1.20;
    let rows = if multiline {
        ((style.height - 2.0 * style.inset) / line_height)
            .floor()
            .clamp(1.0, 50.0) as usize
    } else {
        1
    };
    let place = Placement {
        x: style.inset,
        baseline,
        width: style.width - 2.0 * style.inset,
        size,
        line_height,
        rows,
        multiline,
        align: style.align,
    };
    let is_missing = |result: &Result<(), Error>| matches!(result, Err(Error::MissingFormGlyph));
    let start = content.len();
    let need = Need::of(value);
    if need == Need::None {
        let result = write_characters(content, value, place, fonts, update, resources);
        if !is_missing(&result) || !fonts.has_supplied() {
            return result;
        }
        content.truncate(start);
    }
    // No more than the rows can show.
    let end = value
        .char_indices()
        .nth(rows * MAX_ROW_CHARACTERS)
        .map_or(value.len(), |(index, _)| index);
    let mut text = value[..end].replace("\r\n", "\n").replace('\r', "\n");
    if !multiline {
        text = text.replace(['\t', '\n'], " ");
    }
    let request = Request {
        text,
        width: place.width as f32,
        size: size as f32,
        line_height: line_height as f32,
        multiline,
        align: style.align,
    };
    let origin = (place.x, baseline);
    let result = fonts.write_shaped(content, &request, origin, rows, update, resources);
    if need == Need::Marks && is_missing(&result) {
        // The document can still have one glyph for each character.
        content.truncate(start);
        return write_characters(content, value, place, fonts, update, resources);
    }
    result
}

/// Where a value goes, in points from the bottom left of its widget.
#[derive(Clone, Copy)]
struct Placement {
    x: f64,
    /// The baseline of the first line.
    baseline: f64,
    width: f64,
    size: f64,
    line_height: f64,
    rows: usize,
    multiline: bool,
    align: Align,
}

/// Writes one glyph per character.
fn write_characters(
    content: &mut String,
    value: &str,
    Placement {
        x,
        baseline,
        width,
        size,
        line_height,
        rows,
        multiline,
        align,
    }: Placement,
    fonts: &mut Fonts<'_>,
    update: &mut Update,
    resources: &mut BTreeSet<Resource>,
) -> Result<(), Error> {
    let standard = value
        .chars()
        .take(rows * MAX_ROW_CHARACTERS)
        .all(|character| win_ansi(character).is_some());
    let start = |used: f64| x + (width - used).max(0.0) * align.before();
    let mut line = Vec::new();
    let mut used = 0.0;
    let mut row = 0;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        let glyph = if multiline && matches!(c, '\r' | '\n') {
            if c == '\r' {
                chars.next_if_eq(&'\n');
            }
            None
        } else {
            let character = if matches!(c, '\t' | '\r' | '\n') {
                ' '
            } else {
                c
            };
            let code = if standard { win_ansi(character) } else { None };
            Some(fonts.encode(character, code, update)?)
        };
        let advance = glyph.as_ref().map_or(0.0, |g| g.advance * size / 1000.0);
        // Wrap before clipping a wide glyph. Keep a hard cap for zero-width marks.
        if glyph.is_none()
            || line.len() == MAX_ROW_CHARACTERS
            || (multiline && !line.is_empty() && used + advance > width)
        {
            let y = baseline - row as f64 * line_height;
            write_line(content, &line, start(used), y, size, resources);
            line.clear();
            row += 1;
            if row == rows {
                return Ok(());
            }
            used = 0.0;
        }
        if let Some(glyph) = glyph {
            used += advance;
            line.push(glyph);
        }
    }
    if !line.is_empty() {
        let y = baseline - row as f64 * line_height;
        write_line(content, &line, start(used), y, size, resources);
    }
    Ok(())
}

fn write_line(
    content: &mut String,
    line: &[Glyph],
    x: f64,
    y: f64,
    size: f64,
    resources: &mut BTreeSet<Resource>,
) {
    let _ = writeln!(content, "BT {x:.4} {y:.4} Td");
    let mut current = None;
    let mut open = false;
    for glyph in line {
        let switch_font = current != Some(glyph.resource);
        if open && (switch_font || glyph.actual_text.is_some()) {
            content.push_str("> Tj\n");
            open = false;
        }
        if switch_font {
            resources.insert(glyph.resource);
            glyph.resource.write_name(content);
            let _ = writeln!(content, " {size:.4} Tf");
            current = Some(glyph.resource);
        }
        if let Some(text) = glyph.actual_text {
            write_actual_text(content, text.encode_utf8(&mut [0; 4]));
        }
        if !open {
            content.push('<');
            open = true;
        }
        if glyph.resource == Resource::Helvetica {
            let [_, low] = glyph.code.to_be_bytes();
            hex_byte(content, low);
        } else {
            write_code(content, glyph.code);
        }
        if glyph.actual_text.is_some() {
            content.push_str("> Tj\nEMC\n");
            open = false;
        }
    }
    if open {
        content.push_str("> Tj\n");
    }
    content.push_str("ET\n");
}

/// Starts marked content that stands for `text`.
pub(super) fn write_actual_text(content: &mut String, text: &str) {
    content.push_str("/Span << /ActualText <FEFF");
    for unit in text.encode_utf16() {
        write_code(content, unit);
    }
    content.push_str("> >> BDC\n");
}

pub(super) fn write_code(content: &mut String, code: u16) {
    for byte in code.to_be_bytes() {
        hex_byte(content, byte);
    }
}

fn hex_byte(content: &mut String, byte: u8) {
    content.push(char::from(UPPER_HEX[usize::from(byte >> 4)]));
    content.push(char::from(UPPER_HEX[usize::from(byte & 15)]));
}

fn win_ansi(c: char) -> Option<u8> {
    Some(match c {
        '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c as u8,
        '\t' | '\r' | '\n' => b' ',
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8a,
        '‹' => 0x8b,
        'Œ' => 0x8c,
        'Ž' => 0x8e,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9a,
        '›' => 0x9b,
        'œ' => 0x9c,
        'ž' => 0x9e,
        'Ÿ' => 0x9f,
        _ => return None,
    })
}
