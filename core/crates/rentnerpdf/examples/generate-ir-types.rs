//! Writes `web/src/ir/ir.generated.ts` from the Rust IR types (D-06).
//!
//! Run from the repository root with `bun run ir:generate`. The order is
//! fixed, so the output is deterministic and CI can check it for drift.
//! Lists are written as `ReadonlyArray`s.

use std::path::Path;

use rentnerpdf::ir::{
    AlignItems, AlignSelf, Attachment, Bookmark, BorderStyle, BreakBetween, BreakInside, CellNode,
    ChannelRange, CustomPageSize, DataChannel, Dir, Display, Document, FacturX, FacturXLevel,
    FlexDirection, FlexWrap, FontStretch, FontStyle, FontSynthesis, HeaderScope, Hyphenation,
    Hyphens, IR_VERSION, ImageNode, InlineRun, JustifyContent, Letterhead, LineHeight, MarkerField,
    MarkerSelect, MarkerSet, Meta, NamedPageSize, Node, NumberFormat, ObjectFit, ObjectPosition,
    Orientation, OverflowWrap, Page, PageNumberField, PageNumberFormat, PageNumbering,
    PageReferenceField, PageScope, PageSize, PageVariant, Placeholder, Relationship, RowChild,
    RowNode, RunningTotals, Standard, Style, StyleLength, SvgNode, TableChild, TableColumn,
    TableNode, TableTotals, TextAlign, TextContent, TextDecoration, TextNode, TextPart,
    TextTransform, TextWrapStyle, TotalPagesField, VerticalAlign, ViewNode, WhiteSpace, WordBreak,
    XmpProperty, XmpSchema, XmpValue,
};
use rentnerpdf::ir::{FormField, FormRect};
use ts_rs::{Config, TS};

fn main() -> std::io::Result<()> {
    let config = Config::new();
    let declarations = [
        Document::decl(&config),
        Hyphenation::decl(&config),
        Meta::decl(&config),
        XmpSchema::decl(&config),
        XmpProperty::decl(&config),
        XmpValue::decl(&config),
        Standard::decl(&config),
        Attachment::decl(&config),
        FormField::decl(&config),
        FormRect::decl(&config),
        Relationship::decl(&config),
        FacturX::decl(&config),
        FacturXLevel::decl(&config),
        Page::decl(&config),
        PageVariant::decl(&config),
        PageNumbering::decl(&config),
        PageNumberFormat::decl(&config),
        Letterhead::decl(&config),
        PageSize::decl(&config),
        NamedPageSize::decl(&config),
        CustomPageSize::decl(&config),
        Orientation::decl(&config),
        Dir::decl(&config),
        Node::decl(&config),
        ViewNode::decl(&config),
        TextNode::decl(&config),
        TextContent::decl(&config),
        TextPart::decl(&config),
        InlineRun::decl(&config),
        Placeholder::decl(&config),
        PageNumberField::decl(&config),
        PageReferenceField::decl(&config),
        TotalPagesField::decl(&config),
        PageScope::decl(&config),
        MarkerField::decl(&config),
        MarkerSelect::decl(&config),
        MarkerSet::decl(&config),
        ImageNode::decl(&config),
        SvgNode::decl(&config),
        Bookmark::decl(&config),
        TableNode::decl(&config),
        TableChild::decl(&config),
        TableColumn::decl(&config),
        NumberFormat::decl(&config),
        RunningTotals::decl(&config),
        RowNode::decl(&config),
        RowChild::decl(&config),
        CellNode::decl(&config),
        HeaderScope::decl(&config),
        TableTotals::decl(&config),
        Style::decl(&config),
        StyleLength::decl(&config),
        LineHeight::decl(&config),
        FontStretch::decl(&config),
        Display::decl(&config),
        FlexDirection::decl(&config),
        FlexWrap::decl(&config),
        AlignItems::decl(&config),
        AlignSelf::decl(&config),
        JustifyContent::decl(&config),
        BorderStyle::decl(&config),
        FontStyle::decl(&config),
        FontSynthesis::decl(&config),
        TextAlign::decl(&config),
        TextDecoration::decl(&config),
        TextTransform::decl(&config),
        Hyphens::decl(&config),
        WhiteSpace::decl(&config),
        WordBreak::decl(&config),
        OverflowWrap::decl(&config),
        TextWrapStyle::decl(&config),
        BreakBetween::decl(&config),
        BreakInside::decl(&config),
        ObjectFit::decl(&config),
        ObjectPosition::decl(&config),
        VerticalAlign::decl(&config),
    ];
    let mut output = format!(
        "// Generated from core/crates/rentnerpdf/src/ir.rs by `bun run ir:generate`. Do not edit.\n\
         // IR schema version: {IR_VERSION}.\n",
    );
    for declaration in declarations {
        output.push_str("\nexport ");
        output.push_str(&declaration);
        output.push('\n');
    }
    // The IR references these wire types without exporting their names.
    for declaration in [ChannelRange::decl(&config), DataChannel::decl(&config)] {
        output.push('\n');
        for line in declaration.lines() {
            output.push_str(line.trim_end());
            output.push('\n');
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/ir/ir.generated.ts");
    // The engine only reads documents, so callers can reuse readonly lists.
    std::fs::write(path, output.replace("Array<", "ReadonlyArray<"))
}
