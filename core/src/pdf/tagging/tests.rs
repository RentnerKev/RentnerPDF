//! Output tests of tags, their attributes and marked content in every PDF version.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::num::{NonZeroU16, NonZeroU32};

use super::*;
use crate::geometry::Rect;
use crate::pdf::action::LinkAction;
use crate::pdf::annotation::{Annotation, LinkAnnotation, Target};
use crate::pdf::configure::{Accessibility, ConfigurationBuilder, ValidationReport};
use crate::pdf::document::Document;
use crate::pdf::metadata::Metadata;
use crate::pdf::page::PageSettings;
use crate::pdf::serialize::SerializeSettings;
use crate::pdf::surface::Location;

const VERSIONS: [PdfVersion; 5] = [
    PdfVersion::Pdf14,
    PdfVersion::Pdf15,
    PdfVersion::Pdf16,
    PdfVersion::Pdf17,
    PdfVersion::Pdf20,
];

fn settings(version: PdfVersion) -> SerializeSettings {
    SerializeSettings {
        compress_content_streams: false,
        xmp_metadata: false,
        configuration: ConfigurationBuilder::new()
            .with_version(version)
            .finish()
            .unwrap(),
        ..SerializeSettings::default()
    }
}

/// A page with marked content for each of `tags`.
fn add_page(document: &mut Document, tags: &[ContentTag<'_>]) -> Vec<Identifier> {
    let mut page = document.start_page_with(PageSettings::from_wh(100.0, 80.0).unwrap());
    let mut surface = page.surface();
    tags.iter()
        .map(|tag| {
            let identifier = surface.start_tagged(*tag);
            surface.draw_rect(Rect::new(1.0, 2.0, 30.0, 40.0));
            surface.end_tagged();
            identifier
        })
        .collect()
}

fn written(document: Document) -> String {
    String::from_utf8_lossy(&document.finish().unwrap()).into_owned()
}

/// A document whose only content is in the group `group`.
fn with_group(version: PdfVersion, mut group: TagGroup) -> String {
    let mut document = Document::new_with(settings(version));
    let identifiers = add_page(&mut document, &[ContentTag::Other]);
    group.push(identifiers[0]);
    document.set_tag_tree(TagTree::from(vec![Node::Group(group)]));
    written(document)
}

/// The structure element with the role `role`, up to the end of its object.
fn element<'a>(pdf: &'a str, role: &str) -> &'a str {
    let start = pdf
        .find(&format!("/S/{role}/"))
        .unwrap_or_else(|| panic!("no {role} in {pdf}"));
    let rest = &pdf[start..];
    &rest[..rest.find("endobj").unwrap()]
}

fn contains_all(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no `{part}` in {text}");
    }
}

fn contains_none(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(!text.contains(part), "`{part}` in {text}");
    }
}

