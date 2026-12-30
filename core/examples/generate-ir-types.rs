//! Writes `web/src/ir/ir.generated.ts` from the Rust IR types (D-06).
//!
//! Run from the repository root with `bun run ir:generate`. The order is
//! fixed, so the output is deterministic and CI can check it for drift.

use std::path::Path;

use rentnerpdf::ir::{
    AlignItems, AlignSelf, Attachment, Bookmark, BorderStyle, BreakBetween, BreakInside, CellNode,
    ChannelRange, CustomPageSize, DataChannel, Dir, Display, Document, FacturX, FacturXLevel,
    FlexDirection, FlexWrap, FontStretch, FontStyle, FontSynthesis, HeaderScope, Hyphenation,
    Hyphens, IR_VERSION, ImageNode, InlineRun, JustifyContent, Letterhead, LineHeight,
    ListStylePosition, MarkerField, MarkerSelect, MarkerSet, Meta, NamedPageSize, Node, NoteNode,
    NumberFormat, ObjectFit, ObjectPosition, Orientation, OverflowWrap, Page, PageNumberField,
    PageNumberFormat, PageNumbering, PageReferenceField, PageScope, PageSize, PageVariant,
    Placeholder, Relationship, RowChild, RowNode, RunningTotals, Standard, Style, StyleLength,
    SvgNode, TableChild, TableColumn, TableNode, TableTotals, TextAlign, TextContent,
    TextDecoration, TextNode, TextPart, TextTransform, TextWrapStyle, TotalPagesField,
    VerticalAlign, ViewNode, WhiteSpace, WordBreak, XmpProperty, XmpSchema, XmpValue,
};
use rentnerpdf::ir::{ButtonAction, Field, FieldOption, FormField, FormRect, LabeledOption};
use rentnerpdf::ir::{InitialLayout, InitialSidebar, InitialView, InitialZoom, ZoomFit};
use rentnerpdf::typescript::Declaration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let declarations = [
        Document::declaration()?,
        Hyphenation::declaration()?,
        InitialView::declaration()?,
        InitialZoom::declaration()?,
        ZoomFit::declaration()?,
        InitialLayout::declaration()?,
        InitialSidebar::declaration()?,
        Meta::declaration()?,
        XmpSchema::declaration()?,
        XmpProperty::declaration()?,
        XmpValue::declaration()?,
        Standard::declaration()?,
        Attachment::declaration()?,
        FormField::declaration()?,
        FormRect::declaration()?,
        Field::declaration()?,
        FieldOption::declaration()?,
        LabeledOption::declaration()?,
        ButtonAction::declaration()?,
        Relationship::declaration()?,
        FacturX::declaration()?,
        FacturXLevel::declaration()?,
        Page::declaration()?,
        PageVariant::declaration()?,
        PageNumbering::declaration()?,
        PageNumberFormat::declaration()?,
        Letterhead::declaration()?,
        PageSize::declaration()?,
        NamedPageSize::declaration()?,
        CustomPageSize::declaration()?,
        Orientation::declaration()?,
        Dir::declaration()?,
        Node::declaration()?,
        ViewNode::declaration()?,
        TextNode::declaration()?,
        TextContent::declaration()?,
        TextPart::declaration()?,
        InlineRun::declaration()?,
        NoteNode::declaration()?,
        Placeholder::declaration()?,
        PageNumberField::declaration()?,
        PageReferenceField::declaration()?,
        TotalPagesField::declaration()?,
        PageScope::declaration()?,
        MarkerField::declaration()?,
        MarkerSelect::declaration()?,
        MarkerSet::declaration()?,
        ImageNode::declaration()?,
        SvgNode::declaration()?,
        Bookmark::declaration()?,
        TableNode::declaration()?,
        TableChild::declaration()?,
        TableColumn::declaration()?,
        NumberFormat::declaration()?,
        RunningTotals::declaration()?,
        RowNode::declaration()?,
        RowChild::declaration()?,
        CellNode::declaration()?,
        HeaderScope::declaration()?,
        TableTotals::declaration()?,
        Style::declaration()?,
        StyleLength::declaration()?,
        LineHeight::declaration()?,
        FontStretch::declaration()?,
        Display::declaration()?,
        FlexDirection::declaration()?,
        FlexWrap::declaration()?,
        AlignItems::declaration()?,
        AlignSelf::declaration()?,
        JustifyContent::declaration()?,
        BorderStyle::declaration()?,
        FontStyle::declaration()?,
        FontSynthesis::declaration()?,
        TextAlign::declaration()?,
        TextDecoration::declaration()?,
        TextTransform::declaration()?,
        Hyphens::declaration()?,
        WhiteSpace::declaration()?,
        WordBreak::declaration()?,
        OverflowWrap::declaration()?,
        TextWrapStyle::declaration()?,
        ListStylePosition::declaration()?,
        BreakBetween::declaration()?,
        BreakInside::declaration()?,
        ObjectFit::declaration()?,
        ObjectPosition::declaration()?,
        VerticalAlign::declaration()?,
    ];
    let mut output = format!(
        "// Generated from core/src/ir.rs by `bun run ir:generate`. Do not edit.\n\
         // IR schema version: {IR_VERSION}.\n",
    );
    for declaration in declarations {
        output.push_str("\nexport ");
        output.push_str(&declaration);
        output.push('\n');
    }
    // The IR references these wire types without exporting their names.
    for declaration in [ChannelRange::declaration()?, DataChannel::declaration()?] {
        output.push('\n');
        for line in declaration.lines() {
            output.push_str(line.trim_end());
            output.push('\n');
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/src/ir/ir.generated.ts");
    std::fs::write(path, output)?;
    Ok(())
}
