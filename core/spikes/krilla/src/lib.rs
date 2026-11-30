//! Spike D: krilla capability check for RentnerPDF.
//!
//! Generates the documents the spike validates with veraPDF and measures:
//! a Factur-X invoice as PDF/A-3b, a tagged PDF/UA-1 report, and plain
//! multi-page documents for memory and time measurements.
#![forbid(unsafe_code)]

use std::num::NonZeroU16;
use std::sync::Arc;

use krilla::color::rgb;
use krilla::configure::{Accessibility, Archival, ConfigurationBuilder};
use krilla::embed::{AssociationKind, EmbeddedFile, MimeType};
use krilla::geom::{PathBuilder, Point, Rect, Size};
use krilla::image::Image;
use krilla::metadata::xmp::{Namespace, PropertyDescription, Schema, SimpleType};
use krilla::metadata::{DateTime, Metadata};
use krilla::outline::Outline;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, ContentTag, Identifier, SpanTag, TableHeaderScope, Tag, TagGroup,
    TagTree,
};
use krilla::text::{Font, TextDirection};
use krilla::{Document, SerializeSettings};
use krilla_svg::{SurfaceExt, SvgSettings};

const NOTO_SANS: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
const FACTUR_X_XML: &[u8] = include_bytes!("../fixtures/factur-x.xml");
const A4: (f32, f32) = (595.0, 842.0);

const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40" viewBox="0 0 120 40">
  <rect x="0" y="0" width="120" height="40" rx="6" fill="#0f766e"/>
  <circle cx="20" cy="20" r="10" fill="#ffffff"/>
  <path d="M40 28 L52 12 L64 28 Z" fill="#99f6e4"/>
</svg>"##;

fn font() -> Result<Font, String> {
    Font::new(Arc::new(NOTO_SANS.to_vec()).into(), 0).ok_or_else(|| "invalid font".to_owned())
}

fn page_settings() -> Result<PageSettings, String> {
    PageSettings::from_wh(A4.0, A4.1).ok_or_else(|| "invalid page size".to_owned())
}

fn text(surface: &mut Surface, font: &Font, x: f32, y: f32, size: f32, content: &str) {
    surface.draw_text(
        Point::from_xy(x, y),
        font.clone(),
        size,
        content,
        false,
        TextDirection::Auto,
    );
}

fn rule(surface: &mut Surface, x: f32, y: f32, width: f32) -> Result<(), String> {
    let mut builder = PathBuilder::new();
    builder.push_rect(Rect::from_xywh(x, y, width, 0.8).ok_or("invalid rect")?);
    let path = builder.finish().ok_or("invalid path")?;
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(160, 160, 160).into(),
        ..Default::default()
    }));
    surface.draw_path(&path);
    surface.set_fill(None);
    Ok(())
}

