use std::fmt::Write as _;

use crate::pdf::syntax::object::{Array, Dict};

use super::{FieldType, Widget};

pub(super) fn text(widget: &Widget, value: &str, choice: Option<usize>) -> Vec<u8> {
    let style = Style::new(widget);
    let mut content = style.background();
    let size = (style.height * 0.63).clamp(1.0, 12.0);
    let baseline = ((style.height - size) / 2.0 + size * 0.23).max(0.0);
    content.push_str("/Tx BMC\n");
    if widget.region.list && !widget.region.options.is_empty() {
        let line_height = size * 1.18;
        let rows = ((style.height - 2.0 * style.inset) / line_height)
            .floor()
            .clamp(1.0, 50.0) as usize;
        let start = choice.map_or(0, |selected| selected.saturating_sub(rows - 1));
        for (row, option) in widget
            .region
            .options
            .iter()
            .enumerate()
            .skip(start)
            .take(rows)
        {
            let baseline = style.height - style.inset - size - (row - start) as f64 * line_height;
            if Some(row) == choice {
                let _ = writeln!(
                    content,
                    "0.78 0.87 1 rg {:.4} {:.4} {:.4} {:.4} re f",
                    style.inset,
                    baseline - size * 0.24,
                    style.width - 2.0 * style.inset,
                    line_height,
                );
            }
            draw_line(
                &mut content,
                &option.label,
                style.inset,
                baseline,
                size,
                style.width,
            );
        }
    } else if widget.region.multiline {
        let line_height = size * 1.20;
        let rows = ((style.height - 2.0 * style.inset) / line_height)
            .floor()
            .clamp(1.0, 50.0) as usize;
        let columns = ((style.width - 2.0 * style.inset) / (size * 0.55))
            .floor()
            .clamp(1.0, 512.0) as usize;
        let mut line = String::new();
        let mut row = 0;
        let mut count = 0;
        for character in value
            .chars()
            .chain(std::iter::once('\n'))
            .filter(|&c| c != '\r')
        {
            if character == '\n' || count == columns {
                let baseline = style.height - style.inset - size - row as f64 * line_height;
                draw_line(
                    &mut content,
                    &line,
                    style.inset,
                    baseline,
                    size,
                    style.width,
                );
                line.clear();
                count = 0;
                row += 1;
                if row == rows {
                    break;
                }
            }
            if character != '\n' {
                line.push(if widget.region.password {
                    '*'
                } else {
                    character
                });
                count += 1;
            }
        }
    } else {
        let display = match choice {
            Some(index) => widget
                .region
                .options
                .get(index)
                .map_or(value, |option| option.label.as_str()),
            None => value,
        };
        let masked;
        let display = if widget.region.password {
            masked = "*".repeat(display.chars().count().min(512));
            masked.as_str()
        } else {
            display
        };
        draw_line(
            &mut content,
            display,
            style.inset,
            baseline,
            size,
            style.width,
        );
    }
    content.push_str("EMC\nQ\n");
    stream(widget, content, true)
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
    stream(widget, content, false)
}

fn stream(widget: &Widget, content: String, font: bool) -> Vec<u8> {
    let resources = if font {
        " /Resources << /Font << /RVF << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >>"
    } else {
        ""
    };
    format!(
        "<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 {:.4} {:.4}]{resources} /Length {} >>\nstream\n{content}endstream",
        widget.width, widget.height, content.len(),
    ).into_bytes()
}

struct Style {
    width: f64,
    height: f64,
    rotation: i32,
    inset: f64,
    background: Vec<f64>,
    border: Vec<f64>,
    border_width: f64,
}

impl Style {
    fn new(widget: &Widget) -> Self {
        let properties = widget.annotation.get::<Dict>(b"MK").unwrap_or_default();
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
        let color = |key: &[u8], default: &[f64]| {
            properties
                .get::<Array>(key)
                .map(|values| values.iter::<f64>().take(5).collect::<Vec<_>>())
                .filter(|values| {
                    matches!(values.len(), 1 | 3 | 4) && values.iter().all(|v| v.is_finite())
                })
                .map_or_else(
                    || default.to_vec(),
                    |values| {
                        values
                            .into_iter()
                            .map(|value| value.clamp(0.0, 1.0))
                            .collect()
                    },
                )
        };
        Self {
            width,
            height,
            rotation,
            inset: (border_width + 1.5).min(width * 0.25).min(height * 0.25),
            background: color(b"BG", &[1.0]),
            border: color(b"BC", &[0.35]),
            border_width,
        }
    }

    fn background(&self) -> String {
        let mut content = String::from("q\n");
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
        write_color(&mut content, &self.background, true);
        let _ = writeln!(content, "0 0 {w:.4} {h:.4} re f");
        if self.border_width > 0.0 {
            write_color(&mut content, &self.border, false);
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

fn write_color(content: &mut String, channels: &[f64], fill: bool) {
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
    let _ = writeln!(content, "{operator}");
}

fn draw_line(content: &mut String, value: &str, x: f64, y: f64, size: f64, width: f64) {
    let columns = ((width - 2.0 * x) / (size * 0.29)).ceil().clamp(1.0, 512.0) as usize;
    let _ = write!(content, "0 g BT /RVF {size:.4} Tf {x:.4} {y:.4} Td <");
    for character in value.chars().take(columns) {
        let _ = write!(content, "{:02X}", win_ansi(character));
    }
    content.push_str("> Tj ET\n");
}

fn win_ansi(c: char) -> u8 {
    const SPECIAL: &str = "€\0‚ƒ„…†‡ˆ‰Š‹Œ\0Ž\0\0‘’“”•–—˜™š›œ\0žŸ";
    match c {
        '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c as u8,
        '\t' | '\r' | '\n' => b' ',
        '\0' => b'?',
        _ => SPECIAL
            .chars()
            .position(|value| value == c)
            .and_then(|position| u8::try_from(position + 0x80).ok())
            .unwrap_or(b'?'),
    }
}
