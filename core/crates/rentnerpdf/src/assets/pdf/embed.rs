//! Validates the objects hayro-write copies when it embeds a page.

use std::collections::HashSet;

use hayro_syntax::Pdf;
use hayro_syntax::object::dict::keys::{
    AF, GROUP, LAST_MODIFIED, LENGTH, METADATA, OC, OPI, PIECE_INFO, PT_DATA, REF, STRUCT_PARENT,
    STRUCT_PARENTS,
};
use hayro_syntax::object::{Dict, MaybeRef, ObjRef, Object};
use hayro_syntax::page::Page;

use super::decode::Refusal;
use super::lexer::Span;
use super::meter::Meter;
use super::model::ParseWork;

// hayro-write 0.9 omits these metadata keys from objects it copies.
const IGNORED: &[&[u8]] = &[
    METADATA,
    STRUCT_PARENT,
    OC,
    AF,
    PT_DATA,
    REF,
    LAST_MODIFIED,
    PIECE_INFO,
    STRUCT_PARENTS,
    OPI,
];

#[inline(never)]
pub(super) fn check_page<'a>(
    pdf: &'a Pdf,
    page: &Page<'a>,
    parse: &ParseWork,
    meter: &mut Meter,
) -> Result<(), Refusal> {
    let mut check = CopyCheck {
        pdf,
        parse,
        meter,
        seen: HashSet::new(),
        pending: Vec::new(),
    };
    let resources = page.resources();
    for dict in [
        &resources.ext_g_states,
        &resources.shadings,
        &resources.patterns,
        &resources.x_objects,
        &resources.color_spaces,
        &resources.fonts,
        &resources.properties,
    ] {
        check.container(dict.data())?;
        check.dictionary(dict, |_| true)?;
    }
    let raw = page.raw();
    check.container(raw.data())?;
    if let Some(group) = raw.get_raw::<Object<'_>>(GROUP) {
        check.direct(group)?;
    }
    while let Some(id) = check.pending.pop() {
        check.indirect(id)?;
    }
    Ok(())
}

struct CopyCheck<'a, 'work> {
    pdf: &'a Pdf,
    parse: &'work ParseWork,
    meter: &'work mut Meter,
    seen: HashSet<ObjRef>,
    pending: Vec<ObjRef>,
}

impl<'a> CopyCheck<'a, '_> {
    fn container(&mut self, data: &[u8]) -> Result<(), Refusal> {
        self.meter.charge_bytes(data.len(), 1)?;
        Span::new(data, 0, u64::MAX).reject_direct_streams()
    }

    fn indirect(&mut self, reference: ObjRef) -> Result<(), Refusal> {
        self.meter.charge(self.parse.lookup(reference.obj_number))?;
        if let Some(object) = self.pdf.xref().get::<Object<'_>>(reference.into()) {
            match object {
                Object::Stream(stream) => {
                    let dict = stream.dict();
                    self.container(dict.data())?;
                    self.dictionary(dict, |key| key != LENGTH && !IGNORED.contains(&key))?;
                }
                object => {
                    match &object {
                        Object::Dict(dict) => self.container(dict.data())?,
                        Object::Array(array) => self.container(array.data())?,
                        _ => {}
                    }
                    self.direct(MaybeRef::NotRef(object))?;
                }
            }
        }
        Ok(())
    }

    // The full container has already been checked by the bounded lexer.
    // Follow indirect references separately to avoid recursion across objects.
    fn direct(&mut self, value: MaybeRef<Object<'a>>) -> Result<(), Refusal> {
        self.meter.charge(32)?;
        match value {
            MaybeRef::Ref(reference) => {
                if self.seen.insert(reference) {
                    self.pending.push(reference);
                }
            }
            MaybeRef::NotRef(Object::Stream(_)) => return Err(Refusal::DirectStream),
            MaybeRef::NotRef(Object::Dict(dict)) => {
                self.dictionary(&dict, |key| !IGNORED.contains(&key))?;
            }
            MaybeRef::NotRef(Object::Array(array)) => {
                self.meter.charge_bytes(array.data().len(), 1)?;
                for item in array.raw_iter() {
                    self.direct(item)?;
                }
            }
            MaybeRef::NotRef(_) => {}
        }
        Ok(())
    }

    #[inline(never)]
    fn dictionary(&mut self, dict: &Dict<'a>, copy_key: fn(&[u8]) -> bool) -> Result<(), Refusal> {
        self.meter.charge_bytes(dict.data().len(), 1)?;
        for name in dict.keys() {
            if copy_key(name.as_ref())
                && let Some(value) = dict.get_raw::<Object<'_>>(name.as_ref())
            {
                self.direct(value)?;
            }
        }
        Ok(())
    }
}
