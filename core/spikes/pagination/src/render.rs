//! Debug rendering of a paginated layout to PDF with krilla: fragment outlines
//! plus text, to inspect pagination decisions visually.

use std::sync::Arc;

use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};

use crate::document::PageSpec;
use crate::format_euro;
use crate::paginate::{Layout, Placed, PlacedKind};

const NOTO_SANS: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");

fn outline(surface: &mut Surface, fragment: &Placed, color: rgb::Color) -> Result<(), String> {
    let mut builder = PathBuilder::new();
    let rect = Rect::from_xywh(
        fragment.x,
        fragment.y,
        fragment.width.max(0.1),
        fragment.height.max(0.1),
    )
    .ok_or("invalid fragment rect")?;
    builder.push_rect(rect);
    let path = builder.finish().ok_or("invalid fragment path")?;
    surface.set_fill(None);
    surface.set_stroke(Some(Stroke {
        paint: color.into(),
        width: 0.5,
        ..Default::default()
    }));
    surface.draw_path(&path);
    surface.set_stroke(None);
    Ok(())
}

fn label(surface: &mut Surface, font: &Font, x: f32, y: f32, size: f32, text: &str) {
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(20, 20, 20).into(),
        ..Default::default()
    }));
    surface.draw_text(
        Point::from_xy(x, y),
        font.clone(),
        size,
        text,
        false,
        TextDirection::Auto,
    );
}

fn cells(surface: &mut Surface, font: &Font, fragment: &Placed, values: &[String], size: f32) {
    let width = fragment.width / values.len().max(1) as f32;
    for (index, value) in values.iter().enumerate() {
        label(
            surface,
            font,
            fragment.x + 4.0 + index as f32 * width,
            fragment.y + size + 3.0,
            size,
            value,
        );
    }
}

/// Renders the layout; fragment colors: text blue, images orange, tables green,
/// running totals purple, page header/footer gray, forced content red.
pub fn render(layout: &Layout, spec: &PageSpec) -> Result<Vec<u8>, String> {
    let font = Font::new(Arc::new(NOTO_SANS.to_vec()).into(), 0).ok_or("invalid font")?;
    let mut pdf = krilla::Document::new();
    for page in &layout.pages {
        let settings = PageSettings::from_wh(spec.width, spec.height).ok_or("invalid page size")?;
        let mut pdf_page = pdf.start_page_with(settings);
        let mut surface = pdf_page.surface();
        for fragment in &page.fragments {
            let color = if fragment.kind.is_forced() {
                rgb::Color::new(220, 38, 38)
            } else {
                match fragment.kind {
                    PlacedKind::Lines { .. } => rgb::Color::new(37, 99, 235),
                    PlacedKind::Image { .. } => rgb::Color::new(234, 88, 12),
                    PlacedKind::TableHeader { .. } | PlacedKind::TableRow { .. } => {
                        rgb::Color::new(22, 163, 74)
                    }
                    PlacedKind::BroughtForward { .. } | PlacedKind::CarriedForward { .. } => {
                        rgb::Color::new(147, 51, 234)
                    }
                    PlacedKind::PageHeader { .. } | PlacedKind::PageFooter { .. } => {
                        rgb::Color::new(156, 163, 175)
                    }
                }
            };
            outline(&mut surface, fragment, color)?;
            match &fragment.kind {
                PlacedKind::Lines { lines, style, .. } => {
                    for (index, line) in lines.iter().enumerate() {
                        let baseline =
                            fragment.y + index as f32 * style.line_height + style.font_size;
                        label(
                            &mut surface,
                            &font,
                            fragment.x,
                            baseline,
                            style.font_size,
                            line,
                        );
                    }
                }
                PlacedKind::Image { item, forced } => {
                    let text = if *forced {
                        format!("image #{item} (forced, clipped)")
                    } else {
                        format!("image #{item}")
                    };
                    label(
                        &mut surface,
                        &font,
                        fragment.x + 4.0,
                        fragment.y + 12.0,
                        8.0,
                        &text,
                    );
                }
                PlacedKind::TableHeader { cells: values, .. }
                | PlacedKind::TableRow { cells: values, .. } => {
                    cells(&mut surface, &font, fragment, values, 9.0);
                }
                PlacedKind::BroughtForward { cents, .. } => {
                    label(
                        &mut surface,
                        &font,
                        fragment.x + 4.0,
                        fragment.y + 12.0,
                        9.0,
                        &format!("Brought forward: {}", format_euro(*cents)),
                    );
                }
                PlacedKind::CarriedForward { cents, .. } => {
                    label(
                        &mut surface,
                        &font,
                        fragment.x + 4.0,
                        fragment.y + 12.0,
                        9.0,
                        &format!("Carried forward: {}", format_euro(*cents)),
                    );
                }
                PlacedKind::PageHeader { text } | PlacedKind::PageFooter { text } => {
                    label(
                        &mut surface,
                        &font,
                        fragment.x,
                        fragment.y + 14.0,
                        8.0,
                        text,
                    );
                }
            }
        }
        surface.finish();
        pdf_page.finish();
    }
    pdf.finish().map_err(|error| format!("{error:?}"))
}
