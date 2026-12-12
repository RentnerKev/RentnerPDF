//! Annotations: links and form widgets on a page.

use crate::geometry::Rect;
use crate::geometry::matrix::Bounds;
use crate::pdf::action::{Action, LinkAction};
use crate::pdf::configure::ValidationError;
use crate::pdf::destination::Destination;
use crate::pdf::error::Result;
use crate::pdf::page::page_root_transform;
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::surface::Location;
use crate::pdf::writer::types::{AnnotationFlags, AnnotationType as PdfAnnotationType};
use crate::pdf::writer::{Finish, Name, Ref, TextStr};
use crate::pdf::xobject::XObject;

/// An annotation of a page.
pub struct Annotation {
    pub(crate) annotation_type: AnnotationType,
    pub(crate) alt: Option<String>,
    pub(crate) struct_parent: Option<i32>,
    pub(crate) location: Option<Location>,
    /// The field a widget belongs to.
    pub(crate) widget_parent: Option<Ref>,
}

impl Annotation {
    /// A link annotation. PDF/UA requires the alternate text, which describes the link.
    pub fn new_link(annotation: LinkAnnotation, alt_text: Option<String>) -> Self {
        Self {
            annotation_type: AnnotationType::Link(annotation),
            alt: alt_text,
            struct_parent: None,
            location: None,
            widget_parent: None,
        }
    }

    /// Sets the location, which validation errors report.
    pub fn with_location(mut self, location: Option<Location>) -> Self {
        self.location = location;
        self
    }

    /// Writes the annotation as the object `root`.
    pub(crate) fn serialize(self, ser: &mut Serializer, root: Ref, page_height: f32) -> Result<()> {
        if self.annotation_type.can_have_alt_text()
            && self.alt.as_ref().is_none_or(String::is_empty)
        {
            ser.register_validation_error(ValidationError::MissingAnnotationAltText(self.location));
        }
        let location = self.location;
        let (struct_parent, alt) = (self.struct_parent, self.alt);
        let widget_parent = self.widget_parent;
        match self.annotation_type {
            AnnotationType::Link(link) => {
                link.serialize(ser, root, page_height, location, |annotation| {
                    if let Some(parent) = struct_parent {
                        annotation.struct_parent(parent);
                    }
                    if let Some(alt) = &alt {
                        annotation.contents(TextStr(alt));
                    }
                })
            }
            AnnotationType::Widget(widget) => widget.serialize(
                ser,
                root,
                page_height,
                location,
                widget_parent,
                |annotation| {
                    if let Some(parent) = struct_parent {
                        annotation.struct_parent(parent);
                    }
                    if let Some(alt) = &alt {
                        annotation.contents(TextStr(alt));
                    }
                },
            ),
        }
    }
}

/// The type of an annotation.
pub(crate) enum AnnotationType {
    Link(LinkAnnotation),
    Widget(Box<WidgetAnnotation>),
}

impl AnnotationType {
    fn can_have_alt_text(&self) -> bool {
        // Widgets get their alternate text from the field (`/TU`) or the structure element.
        !matches!(self, Self::Widget(_))
    }
}

impl From<LinkAnnotation> for Annotation {
    fn from(value: LinkAnnotation) -> Self {
        Self::new_link(value, None)
    }
}

impl From<WidgetAnnotation> for Annotation {
    fn from(value: WidgetAnnotation) -> Self {
        Self {
            annotation_type: AnnotationType::Widget(Box::new(value)),
            alt: None,
            struct_parent: None,
            location: None,
            widget_parent: None,
        }
    }
}

/// What a link points to.
#[derive(Clone)]
pub enum Target {
    /// A destination in the document.
    Destination(Destination),
    /// An action, for example opening a URI.
    Action(Action),
}

/// A link annotation: a rectangle that activates a destination or an action.
pub struct LinkAnnotation {
    pub(crate) rect: Rect,
    pub(crate) target: Target,
    share_uri_action: bool,
}

impl LinkAnnotation {
    /// A link that covers the rectangle, in the coordinates of the page surface.
    pub fn new(rect: Rect, target: Target) -> Self {
        Self {
            rect,
            target,
            share_uri_action: false,
        }
    }

    /// Writes the URI action of the link as an object that links with the same URI share.
    /// Only has an effect for [`Action::Link`] targets. Use it when many links open the same
    /// URI, for example the links of a table of contents.
    pub fn with_shared_uri_action(mut self) -> Self {
        self.share_uri_action = true;
        self
    }

