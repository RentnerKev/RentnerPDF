#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Output tests of the structure, navigation, forms, files and metadata of a document.

use super::*;
use crate::geometry::{Point, Rect};
use crate::pdf::action::{Action, LinkAction};
use crate::pdf::annotation::{Annotation, LinkAnnotation, Target};
use crate::pdf::configure::{Archival, ConfigurationBuilder};
use crate::pdf::destination::{Destination, NamedDestination, XyzDestination};
use crate::pdf::embed::{AssociationKind, EmbeddedFile, MimeType};
use crate::pdf::metadata::Metadata;
use crate::pdf::outline::{Outline, OutlineNode};
use crate::pdf::syntax::Pdf;
use crate::pdf::tagging::{ContentTag, Node, Tag, TagGroup, TagId, TagTree};
use crate::pdf::{Error, Fill, rgb};

fn settings() -> SerializeSettings {
    SerializeSettings {
        compress_content_streams: false,
        xmp_metadata: false,
        enable_tagging: true,
        ..SerializeSettings::default()
    }
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

fn tagged_document(
    tree: impl FnOnce(crate::pdf::tagging::Identifier) -> TagTree,
) -> Result<Vec<u8>> {
    let mut document = Document::new_with(settings());
    let id = {
        let mut page = document.start_page_with(PageSettings::from_wh(100.0, 80.0).unwrap());
        let mut surface = page.surface();
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(1, 2, 3).into(),
            ..Fill::default()
        }));
        let id = surface.start_tagged(ContentTag::Other);
        surface.draw_rect(Rect::new(1.0, 2.0, 30.0, 40.0));
        surface.end_tagged();
        surface.finish();
        id
    };
    document.set_tag_tree(tree(id));
    document.set_metadata(Metadata::new().title("T".into()).language("en".into()));
    document.finish()
}

#[test]
fn a_tag_tree_becomes_a_structure_tree() {
    let bytes = tagged_document(|id| {
        let mut tree = TagTree::new();
        tree.push(Node::Group(TagGroup::with_children(
            Tag::P,
            vec![Node::Leaf(id)],
        )));
        tree
    })
    .unwrap();
    Pdf::new(bytes.clone()).unwrap();
    assert!(contains(&bytes, "/Type/StructTreeRoot"));
    assert!(contains(&bytes, "/S/P"));
    assert!(contains(&bytes, "/MarkInfo<</Marked true"));
    assert!(contains(&bytes, "/StructParents 0"));
    assert!(contains(&bytes, "/MCID 0"));
    assert!(contains(&bytes, "/ParentTree"));
}

#[test]
fn duplicate_tag_ids_are_reported() {
    let result = tagged_document(|id| {
        let mut tree = TagTree::new();
        let cell = |id: &str| {
            Node::Group(TagGroup::new(
                Tag::TD.with_id(Some(TagId::from(id.as_bytes().to_vec()))),
            ))
        };
        tree.push(cell("a"));
        tree.push(cell("a"));
        tree.push(Node::Leaf(id));
        tree
    });
    assert!(matches!(result, Err(Error::DuplicateTagId(..))));
}

#[test]
fn navigation_is_written() {
    let mut document = Document::new_with(settings());
    let destination = XyzDestination::new(0, Point::new(10.0, 20.0));
    assert!(
        document
            .register_named_destination(NamedDestination::new("intro".into(), destination.clone()))
            .is_some()
    );
    {
        let mut page = document.start_page_with(PageSettings::from_wh(100.0, 80.0).unwrap());
        page.add_annotation(Annotation::new_link(
            LinkAnnotation::new(
                Rect::new(5.0, 5.0, 20.0, 20.0),
                Target::Action(Action::Link(LinkAction::new("https://example.com/".into()))),
            ),
            None,
        ));
        page.add_annotation(Annotation::new_link(
            LinkAnnotation::new(
                Rect::new(25.0, 5.0, 40.0, 20.0),
                Target::Destination(Destination::Xyz(destination.clone())),
            ),
            None,
        ));
    }
    let mut outline = Outline::new();
    let mut chapter = OutlineNode::new("Chapter".into(), destination.clone()).with_open(true);
    chapter.push_child(OutlineNode::new("Section".into(), destination));
    outline.push_child(chapter);
    document.set_outline(outline);
    let bytes = document.finish().unwrap();
    Pdf::new(bytes.clone()).unwrap();
    assert!(contains(&bytes, "/Subtype/Link"));
    assert!(contains(&bytes, "/URI(https://example.com/)"));
    assert!(contains(&bytes, "/Type/Outlines"));
    assert!(contains(&bytes, "/Title(Chapter)"));
    assert!(contains(&bytes, "/Dests"));
    assert!(contains(&bytes, "(intro)"));
}

#[test]
fn a_conflicting_named_destination_is_rejected() {
    let mut document = Document::new_with(settings());
    let at = |x| XyzDestination::new(0, Point::new(x, 0.0));
    assert!(
        document
            .register_named_destination(NamedDestination::new("a".into(), at(1.0)))
            .is_some()
    );
    assert!(
        document
            .register_named_destination(NamedDestination::new("a".into(), at(1.0)))
            .is_some()
    );
    assert!(
        document
            .register_named_destination(NamedDestination::new("a".into(), at(2.0)))
            .is_none()
    );
}

#[test]
fn an_embedded_file_is_associated() {
    let mut document = Document::new_with(settings());
    document.start_page();
    let file = EmbeddedFile {
        path: "data.xml".into(),
        mime_type: MimeType::new("application/xml"),
        description: Some("Data".into()),
        association_kind: AssociationKind::Data,
        data: b"<a/>".to_vec().into(),
        modification_date: None,
        compress: Some(false),
        location: None,
    };
    assert!(document.embed_file(file).is_some());
    let bytes = document.finish().unwrap();
    Pdf::new(bytes.clone()).unwrap();
    assert!(contains(&bytes, "/Type/Filespec"));
    assert!(contains(&bytes, "/EmbeddedFiles"));
}

#[test]
fn metadata_fills_the_info_dictionary_and_the_xmp_packet() {
    let mut document = Document::new_with(SerializeSettings {
        xmp_metadata: true,
        ..settings()
    });
    document.start_page();
    document.set_metadata(
        Metadata::new()
            .title("A title".into())
            .language("de-DE".into())
            .authors(vec!["Author".into()]),
    );
    let bytes = document.finish().unwrap();
    Pdf::new(bytes.clone()).unwrap();
    assert!(contains(&bytes, "/Title(A title)"));
    assert!(contains(&bytes, "/Lang(de-DE)"));
    assert!(contains(&bytes, "<x:xmpmeta"));
    assert!(contains(&bytes, "<dc:title>"));
    assert!(contains(&bytes, "xmpMM:InstanceID"));
}

#[test]
fn a_validator_adds_its_identification() {
    let configuration = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A2_B)
        .finish()
        .unwrap();
    let mut document = Document::new_with(SerializeSettings {
        configuration,
        ..settings()
    });
    document.start_page();
    document.set_metadata(
        Metadata::new()
            .title("T".into())
            .creation_date(crate::pdf::metadata::DateTime::new(2024)),
    );
    let bytes = document.finish().unwrap();
    assert!(contains(&bytes, "<pdfaid:part>2</pdfaid:part>"));
    assert!(contains(
        &bytes,
        "<pdfaid:conformance>B</pdfaid:conformance>"
    ));
    assert!(contains(&bytes, "/OutputIntents"));
}