#[test]
fn every_kind_of_tag_has_its_role() {
    let level = |level| NonZeroU16::new(level).unwrap();
    let text = || Some("Text".to_owned());
    // The tags with their roles; `*` marks the ones that have the namespace of PDF 2.0.
    let kinds: [(TagKind, &str); 41] = [
        (Tag::Part.into(), "Part*"),
        (Tag::Article.into(), "Art"),
        (Tag::Section.into(), "Sect*"),
        (Tag::Div.into(), "Div*"),
        (Tag::BlockQuote.into(), "BlockQuote"),
        (Tag::Caption.into(), "Caption*"),
        (Tag::TOC.into(), "TOC"),
        (Tag::TOCI.into(), "TOCI"),
        (Tag::Index.into(), "Index"),
        (Tag::P.into(), "P*"),
        (Tag::Hn(level(1), text()).into(), "H1*"),
        (Tag::Hn(level(6), text()).into(), "H6*"),
        (Tag::Hn(level(9), text()).into(), "H9*"),
        (Tag::L(ListNumbering::Disc).into(), "L*"),
        (Tag::LI.into(), "LI*"),
        (Tag::Lbl.into(), "Lbl*"),
        (Tag::LBody.into(), "LBody*"),
        (Tag::Table.into(), "Table*"),
        (Tag::TR.into(), "TR*"),
        (Tag::TH(TableHeaderScope::Both).into(), "TH*"),
        (Tag::TD.into(), "TD*"),
        (Tag::THead.into(), "THead*"),
        (Tag::TBody.into(), "TBody*"),
        (Tag::TFoot.into(), "TFoot*"),
        (Tag::Span.into(), "Span*"),
        (Tag::InlineQuote.into(), "Quote"),
        (Tag::Note.into(), "Note"),
        (Tag::Reference.into(), "Reference"),
        (Tag::BibEntry.into(), "BibEntry"),
        (Tag::Code.into(), "Code"),
        (Tag::Link.into(), "Link*"),
        (Tag::Annot.into(), "Annot*"),
        (Tag::Figure(text()).into(), "Figure*"),
        (Tag::Formula(text()).into(), "Formula*"),
        (Tag::Form.into(), "Form*"),
        (Tag::NonStruct.into(), "NonStruct*"),
        (Tag::Datetime.into(), "Datetime*"),
        (Tag::Terms.into(), "Terms*"),
        (Tag::Title.into(), "Title*"),
        (Tag::Strong.into(), "Strong*"),
        (Tag::Em.into(), "Em*"),
    ];
    for (tag, role) in kinds {
        for version in VERSIONS {
            let pdf = with_group(version, TagGroup::new(tag.clone()));
            let name = role.trim_end_matches('*');
            let is_new = matches!(name, "THead" | "TBody" | "TFoot" | "Annot");
            if version == PdfVersion::Pdf14 && is_new {
                // Newer roles are paragraphs in versions without them.
                contains_none(&pdf, &[&format!("/S/{name}/")]);
                element(&pdf, "P");
                continue;
            }
            let written = element(&pdf, name);
            let has_namespace = version == PdfVersion::Pdf20 && role.ends_with('*');
            assert_eq!(written.contains("/NS "), has_namespace, "{role}: {written}");
            // Roles that older versions do not know are mapped to ones they know.
            if version < PdfVersion::Pdf20 {
                let mapped = ["/Datetime/Span", "/Terms/Part", "/Title/P", "/Em/Span"];
                contains_all(&pdf, &mapped);
                assert_eq!(pdf.contains("/H9/P"), name == "H9");
            }
        }
    }
}

