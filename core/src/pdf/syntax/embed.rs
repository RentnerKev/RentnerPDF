//! Preflights the objects copied into an imported PDF page.

use std::collections::HashSet;

use super::object::{Dict, MaybeRef, ObjRef, Object};
use super::{Page, Pdf, import_dict_key, import_resources};

use super::decode::Refusal;
use super::lexer::Span;
use super::meter::Meter;
use super::model::ParseWork;

#[inline(never)]
pub(super) fn check_page(
    pdf: &Pdf,
    page: &Page,
    parse: &ParseWork,
    meter: &mut Meter,
) -> Result<(), Refusal> {
    let mut check = CopyCheck {
        pdf,
        parse,
        meter,
        seen: HashSet::new(),
        pending: Vec::new(),
        disjoint: pdf.data().len(),
    };
    for (_, dict) in import_resources(page) {
        check.container(dict.data())?;
        check.dictionary(dict, |_| true)?;
    }
    let raw = page.raw();
    check.container(raw.data())?;
    if let Some(group) = raw.get_raw::<Object>(b"Group") {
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
    /// The stream bytes the page can still copy without copying some of them twice.
    disjoint: usize,
}

impl CopyCheck<'_, '_> {
    fn container(&mut self, data: &[u8]) -> Result<(), Refusal> {
        self.meter.charge_bytes(data.len(), 1)?;
        Span::new(data, 0, u64::MAX).reject_direct_streams()
    }

    fn indirect(&mut self, reference: ObjRef) -> Result<(), Refusal> {
        self.meter.charge(self.parse.lookup(reference.obj_number))?;
        if let Some(object) = self.pdf.xref().get::<Object>(reference) {
            match object {
                Object::Stream(stream) => {
                    // Streams of a sound file never overlap. The data of damaged ones can
                    // reach over the streams that follow, up to a common `endstream`.
                    let bytes = stream.raw_data().len();
                    let repeated = bytes.saturating_sub(self.disjoint);
                    self.disjoint = self.disjoint.saturating_sub(bytes);
                    self.meter.charge_bytes(repeated, 1)?;
                    let dict = stream.dict();
                    self.container(dict.data())?;
                    self.dictionary(dict, |key| key != b"Length" && import_dict_key(key))?;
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
    fn direct(&mut self, value: MaybeRef<Object>) -> Result<(), Refusal> {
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
    fn dictionary(&mut self, dict: &Dict, copy_key: fn(&[u8]) -> bool) -> Result<(), Refusal> {
        self.meter.charge_bytes(dict.data().len(), 1)?;
        for name in dict.keys() {
            if copy_key(name)
                && let Some(value) = dict.get_raw::<Object>(name)
            {
                self.direct(value)?;
            }
        }
        Ok(())
    }
}
