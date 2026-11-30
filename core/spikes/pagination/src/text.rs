//! Stand-in for the real text stack (Spike B): greedy word wrapping with an
//! average glyph width. Good enough to exercise pagination semantics.

/// Average glyph advance as a fraction of the font size.
pub const AVERAGE_ADVANCE: f32 = 0.5;

fn advance(font_size: f32) -> f32 {
    font_size * AVERAGE_ADVANCE
}

pub fn max_content_width(text: &str, font_size: f32) -> f32 {
    text.split_whitespace()
        .map(|word| word.chars().count() + 1)
        .sum::<usize>()
        .saturating_sub(1) as f32
        * advance(font_size)
}

pub fn min_content_width(text: &str, font_size: f32) -> f32 {
    text.split_whitespace()
        .map(|word| word.chars().count())
        .max()
        .unwrap_or(0) as f32
        * advance(font_size)
}

/// Wraps text into lines that fit `width`; words longer than a line are split.
pub fn wrap(text: &str, font_size: f32, width: f32) -> Vec<String> {
    let capacity = ((width / advance(font_size)).floor() as usize).max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut line_chars = 0usize;
    for word in text.split_whitespace() {
        let mut chars: Vec<char> = word.chars().collect();
        while chars.len() > capacity {
            if line_chars > 0 {
                lines.push(std::mem::take(&mut line));
                line_chars = 0;
            }
            let rest = chars.split_off(capacity);
            lines.push(chars.into_iter().collect());
            chars = rest;
        }
        let needed = if line_chars == 0 {
            chars.len()
        } else {
            line_chars + 1 + chars.len()
        };
        if needed > capacity && line_chars > 0 {
            lines.push(std::mem::take(&mut line));
            line_chars = 0;
        }
        if line_chars > 0 {
            line.push(' ');
            line_chars += 1;
        }
        line_chars += chars.len();
        line.extend(chars);
    }
    if line_chars > 0 {
        lines.push(line);
    }
    lines
}