#[test]
fn attributes_are_written_in_the_versions_that_have_them() {
    let id = |id: &str| TagId::from(id.bytes());
    let span = NonZeroU32::new;
    let header = Tag::TH(TableHeaderScope::Column)
        .with_id(Some(id("h")))
        .with_row_span(span(2))
        .with_width(Some(12.5));
    let mut cell = Tag::TD.with_headers(Some([id("h")])).with_col_span(span(3));
    cell.set_lang(Some("de".into()));
    let bbox = BBox::new(0, Rect::new(10.0, 20.0, 60.0, 70.0));
    let table = Tag::Table
        .with_bbox(Some(bbox))
        .with_alt_text(Some("Alt".into()))
        .with_expanded(Some("Expanded".into()))
        .with_actual_text(Some("Actual".into()));
    let mut tag = TagKind::from(table);
    let details = tag.as_any_mut().details.get_or_insert_default();
    details.summary = Some("Summary".into());
    details.height = Some(33.0);
    let rows = vec![
        Node::Group(TagGroup::new(header)),
        Node::Group(TagGroup::new(cell)),
    ];
    let row = TagGroup::with_children(Tag::TR, rows);
    for version in VERSIONS {
        let group = TagGroup::with_children(tag.clone(), vec![Node::Group(row.clone())]);
        let pdf = with_group(version, group);
        let table = element(&pdf, "Table");
        contains_all(
            table,
            &[
                "/Alt(Alt)",
                "/ActualText(Actual)",
                "/O/Layout",
                "/Height 33",
            ],
        );
        // The box is measured from the lower edge of the page.
        contains_all(table, &["/BBox[10 10 60 60]"]);
        assert_eq!(table.contains("/E(Expanded)"), version >= PdfVersion::Pdf15);
        let has_summary = table.contains("/Summary(Summary)");
        assert_eq!(has_summary, version >= PdfVersion::Pdf17, "{table}");
        let header = element(&pdf, "TH");
        contains_all(header, &["/ID(Uh)", "/RowSpan 2", "/Width 12.5"]);
        assert_eq!(
            header.contains("/Scope/Column"),
            version >= PdfVersion::Pdf15
        );
        let cell = element(&pdf, "TD");
        contains_all(cell, &["/ColSpan 3", "/Lang(de)"]);
        assert_eq!(
            cell.contains("/Headers[(Uh)]"),
            version >= PdfVersion::Pdf15
        );
        contains_all(&pdf, &["/IDTree", "(Uh)"]);
    }
    for (numbering, name) in [
        (ListNumbering::None, "None"),
        (ListNumbering::Disc, "Disc"),
        (ListNumbering::Circle, "Circle"),
        (ListNumbering::Square, "Square"),
        (ListNumbering::Decimal, "Decimal"),
        (ListNumbering::LowerRoman, "LowerRoman"),
        (ListNumbering::UpperRoman, "UpperRoman"),
        (ListNumbering::LowerAlpha, "LowerAlpha"),
        (ListNumbering::UpperAlpha, "UpperAlpha"),
    ] {
        let pdf = with_group(PdfVersion::Pdf17, TagGroup::new(Tag::L(numbering)));
        contains_all(element(&pdf, "L"), &[&format!("/ListNumbering/{name}")]);
    }
    for (scope, name) in [
        (TableHeaderScope::Row, "Row"),
        (TableHeaderScope::Both, "Both"),
    ] {
        let pdf = with_group(PdfVersion::Pdf17, TagGroup::new(Tag::TH(scope)));
        contains_all(element(&pdf, "TH"), &[&format!("/Scope/{name}")]);
    }
}

#[test]
fn attributes_can_be_read_back() {
    let location = Location::new(7);
    let id = TagId::from(*b"cell");
    assert_eq!(id.as_bytes(), b"Ucell");
    let span = NonZeroU32::new(4);
    let cell = Tag::TH(TableHeaderScope::Row)
        .with_id(Some(id.clone()))
        .with_lang(Some("fr".into()))
        .with_alt_text(Some("alt".into()))
        .with_expanded(Some("expanded".into()))
        .with_actual_text(Some("actual".into()))
        .with_location(location)
        .with_headers(Some([id.clone()]))
        .with_row_span(span)
        .with_col_span(span)
        .with_width(Some(2.0));
    assert_eq!(cell.scope(), TableHeaderScope::Row);
    assert_eq!((cell.row_span(), cell.col_span()), (span, span));
    assert_eq!((cell.width(), cell.height()), (Some(2.0), None));
    assert_eq!(cell.headers(), Some(&[id.clone()][..]));
    let kind = TagKind::from(cell);
    assert_eq!(kind.id(), Some(&id));
    assert_eq!((kind.lang(), kind.alt_text()), (Some("fr"), Some("alt")));
    assert_eq!(kind.expanded(), Some("expanded"));
    assert_eq!(kind.actual_text(), Some("actual"));
    assert_eq!(kind.location(), location);
    assert_eq!(kind.headers(), Some(&[id][..]));
    assert_eq!((kind.row_span(), kind.col_span()), (span, span));
    assert_eq!((kind.width(), kind.height()), (Some(2.0), None));
    assert_eq!(kind.scope(), Some(TableHeaderScope::Row));
    assert_eq!(
        (kind.summary(), kind.bbox(), kind.level()),
        (None, None, None)
    );

    let heading = Tag::Hn(NonZeroU16::new(2).unwrap(), Some("Title".into()));
    assert_eq!((heading.level().get(), heading.title()), (2, Some("Title")));
    let kind = TagKind::from(heading);
    assert_eq!(
        (kind.level(), kind.title()),
        (NonZeroU16::new(2), Some("Title"))
    );

    let list = Tag::L(ListNumbering::Square);
    assert_eq!(list.numbering(), ListNumbering::Square);
    assert_eq!(TagKind::from(list).numbering(), Some(ListNumbering::Square));
    let bbox = BBox::new(1, Rect::new(0.0, 1.0, 2.0, 3.0));
    let figure = Tag::Figure(None).with_bbox(Some(bbox));
    assert_eq!(figure.bbox(), Some(bbox));
    assert_eq!(TagKind::from(figure).bbox(), Some(bbox));
}

