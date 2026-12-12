//! The null object.

use crate::interpreter::syntax::object::Object;
use crate::interpreter::syntax::object::macros::object;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::{Readable, ReaderContext, Skippable};
use crate::interpreter::syntax::trivia::is_regular_character;
use core::fmt::{Display, Formatter};

/// The null object.
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub struct Null;

impl Display for Null {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.write_str("null")
    }
}

object!(Null, Null);

impl Skippable for Null {
    fn skip(r: &mut Reader<'_>, _: bool) -> Option<()> {
        r.forward_tag(b"null")?;

        (!r.peek_byte().is_some_and(is_regular_character)).then_some(())
    }
}

impl Readable<'_> for Null {
    fn read(r: &mut Reader<'_>, ctx: &ReaderContext<'_>) -> Option<Self> {
        Self::skip(r, ctx.in_content_stream())?;

        Some(Self)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::interpreter::syntax::object::Null;
    use crate::interpreter::syntax::reader::Reader;
    use crate::interpreter::syntax::reader::ReaderExt;

    #[test]
    fn display() {
        assert_eq!(format!("{}", Null), "null");
    }

    #[test]
    fn null() {
        assert_eq!(
            Reader::new("null".as_bytes())
                .read_without_context::<Null>()
                .unwrap(),
            Null
        );
    }

    #[test]
    fn null_trailing() {
        assert!(
            Reader::new("nullabs".as_bytes())
                .read_without_context::<Null>()
                .is_none()
        );
    }
}
