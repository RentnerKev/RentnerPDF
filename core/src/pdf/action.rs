//! Actions that a link or a widget performs.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::hash::stable_hash128;
use crate::pdf::configure::ValidationError;
use crate::pdf::destination::Destination;
use crate::pdf::error::Result;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::surface::Location;
use crate::pdf::writer::types::{ActionType, FormActionFlags};
use crate::pdf::writer::writers::Action as PdfAction;
use crate::pdf::writer::{Finish, Name, Ref, Str, TextStr};

/// An action.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum Action {
    /// Opens a URI.
    Link(LinkAction),
    /// Goes to a destination.
    Goto(Destination),
    /// Resets form fields to their default values.
    ResetForm(ResetFormAction),
    /// Sends form fields to a URL.
    SubmitForm(SubmitFormAction),
}

impl Action {
    pub(crate) fn serialize(
        &self,
        ser: &mut Serializer,
        mut action: PdfAction<'_>,
        location: Option<Location>,
    ) -> Result<()> {
        match self {
            Self::Link(link) => {
                link.write(action);
                Ok(())
            }
            Self::Goto(destination) => {
                let entry = action.action_type(ActionType::GoTo).insert(Name(b"D"));
                destination.serialize(ser, entry)
            }
            Self::ResetForm(reset) => {
                reset.write(action);
                ser.register_validation_error(ValidationError::ContainsMutatingAction(location));
                Ok(())
            }
            Self::SubmitForm(submit) => {
                submit.write(action);
                Ok(())
            }
        }
    }
}

/// An action that opens a URI.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LinkAction {
    uri: Arc<str>,
    uri_hash: u128,
}

impl Hash for LinkAction {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.uri_hash.hash(state);
    }
}

impl From<LinkAction> for Action {
    fn from(value: LinkAction) -> Self {
        Self::Link(value)
    }
}

impl LinkAction {
    /// An action that opens the URI.
    pub fn new(uri: String) -> Self {
        Self::from_shared_uri(uri.into())
    }

    /// An action that opens a URI that many links share; its hash is computed once per call.
    pub fn from_shared_uri(uri: Arc<str>) -> Self {
        let uri_hash = stable_hash128(uri.as_ref());
        Self { uri, uri_hash }
    }

    fn write(&self, mut action: PdfAction<'_>) {
        action
            .action_type(ActionType::Uri)
            .uri(Str(self.uri.as_bytes()));
    }
}

impl Cacheable for LinkAction {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let action = ser
            .chunk(Section::Annotations)
            .indirect(root)
            .start::<PdfAction>();
        self.write(action);
    }
}

/// An action that resets form fields.
#[derive(Debug, Clone, Default, Hash, Eq, PartialEq)]
pub struct ResetFormAction {
    /// The fields that are reset.
    pub fields: ActionFieldFilter,
}

impl ResetFormAction {
    /// An action that resets the fields.
    pub fn new(fields: ActionFieldFilter) -> Self {
        Self { fields }
    }

    fn write(&self, mut action: PdfAction<'_>) {
        action.action_type(ActionType::ResetForm);
        let flags = self.fields.write(&mut action);
        if !flags.is_empty() {
            action.form_flags(flags);
        }
    }
}

impl From<ResetFormAction> for Action {
    fn from(value: ResetFormAction) -> Self {
        Self::ResetForm(value)
    }
}

/// An action that submits form fields.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct SubmitFormAction {
    /// The URL that receives the fields.
    pub url: String,
    /// The fields that are submitted.
    pub fields: ActionFieldFilter,
    /// The format of the submission.
    pub format: SubmissionFormat,
}

impl SubmitFormAction {
    /// An action that submits all fields as FDF.
    pub fn new(url: String) -> Self {
        Self {
            url,
            fields: ActionFieldFilter::default(),
            format: SubmissionFormat::default(),
        }
    }

    /// Sets the fields that are submitted.
    pub fn with_fields(mut self, fields: ActionFieldFilter) -> Self {
        self.fields = fields;
        self
    }

    /// Sets the format of the submission.
    pub fn with_format(mut self, format: SubmissionFormat) -> Self {
        self.format = format;
        self
    }

    fn write(&self, mut action: PdfAction<'_>) {
        action.action_type(ActionType::SubmitForm);
        action
            .file_spec()
            .file_system(Name(b"URL"))
            .path(Str(self.url.as_bytes()))
            .finish();
        let mut flags = self.fields.write(&mut action);
        flags |= self.format.flags();
        if self.format == SubmissionFormat::Fdf {
            flags |= FormActionFlags::EXCLUDE_F_KEY;
        }
        if !flags.is_empty() {
            action.form_flags(flags);
        }
    }
}

impl From<SubmitFormAction> for Action {
    fn from(value: SubmitFormAction) -> Self {
        Self::SubmitForm(value)
    }
}

/// The fields an action applies to.
#[derive(Debug, Clone, Default, Hash, Eq, PartialEq)]
pub enum ActionFieldFilter {
    /// All fields.
    #[default]
    All,
    /// Only the fields with the given names.
    Include(Vec<String>),
    /// All fields except those with the given names.
    Exclude(Vec<String>),
}

impl ActionFieldFilter {
    fn write(&self, action: &mut PdfAction<'_>) -> FormActionFlags {
        match self {
            Self::All => FormActionFlags::empty(),
            Self::Include(items) => {
                action
                    .fields()
                    .items(items.iter().map(|name| TextStr(name)))
                    .finish();
                FormActionFlags::empty()
            }
            Self::Exclude(items) => {
                action
                    .fields()
                    .items(items.iter().map(|name| TextStr(name)))
                    .finish();
                FormActionFlags::INCLUDE_EXCLUDE
            }
        }
    }
}

/// The format of a form submission.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum SubmissionFormat {
    /// URL-encoded fields.
    UrlEncoded(HttpMethod),
    /// Forms Data Format.
    #[default]
    Fdf,
    /// XML Forms Data Format.
    Xfdf,
    /// The whole PDF.
    Pdf,
}

impl SubmissionFormat {
    fn flags(self) -> FormActionFlags {
        match self {
            Self::UrlEncoded(HttpMethod::Get) => {
                FormActionFlags::EXPORT_FORMAT | FormActionFlags::GET_METHOD
            }
            Self::UrlEncoded(HttpMethod::Post) => FormActionFlags::EXPORT_FORMAT,
            Self::Fdf => FormActionFlags::empty(),
            Self::Xfdf => FormActionFlags::XFDF,
            Self::Pdf => FormActionFlags::SUBMIT_PDF,
        }
    }
}

/// The HTTP method of a URL-encoded submission.
#[derive(Debug, Copy, Clone, Default, Hash, Eq, PartialEq)]
pub enum HttpMethod {
    /// `GET`.
    Get,
    /// `POST`.
    #[default]
    Post,
}