    fn serialize(
        self,
        ser: &mut Serializer,
        root: Ref,
        page_height: f32,
        location: Option<Location>,
        finish: impl FnOnce(&mut crate::pdf::writer::writers::Annotation<'_>),
    ) -> Result<()> {
        let uri_action = match &self.target {
            Target::Action(Action::Link(action)) if self.share_uri_action => {
                let action: LinkAction = action.clone();
                Some(ser.register(action))
            }
            _ => None,
        };
        // The annotation is written into a chunk of its own, because destinations and
        // actions need the serializer while it is open.
        let mut chunk = ser.new_chunk();
        let mut annotation = chunk
            .indirect(root)
            .start::<crate::pdf::writer::writers::Annotation>();
        annotation.subtype(PdfAnnotationType::Link);
        if let Some(rect) = Bounds::from_rect(self.rect).map(|bounds| {
            bounds
                .transform(page_root_transform(page_height))
                .pdf_rect()
        }) {
            annotation.rect(rect);
        }
        annotation.border(0.0, 0.0, 0.0, None);

        match &self.target {
            Target::Destination(destination) => {
                destination.serialize(ser, annotation.insert(Name(b"Dest")))?;
            }
            Target::Action(action) => match uri_action {
                Some(action_ref) => {
                    annotation.pair(Name(b"A"), action_ref);
                }
                None => action.serialize(ser, annotation.action(), location)?,
            },
        }
        // The border is invisible, so the print flag is the only difference.
        annotation.flags(AnnotationFlags::PRINT);
        finish(&mut annotation);
        annotation.finish();
        ser.chunk(Section::Annotations).extend(&chunk);
        Ok(())
    }
}

/// The appearance of a widget.
enum WidgetAppearance {
    /// One appearance stream.
    Simple(Box<Stream>),
    /// The appearance of the two states of a check box.
    Dual {
        checked: bool,
        off: Box<Stream>,
        on: Box<Stream>,
    },
}

/// A widget annotation: the visual part of a form field.
pub struct WidgetAnnotation {
    rect: Rect,
    appearance: WidgetAppearance,
    action: Option<Action>,
}

impl WidgetAnnotation {
    pub(crate) fn simple(rect: Rect, appearance: Stream) -> Self {
        Self {
            rect,
            appearance: WidgetAppearance::Simple(Box::new(appearance)),
            action: None,
        }
    }

    pub(crate) fn dual(rect: Rect, checked: bool, off: Stream, on: Stream) -> Self {
        Self {
            rect,
            appearance: WidgetAppearance::Dual {
                checked,
                off: Box::new(off),
                on: Box::new(on),
            },
            action: None,
        }
    }

    /// Sets the action that a mouse press performs.
    pub fn set_action_mouse_press(&mut self, action: Option<Action>) {
        self.action = action;
    }

    /// Sets the action that a mouse press performs.
    pub fn with_action_mouse_press(mut self, action: Option<Action>) -> Self {
        self.set_action_mouse_press(action);
        self
    }

    fn serialize(
        self,
        ser: &mut Serializer,
        root: Ref,
        page_height: f32,
        location: Option<Location>,
        parent: Option<Ref>,
        finish: impl FnOnce(&mut crate::pdf::writer::writers::Annotation<'_>),
    ) -> Result<()> {
        // Appearance streams are form XObjects.
        let appearance = match self.appearance {
            WidgetAppearance::Simple(stream) => {
                Registered::Simple(ser.register(XObject::new(*stream, false, None, None)))
            }
            WidgetAppearance::Dual { checked, off, on } => Registered::Dual {
                checked,
                off: ser.register(XObject::new(*off, false, None, None)),
                on: ser.register(XObject::new(*on, false, None, None)),
            },
        };
        let mut chunk = ser.new_chunk();
        let mut annotation = chunk
            .indirect(root)
            .start::<crate::pdf::writer::writers::Annotation>();
        annotation.subtype(PdfAnnotationType::Widget);
        if let Some(rect) = Bounds::from_rect(self.rect).map(|bounds| {
            bounds
                .transform(page_root_transform(page_height))
                .pdf_rect()
        }) {
            annotation.rect(rect);
        }
        if let Some(action) = &self.action {
            ser.register_validation_error(ValidationError::ContainsAdditionalActions(location));
            action.serialize(
                ser,
                annotation.additional_actions().annot_mouse_press(),
                location,
            )?;
        }
        annotation.flags(AnnotationFlags::PRINT);
        match appearance {
            Registered::Simple(stream) => {
                annotation.appearance().normal().stream(stream);
            }
            Registered::Dual { checked, off, on } => {
                let (off_name, on_name) = (Name(b"Off"), Name(b"Yes"));
                annotation.appearance_state(if checked { on_name } else { off_name });
                let mut appearance = annotation.appearance();
                appearance
                    .normal()
                    .streams()
                    .pair(off_name, off)
                    .pair(on_name, on);
            }
        }
        if let Some(parent) = parent {
            annotation.parent(parent);
        } else {
            ser.report_misuse("a widget annotation was not added with add_widget_annotation");
        }
        finish(&mut annotation);
        annotation.finish();
        ser.chunk(Section::Annotations).extend(&chunk);
        Ok(())
    }
}

/// The references of the appearance streams of a widget.
enum Registered {
    Simple(Ref),
    Dual { checked: bool, off: Ref, on: Ref },
}