#[test]
fn artifacts_say_what_they_are_as_far_as_the_version_allows() {
    let bbox = Some(Rect::new(10.0, 20.0, 60.0, 70.0));
    // The type and subtype, and the first version that has the subtype.
    for (kind, name, subtype, since) in [
        (
            ArtifactType::Header,
            "Pagination",
            "Header",
            PdfVersion::Pdf17,
        ),
        (
            ArtifactType::Footer,
            "Pagination",
            "Footer",
            PdfVersion::Pdf17,
        ),
        (
            ArtifactType::Watermark,
            "Pagination",
            "Watermark",
            PdfVersion::Pdf17,
        ),
        (
            ArtifactType::PageNumber,
            "Pagination",
            "PageNum",
            PdfVersion::Pdf20,
        ),
        (
            ArtifactType::LineNumber,
            "Pagination",
            "LineNum",
            PdfVersion::Pdf20,
        ),
        (
            ArtifactType::Redaction,
            "Pagination",
            "Redaction",
            PdfVersion::Pdf20,
        ),
        (
            ArtifactType::Bates,
            "Pagination",
            "Bates",
            PdfVersion::Pdf20,
        ),
        (
            ArtifactType::PaginationOther,
            "Pagination",
            "",
            PdfVersion::Pdf14,
        ),
        (ArtifactType::Layout, "Layout", "", PdfVersion::Pdf14),
        (ArtifactType::Page, "Page", "", PdfVersion::Pdf14),
        (
            ArtifactType::Background,
            "Background",
            "",
            PdfVersion::Pdf14,
        ),
        (ArtifactType::Other, "", "", PdfVersion::Pdf14),
    ] {
        for version in VERSIONS {
            let mut document = Document::new_with(settings(version));
            let tag = ContentTag::Artifact(Artifact::new(kind, bbox));
            let identifiers = add_page(&mut document, &[tag]);
            assert_eq!(identifiers, [Identifier::dummy()]);
            document.set_tag_tree(TagTree::from(vec![Node::Leaf(identifiers[0])]));
            let pdf = written(document);
            let start = pdf.find("/Artifact").unwrap();
            let end = start + pdf[start..].find("BDC").unwrap();
            let artifact = &pdf[start..end];
            contains_all(artifact, &["/BBox[10 10 60 60]"]);
            let is_new = kind == ArtifactType::Background && version < PdfVersion::Pdf17;
            if name.is_empty() || is_new {
                contains_none(artifact, &["/Type"]);
            } else {
                contains_all(artifact, &[&format!("/Type/{name}")]);
            }
            if subtype.is_empty() || version < since {
                contains_none(artifact, &["/Subtype"]);
            } else {
                contains_all(artifact, &[&format!("/Subtype/{subtype}")]);
            }
            for (edge, at) in [
                (ArtifactType::Header, "Top"),
                (ArtifactType::Footer, "Bottom"),
            ] {
                let attached = artifact.contains(&format!("/Attached[/{at}]"));
                assert_eq!(attached, kind == edge && version >= PdfVersion::Pdf17);
            }
        }
    }
    // Without anything to say an artifact has no properties.
    let mut document = Document::new_with(settings(PdfVersion::Pdf17));
    add_page(
        &mut document,
        &[ContentTag::Artifact(Artifact::with_kind(
            ArtifactType::Other,
        ))],
    );
    contains_all(&written(document), &["/Artifact BMC"]);
    // PDF 1.7 needs the box of a background.
    let mut document = Document::new_with(settings(PdfVersion::Pdf17));
    let background = Artifact::with_kind(ArtifactType::Background);
    add_page(&mut document, &[ContentTag::Artifact(background)]);
    assert!(matches!(document.finish(), Err(Error::Usage(_))));
}

