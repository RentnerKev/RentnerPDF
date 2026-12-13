use super::xobject_oc;
use crate::geometry::{Affine, Rect, Shape};
use crate::interpreter::context::Context;
use crate::interpreter::device::Device;
use crate::interpreter::interpret::interpret_dyn;
use crate::interpreter::syntax::content::TypedIter;
use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::Stream;
use crate::interpreter::syntax::object::dict::keys::*;
use crate::interpreter::syntax::page::Resources;
use crate::interpreter::{ClipPath, FillRule};
use std::borrow::Cow;
use std::ops::Deref;

pub(crate) struct FormXObject<'a> {
    pub(crate) decoded: Cow<'a, [u8]>,
    pub(crate) matrix: Affine,
    pub(crate) bbox: [f32; 4],
    is_transparency_group: bool,
    pub(crate) dict: Dict<'a>,
    pub(crate) resources: Option<Resources<'a>>,
}

impl<'a> FormXObject<'a> {
    pub(crate) fn new_if_form(stream: &Stream<'a>) -> Option<Self> {
        let subtype = stream
            .dict()
            .get::<crate::interpreter::syntax::object::Name<'_>>(SUBTYPE)?;
        (subtype.deref() == FORM)
            .then(|| Self::new(stream))
            .flatten()
    }

    pub(crate) fn new(stream: &Stream<'a>) -> Option<Self> {
        let dict = stream.dict();

        let decoded = stream.decoded_data().ok()?;
        let resources = dict.get(RESOURCES).map(Resources::new);

        let matrix = Affine::new(
            dict.get::<[f64; 6]>(MATRIX)
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        );
        let bbox = dict.get::<[f32; 4]>(BBOX)?;
        let is_transparency_group = dict.get::<Dict<'_>>(GROUP).is_some();

        Some(Self {
            decoded,
            matrix,
            is_transparency_group,
            bbox,
            dict: dict.clone(),
            resources,
        })
    }

    pub(crate) fn draw(
        &self,
        resources: &Resources<'a>,
        context: &mut Context<'a>,
        device: &mut dyn Device<'a>,
    ) {
        if !context.ocg_state.is_visible() {
            return;
        }

        if !context.begin_nested_interpretation() {
            return;
        }

        let has_oc = xobject_oc(&self.dict, context);
        if !context.ocg_state.is_visible() {
            if has_oc {
                context.ocg_state.end_marked_content();
            }
            context.end_nested_interpretation();
            return;
        }

        let iter = TypedIter::new(self.decoded.as_ref());

        context.path_mut().truncate(0);
        context.save_state();
        context.pre_concat_affine(self.matrix);
        context.push_root_transform();

        let text_only = device.is_text_only();
        if !text_only {
            if self.is_transparency_group {
                device.push_transparency_group(
                    context.fill_paint().alpha,
                    std::mem::take(&mut context.compositing_mut().soft_mask),
                    std::mem::take(&mut context.compositing_mut().blend_mode),
                );

                context.fill_paint_mut().alpha = 1.0;
                context.stroke_paint_mut().alpha = 1.0;
            }

            device.push_clip_path(&ClipPath {
                path: context.ctm()
                    * Rect::new(
                        self.bbox[0] as f64,
                        self.bbox[1] as f64,
                        self.bbox[2] as f64,
                        self.bbox[3] as f64,
                    )
                    .to_path(0.1),
                fill: FillRule::NonZero,
            });
        }

        interpret_dyn(
            iter,
            self.resources.as_ref().unwrap_or(resources),
            context,
            device,
        );

        if !text_only {
            device.pop_clip();

            if self.is_transparency_group {
                device.pop_transparency_group();
            }
        }

        context.pop_root_transform();
        context.restore_state(device);

        if has_oc {
            context.ocg_state.end_marked_content();
        }

        context.end_nested_interpretation();
    }
}
