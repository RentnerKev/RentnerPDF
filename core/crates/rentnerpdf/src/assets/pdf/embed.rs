//! Preflights the objects copied into an imported PDF page.

use std::collections::HashSet;

use hayro_syntax::Pdf;
use hayro_syntax::object::dict::keys::{GROUP, LENGTH};
use hayro_syntax::object::{Dict, MaybeRef, ObjRef, Object};
use hayro_syntax::page::Page;
use krilla::pdf::{import_dict_key, import_resources};

use super::decode::Refusal;
use super::lexer::Span;
use super::meter::Meter;
use super::model::ParseWork;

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
    for (_, dict) in import_resources(page.resources()) {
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
                    self.dictionary(dict, |key| key != LENGTH && import_dict_key(key))?;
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
                self.dictionary(&dict, import_dict_key)?;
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