#[test]
fn spans_keep_their_texts() {
    let span = SpanTag::empty()
        .with_lang(Some("de"))
        .with_alt_text(Some("alt"))
        .with_expanded(Some("expanded"))
        .with_actual_text(Some("actual"));
    for version in VERSIONS {
        let mut document = Document::new_with(settings(version));
        let identifiers = add_page(&mut document, &[ContentTag::Span(span)]);
        document.set_tag_tree(
            TagTree::from(vec![Node::Leaf(identifiers[0])]).with_lang(Some("de".into())),
        );
        let pdf = written(document);
        let start = pdf.find("/Span").unwrap();
        let properties = &pdf[start..start + pdf[start..].find("BDC").unwrap()];
        contains_all(properties, &["/MCID 0", "/Lang(de)", "/E(expanded)"]);
        for text in ["/Alt(alt)", "/ActualText(actual)"] {
            assert_eq!(properties.contains(text), version >= PdfVersion::Pdf15);
        }
        contains_all(element(&pdf, "Document"), &["/Lang(de)", "/K"]);
    }
}

#[test]
fn elements_can_span_pages_and_hold_annotations() {
    let mut document = Document::new_with(settings(PdfVersion::Pdf17));
    let mut children = add_page(&mut document, &[ContentTag::Other, ContentTag::Other]);
    children.extend(add_page(&mut document, &[ContentTag::Other]));
    {
        let mut page = document.start_page_with(PageSettings::from_wh(100.0, 80.0).unwrap());
        let target = Target::Uri(LinkAction::from_shared_uri("https://example.com/".into()));
        let link = LinkAnnotation::new(Rect::new(5.0, 5.0, 20.0, 20.0), target);
        let annotation = Annotation::new_link(link, Some("Link".into()));
        children.push(page.add_tagged_annotation(annotation));
    }
    let children = children.into_iter().map(Node::Leaf).collect();
    let group = TagGroup::with_children(Tag::Link, children);
    document.set_tag_tree(TagTree::from(vec![Node::Group(group)]));
    let pdf = written(document);
    // Content of the first page is named by its id, the rest with its page.
    contains_all(
        element(&pdf, "Link"),
        &["/K[0 1<</Type/MCR", "/MCID 0/Pg", "/Type/OBJR", "/Obj"],
    );
    contains_all(
        &pdf,
        &[
            "/StructParent 2",
            "/StructParents 1",
            "/ParentTreeNextKey 3",
        ],
    );
}

#[test]
fn notes_are_numbered_unless_they_have_an_id() {
    let notes = [
        Tag::Note,
        Tag::Note.with_id(Some(TagId::from(*b"mine"))),
        Tag::Note,
    ];
    let notes = notes.map(|note| Node::Group(TagGroup::new(note))).to_vec();
    let pdf = with_group(PdfVersion::Pdf17, TagGroup::with_children(Tag::Div, notes));
    contains_all(&pdf, &["/ID(Note 1)", "/ID(Umine)", "/ID(Note 2)"]);
}

