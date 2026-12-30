//! Annotations: links, notes and form widgets on a page.

use crate::geometry::Rect;
use crate::geometry::matrix::Bounds;
use crate::pdf::action::LinkAction;
use crate::pdf::configure::ValidationError;
use crate::pdf::destination::Destination;
use crate::pdf::error::Result;
use crate::pdf::form::OFF;
use crate::pdf::metadata::{DateTime, pdf_date};
use crate::pdf::page::page_root_transform;
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::surface::Location;
use crate::pdf::writer::types::{ActionType, AnnotationFlags, AnnotationType as PdfAnnotationType};
use crate::pdf::writer::{Finish, Name, Ref, Str, TextStr};
use crate::pdf::xobject::XObject;

/// The flag of a submit action that sends the values as `application/x-www-form-urlencoded`.
const EXPORT_FORMAT: i32 = 1 << 2;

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

    fn without_alt(annotation_type: AnnotationType) -> Self {
        Self {
            annotation_type,
            alt: None,
            struct_parent: None,
            location: None,
            widget_parent: None,
        }
    }

    /// Writes the annotation as the object `root`.
    pub(crate) fn serialize(self, ser: &mut Serializer, root: Ref, page_height: f32) -> Result<()> {
        if self.annotation_type.can_have_alt_text()
            && self.alt.as_ref().is_none_or(String::is_empty)
        {
            ser.register_validation_error(ValidationError::MissingAnnotationAltText(self.location));
        }
        let (struct_parent, alt) = (self.struct_parent, self.alt);
        let finish = |annotation: &mut crate::pdf::writer::writers::Annotation<'_>| {
            if let Some(parent) = struct_parent {
                annotation.struct_parent(parent);
            }
            if let Some(alt) = &alt {
                annotation.contents(TextStr(alt));
            }
        };
        match self.annotation_type {
            AnnotationType::Link(link) => link.serialize(ser, root, page_height, finish),
            AnnotationType::Note(note) => {
                note.serialize(ser, root, page_height, finish);
                Ok(())
            }
            AnnotationType::Widget(widget) => {
                widget.serialize(ser, root, page_height, self.widget_parent, finish)
            }
        }
    }
}

/// The type of an annotation.
pub(crate) enum AnnotationType {
    Link(LinkAnnotation),
    Note(Box<NoteAnnotation>),
    Widget(Box<WidgetAnnotation>),
}

impl AnnotationType {
    fn can_have_alt_text(&self) -> bool {
        // Widgets get their alternate text from the field (`/TU`) or the structure element.
        // A note is text.
        matches!(self, Self::Link(_))
    }
}

impl From<LinkAnnotation> for Annotation {
    fn from(value: LinkAnnotation) -> Self {
        Self::new_link(value, None)
    }
}

impl From<WidgetAnnotation> for Annotation {
    fn from(value: WidgetAnnotation) -> Self {
        Self::without_alt(AnnotationType::Widget(Box::new(value)))
    }
}

impl From<NoteAnnotation> for Annotation {
    fn from(value: NoteAnnotation) -> Self {
        Self::without_alt(AnnotationType::Note(Box::new(value)))
    }
}