/// A small PNG (with alpha) generated in memory, so the spike needs no image assets.
fn generated_png() -> Result<Vec<u8>, String> {
    let (width, height) = (64u32, 64u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[
                (x * 4) as u8,
                (y * 4) as u8,
                160,
                if (x + y) % 16 < 8 { 255 } else { 128 },
            ]);
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// A small baseline JPEG generated in memory, to observe DCT passthrough.
fn generated_jpeg() -> Result<Vec<u8>, String> {
    let (width, height) = (64u16, 64u16);
    let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[(x * 4) as u8, 120, (y * 4) as u8]);
        }
    }
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 85)
        .encode(&pixels, width, height, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn factur_x_metadata() -> Metadata {
    let fx = Namespace::new("fx", "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#");
    let describe = |name: &str, description: &str| {
        PropertyDescription::new(name, SimpleType::Text, description)
    };
    let schema = Schema::new(fx.clone())
        .name("Factur-X PDFA Extension Schema")
        .property(describe("DocumentType", "Type of the embedded XML"))
        .property(describe(
            "DocumentFileName",
            "File name of the embedded XML",
        ))
        .property(describe("Version", "Version of the Factur-X profile"))
        .property(describe(
            "ConformanceLevel",
            "Conformance level of the invoice",
        ));
    Metadata::new()
        .title("Invoice INV-2026-0001".to_owned())
        .language("de-DE".to_owned())
        .creator("RentnerPDF krilla spike".to_owned())
        .creation_date(DateTime::new(2026).month(11).day(30))
        .custom_xmp_schema(schema)
        .custom_xmp_property(fx.property("DocumentType", "INVOICE"))
        .custom_xmp_property(fx.property("DocumentFileName", "factur-x.xml"))
        .custom_xmp_property(fx.property("Version", "1.0"))
        .custom_xmp_property(fx.property("ConformanceLevel", "EN 16931"))
}

/// Factur-X/ZUGFeRD-style invoice: PDF/A-3b, embedded XML (AFRelationship
/// Alternative), Factur-X XMP extension schema, subset font, SVG, PNG and JPEG.
pub fn facturx_invoice() -> Result<Vec<u8>, String> {
    let configuration = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A3_B)
        .finish()
        .map_err(|e| format!("{e:?}"))?;
    let mut document = Document::new_with(SerializeSettings {
        configuration,
        ..Default::default()
    });
    document.set_metadata(factur_x_metadata());
    document
        .embed_file(EmbeddedFile {
            path: "factur-x.xml".to_owned(),
            mime_type: MimeType::new("text/xml"),
            description: Some("Factur-X invoice".to_owned()),
            association_kind: AssociationKind::Alternative,
            data: Arc::new(FACTUR_X_XML.to_vec()).into(),
            modification_date: Some(DateTime::new(2026).month(11).day(30)),
            compress: Some(true),
            location: None,
        })
        .ok_or("embedding the XML failed")?;

    let font = font()?;
    let logo = krilla_svg::usvg::Tree::from_str(LOGO_SVG, &krilla_svg::usvg::Options::default())
        .map_err(|e| e.to_string())?;
    let png = Image::from_png(generated_png()?.into(), false)?;
    let jpeg = Image::from_jpeg(generated_jpeg()?.into(), false)?;

    let mut page = document.start_page_with(page_settings()?);
    let mut surface = page.surface();
    surface.push_transform(&krilla::geom::Transform::from_translate(56.0, 48.0));
    surface.draw_svg(
        &logo,
        Size::from_wh(120.0, 40.0).ok_or("size")?,
        SvgSettings::default(),
    );
    surface.pop();
    text(
        &mut surface,
        &font,
        56.0,
        130.0,
        22.0,
        "Rechnung INV-2026-0001",
    );
    text(
        &mut surface,
        &font,
        56.0,
        160.0,
        10.0,
        "Example Seller GmbH · Musterstraße 1 · 12345 Musterstadt",
    );
    text(
        &mut surface,
        &font,
        56.0,
        175.0,
        10.0,
        "Example Buyer AG · Beispielweg 2 · 54321 Beispielstadt",
    );
    rule(&mut surface, 56.0, 200.0, 483.0)?;
    let rows = [
        ("Position", "Menge", "Betrag"),
        ("Beratung PDF-Engine", "8 h", "800,00 €"),
        ("Einrichtung CI/CD", "2 h", "200,00 €"),
        ("Zwischensumme", "", "1.000,00 €"),
        ("USt. 19 %", "", "190,00 €"),
        ("Gesamt", "", "1.190,00 €"),
    ];
    for (index, (item, quantity, amount)) in rows.iter().enumerate() {
        let y = 225.0 + index as f32 * 20.0;
        text(&mut surface, &font, 56.0, y, 10.0, item);
        text(&mut surface, &font, 360.0, y, 10.0, quantity);
        text(&mut surface, &font, 460.0, y, 10.0, amount);
    }
    surface.push_transform(&krilla::geom::Transform::from_translate(56.0, 400.0));
    surface.draw_image(png, Size::from_wh(64.0, 64.0).ok_or("size")?);
    surface.pop();
    surface.push_transform(&krilla::geom::Transform::from_translate(140.0, 400.0));
    surface.draw_image(jpeg, Size::from_wh(64.0, 64.0).ok_or("size")?);
    surface.pop();
    surface.finish();
    page.finish();
    document.finish().map_err(|e| format!("{e:?}"))
}

fn tagged_text(
    surface: &mut Surface,
    font: &Font,
    position: (f32, f32),
    size: f32,
    content: &str,
) -> Identifier {
    let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
    text(surface, font, position.0, position.1, size, content);
    surface.end_tagged();
    id
}