#[test]
fn trees_that_do_not_fit_the_content_are_refused() {
    let page = |page_index, mcid| Identifier::new(IdentifierType::Page { page_index, mcid });
    let annotation = |page_index| {
        Identifier::new(IdentifierType::Annotation {
            page_index,
            annotation_index: 0,
        })
    };
    let xobject = |page_index| {
        Identifier::new(IdentifierType::XObject {
            page_index,
            tag: 5,
            mcid: 0,
        })
    };
    let group = |identifiers: &[Identifier]| {
        let children = identifiers.iter().copied().map(Node::Leaf).collect();
        vec![Node::Group(TagGroup::with_children(Tag::P, children))]
    };
    let own = page(0, 0);
    for (nodes, message) in [
        (vec![], "does not appear in the tag tree"),
        (group(&[own, own]), "appears twice"),
        (group(&[own, page(1, 0)]), "a page that does not exist"),
        (group(&[own, annotation(1)]), "a page that does not exist"),
        (
            group(&[own, annotation(0)]),
            "an annotation that does not exist",
        ),
        (group(&[own, xobject(1)]), "a page that does not exist"),
        (group(&[own, xobject(0)]), "content that was not drawn"),
    ] {
        let mut document = Document::new_with(settings(PdfVersion::Pdf17));
        assert_eq!(add_page(&mut document, &[ContentTag::Other]), [own]);
        document.set_tag_tree(TagTree::from(nodes));
        let error = document.finish().unwrap_err();
        assert!(
            matches!(error, Error::Usage(text) if text.contains(message)),
            "{error:?}"
        );
    }
    let unknown = TagId::from(*b"unknown");
    let cell = Tag::TD
        .with_headers(Some([unknown.clone()]))
        .with_location(Location::new(3));
    let mut document = Document::new_with(settings(PdfVersion::Pdf17));
    let row = TagGroup::with_children(Tag::TR, vec![Node::Group(TagGroup::new(cell))]);
    document.set_tag_tree(TagTree::from(vec![Node::Group(row)]));
    let expected = Error::UnknownTagId(unknown, Location::new(3));
    assert_eq!(document.finish(), Err(expected));
    let mut document = Document::new_with(settings(PdfVersion::Pdf17));
    let bbox = Some(BBox::new(4, Rect::new(0.0, 0.0, 1.0, 1.0)));
    let figure = Tag::Figure(None).with_bbox(bbox);
    document.set_tag_tree(TagTree::from(vec![Node::Group(TagGroup::new(figure))]));
    assert!(matches!(document.finish(), Err(Error::Usage(_))));
}

#[test]
fn accessibility_needs_titles_and_alternate_texts() {
    let configuration = ConfigurationBuilder::new()
        .with_accessibility_validator(Accessibility::UA1)
        .finish()
        .unwrap();
    let report = |group: TagGroup| -> ValidationReport {
        let mut document = Document::new_with(SerializeSettings {
            configuration,
            ..SerializeSettings::default()
        });
        document.set_metadata(Metadata::new().title("T".into()).language("en".into()));
        document.set_outline(crate::pdf::outline::Outline::new());
        document.set_tag_tree(TagTree::from(vec![Node::Group(group)]));
        document.finish_relaxed().unwrap().1
    };
    let has = |report: &ValidationReport, error: &ValidationError| {
        report.iter().any(|(found, _)| found == error)
    };
    let location = Location::new(9);
    let missing = ValidationError::MissingAltText(location);
    for text in [None, Some(String::new())] {
        let figure = Tag::Figure(text.clone()).with_location(location);
        assert!(has(&report(TagGroup::new(figure)), &missing));
        let formula = Tag::Formula(text.clone()).with_location(location);
        assert!(has(&report(TagGroup::new(formula)), &missing));
        let heading = Tag::Hn(NonZeroU16::MIN, text);
        let missing = ValidationError::MissingHeadingTitle;
        assert!(has(&report(TagGroup::new(heading)), &missing));
    }
    let figure = Tag::Figure(Some("A chart".into())).with_location(location);
    assert!(!has(&report(TagGroup::new(figure)), &missing));
}