/// What a link points to.
#[derive(Clone)]
pub enum Target {
    /// A destination in the document.
    Destination(Destination),
    /// An action, for example opening a URI.
    Uri(LinkAction),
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
    /// Only has an effect for [`Target::Uri`] targets. Use it when many links open the same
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
        finish: impl FnOnce(&mut crate::pdf::writer::writers::Annotation<'_>),
    ) -> Result<()> {
        let uri_action = match &self.target {
            Target::Uri(action) if self.share_uri_action => {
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
            Target::Uri(action) => match uri_action {
                Some(action_ref) => {
                    annotation.pair(Name(b"A"), action_ref);
                }
                None => action.write(annotation.action()),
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

/// A comment that readers show as an icon.
pub(crate) struct NoteAnnotation {
    pub(crate) rect: Rect,
    /// The icon.
    pub(crate) appearance: Stream,
    pub(crate) text: String,
    pub(crate) title: Option<String>,
    /// sRGB, for the window with the text.
    pub(crate) color: [f32; 3],
    pub(crate) date: Option<DateTime>,
}

impl NoteAnnotation {
    fn serialize(
        self,
        ser: &mut Serializer,
        root: Ref,
        page_height: f32,
        finish: impl FnOnce(&mut crate::pdf::writer::writers::Annotation<'_>),
    ) {
        let appearance = ser.register(XObject::new(self.appearance, false, None, None));
        let mut chunk = ser.new_chunk();
        let mut annotation = chunk
            .indirect(root)
            .start::<crate::pdf::writer::writers::Annotation>();
        annotation.subtype(PdfAnnotationType::Text);
        if let Some(rect) = Bounds::from_rect(self.rect).map(|bounds| {
            bounds
                .transform(page_root_transform(page_height))
                .pdf_rect()
        }) {
            annotation.rect(rect);
        }
        // PDF/A wants the last two for icons.
        annotation
            .flags(AnnotationFlags::PRINT | AnnotationFlags::NO_ZOOM | AnnotationFlags::NO_ROTATE);
        annotation.icon(Name(b"Comment"));
        annotation.contents(TextStr(
            &self.text.replace("\r\n", "\n").replace('\n', "\r"),
        ));
        if let Some(title) = &self.title {
            annotation.title(TextStr(title));
        }
        annotation.insert(Name(b"C")).array().items(self.color);
        if let Some(date) = self.date {
            annotation.changed(pdf_date(date));
        }
        annotation.appearance().normal().stream(appearance);
        finish(&mut annotation);
        annotation.finish();
        ser.chunk(Section::Annotations).extend(&chunk);
    }
}

/// The appearance of a widget.
enum WidgetAppearance {
    /// One appearance stream.
    Simple(Box<Stream>),
    /// The appearance of the two states of a check box or a radio button.
    Dual {
        checked: bool,
        /// The name of the selected state.
        state: Box<str>,
        off: Box<Stream>,
        on: Box<Stream>,
    },
}

/// What happens when a widget is clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WidgetAction {
    /// The fields get their default values.
    Reset,
    /// The values go to this address, encoded like those of an HTML form.
    Submit(String),
}

/// A widget annotation: the visual part of a form field.
pub struct WidgetAnnotation {
    rect: Rect,
    appearance: WidgetAppearance,
    /// A name of its own, for the choices of a radio group.
    alt_name: Option<String>,
    action: Option<WidgetAction>,
    /// Whether the page shows the background and the border.
    is_bare: bool,
}

impl WidgetAnnotation {
    pub(crate) fn simple(rect: Rect, appearance: Stream) -> Self {
        Self {
            rect,
            appearance: WidgetAppearance::Simple(Box::new(appearance)),
            alt_name: None,
            action: None,
            is_bare: false,
        }
    }

    /// A widget with the appearances of the state `Off` and of the one named `state`.
    pub(crate) fn dual(rect: Rect, checked: bool, state: &str, off: Stream, on: Stream) -> Self {
        Self {
            rect,
            appearance: WidgetAppearance::Dual {
                checked,
                state: state.into(),
                off: Box::new(off),
                on: Box::new(on),
            },
            alt_name: None,
            action: None,
            is_bare: false,
        }
    }

    pub(crate) fn with_alt_name(mut self, alt_name: String) -> Self {
        self.alt_name = Some(alt_name);
        self
    }

    pub(crate) fn with_action(mut self, action: WidgetAction) -> Self {
        self.action = Some(action);
        self
    }

    /// Tells readers that the field has neither a background nor a border.
    pub(crate) fn bare(mut self) -> Self {
        self.is_bare = true;
        self
    }

    fn serialize(
        self,
        ser: &mut Serializer,
        root: Ref,
        page_height: f32,
        parent: Option<Ref>,
        finish: impl FnOnce(&mut crate::pdf::writer::writers::Annotation<'_>),
    ) -> Result<()> {
        // Appearance streams are form XObjects.
        let appearance = match self.appearance {
            WidgetAppearance::Simple(stream) => {
                Registered::Simple(ser.register(XObject::new(*stream, false, None, None)))
            }
            WidgetAppearance::Dual {
                checked,
                state,
                off,
                on,
            } => Registered::Dual {
                checked,
                state,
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
        annotation.flags(AnnotationFlags::PRINT);
        match appearance {
            Registered::Simple(stream) => {
                annotation.appearance().normal().stream(stream);
            }
            Registered::Dual {
                checked,
                state,
                off,
                on,
            } => {
                let (off_name, on_name) = (Name(OFF.as_bytes()), Name(state.as_bytes()));
                annotation.appearance_state(if checked { on_name } else { off_name });
                let mut appearance = annotation.appearance();
                appearance
                    .normal()
                    .streams()
                    .pair(off_name, off)
                    .pair(on_name, on);
            }
        }
        if self.is_bare {
            annotation.insert(Name(b"MK")).dict();
        }
        if let Some(alt_name) = &self.alt_name {
            annotation.alternate_name(TextStr(alt_name));
        }
        match &self.action {
            Some(WidgetAction::Reset) => {
                annotation.action().action_type(ActionType::ResetForm);
            }
            Some(WidgetAction::Submit(url)) => {
                let mut action = annotation.action();
                action
                    .action_type(ActionType::SubmitForm)
                    .submit_flags(EXPORT_FORMAT);
                action
                    .target()
                    .file_system(Name(b"URL"))
                    .path(Str(url.as_bytes()));
            }
            None => {}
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
    Dual {
        checked: bool,
        state: Box<str>,
        off: Ref,
        on: Ref,
    },
}
