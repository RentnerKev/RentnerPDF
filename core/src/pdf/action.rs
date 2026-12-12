//! URI actions shared by link annotations.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::hash::stable_hash128;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::writer::types::ActionType;
use crate::pdf::writer::writers::Action as PdfAction;
use crate::pdf::writer::{Ref, Str};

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

impl LinkAction {
    /// An action that opens a URI that many links share; its hash is computed once per call.
    pub fn from_shared_uri(uri: Arc<str>) -> Self {
        let uri_hash = stable_hash128(uri.as_ref());
        Self { uri, uri_hash }
    }

    pub(super) fn write(&self, mut action: PdfAction<'_>) {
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