/// Tagged report: PDF/UA-1 (combined with PDF/A-2a), headings, paragraph,
/// table with header cells, figure with alternative text, header/footer artifacts.
pub fn accessible_report() -> Result<Vec<u8>, String> {
    let configuration = ConfigurationBuilder::new()
        .with_accessibility_validator(Accessibility::UA1)
        .with_archival_validator(Archival::A2_A)
        .finish()
        .map_err(|e| format!("{e:?}"))?;
    let mut document = Document::new_with(SerializeSettings {
        configuration,
        enable_tagging: true,
        ..Default::default()
    });
    document.set_metadata(
        Metadata::new()
            .title("Quarterly report".to_owned())
            .language("en-US".to_owned())
            .creation_date(DateTime::new(2026).month(11).day(30))
            .display_doc_title(true),
    );
    document.set_outline(Outline::new());

    let font = font()?;
    let logo = krilla_svg::usvg::Tree::from_str(LOGO_SVG, &krilla_svg::usvg::Options::default())
        .map_err(|e| e.to_string())?;
    let mut tree = TagTree::new();
    let mut page = document.start_page_with(page_settings()?);
    let mut surface = page.surface();

    let header = surface.start_tagged(ContentTag::Artifact(Artifact::with_kind(
        ArtifactType::Header,
    )));
    text(
        &mut surface,
        &font,
        56.0,
        30.0,
        8.0,
        "Example Seller GmbH – internal",
    );
    surface.end_tagged();
    let _ = header;

    let mut heading = TagGroup::new(Tag::Hn(
        NonZeroU16::MIN,
        Some("Quarterly report".to_owned()),
    ));
    heading.push(tagged_text(
        &mut surface,
        &font,
        (56.0, 80.0),
        22.0,
        "Quarterly report",
    ));
    tree.push(heading);

    let mut paragraph = TagGroup::new(Tag::P);
    paragraph.push(tagged_text(
        &mut surface,
        &font,
        (56.0, 110.0),
        10.0,
        "Revenue grew in all regions. The table lists the figures.",
    ));
    tree.push(paragraph);

    let mut table = TagGroup::new(Tag::Table);
    let cells = [
        ["Region", "Revenue"],
        ["North", "1.2 M"],
        ["South", "0.9 M"],
    ];
    for (row_index, row) in cells.iter().enumerate() {
        let mut tr = TagGroup::new(Tag::TR);
        for (column, cell) in row.iter().enumerate() {
            let position = (
                56.0 + column as f32 * 200.0,
                140.0 + row_index as f32 * 18.0,
            );
            let id = tagged_text(&mut surface, &font, position, 10.0, cell);
            let mut group = if row_index == 0 {
                TagGroup::new(Tag::TH(TableHeaderScope::Column))
            } else {
                TagGroup::new(Tag::TD)
            };
            group.push(id);
            tr.push(group);
        }
        table.push(tr);
    }
    tree.push(table);

    let mut figure = TagGroup::new(Tag::Figure(Some(
        "Company logo: teal rectangle with a circle and a triangle".to_owned(),
    )));
    let figure_id = surface.start_tagged(ContentTag::Other);
    surface.push_transform(&krilla::geom::Transform::from_translate(56.0, 220.0));
    surface.draw_svg(
        &logo,
        Size::from_wh(120.0, 40.0).ok_or("size")?,
        SvgSettings::default(),
    );
    surface.pop();
    surface.end_tagged();
    figure.push(figure_id);
    tree.push(figure);

    let footer = surface.start_tagged(ContentTag::Artifact(Artifact::with_kind(
        ArtifactType::Footer,
    )));
    text(&mut surface, &font, 56.0, 812.0, 8.0, "Page 1 of 1");
    surface.end_tagged();
    let _ = footer;

    surface.finish();
    page.finish();
    document.set_tag_tree(tree);
    document.finish().map_err(|e| format!("{e:?}"))
}

/// Plain text document with `pages` A4 pages of 45 lines each.
pub fn text_document(pages: usize) -> Result<Vec<u8>, String> {
    let mut document = Document::new();
    let font = font()?;
    for page_number in 1..=pages {
        let mut page = document.start_page_with(page_settings()?);
        let mut surface = page.surface();
        text(
            &mut surface,
            &font,
            56.0,
            50.0,
            14.0,
            &format!("Ledger page {page_number}"),
        );
        for line in 0..45 {
            let y = 80.0 + line as f32 * 16.0;
            let content = format!(
                "{:05} Booking {}-{:03} Example customer reference {:>10},{:02} EUR",
                page_number * 45 + line,
                page_number,
                line,
                (page_number * 37 + line * 11) % 100_000,
                line % 100
            );
            text(&mut surface, &font, 56.0, y, 9.0, &content);
        }
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|e| format!("{e:?}"))
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Factur-X invoice generated inside WebAssembly.
    #[wasm_bindgen(js_name = facturxInvoice)]
    pub fn facturx_invoice() -> Result<Vec<u8>, String> {
        super::facturx_invoice()
    }

    /// Plain text document generated inside WebAssembly.
    #[wasm_bindgen(js_name = textDocument)]
    pub fn text_document(pages: usize) -> Result<Vec<u8>, String> {
        super::text_document(pages)
    }
}
