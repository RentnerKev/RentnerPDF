#[cfg(not(rentnerpdf_pdf_viewer))]
use super::form::FormXObject;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::geometry::Affine;
use crate::interpreter::CacheKey;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::InterpreterSettings;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::color::{Color, ColorComponents, ColorSpace};
use crate::interpreter::context::Context;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::context::InterpreterCache;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::device::Device;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::function::{Function, TransferFunction};
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::interpret::state::State;
use crate::interpreter::syntax::object::Name;
use crate::interpreter::syntax::object::Stream;
use crate::interpreter::syntax::object::dict::keys::*;
use crate::interpreter::syntax::object::{Dict, Object};
use crate::interpreter::syntax::page::Resources;
#[cfg(not(rentnerpdf_pdf_viewer))]
use crate::interpreter::syntax::xref::XRef;
use crate::interpreter::util::hash128;
use std::fmt::Debug;
#[cfg(not(rentnerpdf_pdf_viewer))]
use std::hash::{Hash, Hasher};
use std::ops::Deref;
#[cfg(not(rentnerpdf_pdf_viewer))]
use std::rc::Rc;

/// Type type of mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskType {
    /// A luminosity mask.
    Luminosity,
    /// An alpha mask.
    Alpha,
}

#[cfg(not(rentnerpdf_pdf_viewer))]
struct Repr<'a> {
    dict_key: u128,
    parent_resources_key: Option<u128>,
    group: FormXObject<'a>,
    mask_type: MaskType,
    parent_resources: Resources<'a>,
    root_transform: Affine,
    bbox: crate::geometry::Rect,
    interpreter_cache: InterpreterCache<'a>,
    transfer_function: Option<TransferFunction>,
    settings: InterpreterSettings,
    background: Color,
    xref: &'a XRef,
    nesting_depth: u32,
}

#[cfg(not(rentnerpdf_pdf_viewer))]
impl Hash for Repr<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.dict_key.hash(state);
        self.parent_resources_key.hash(state);
        self.root_transform.cache_key().hash(state);
        self.bbox.cache_key().hash(state);
    }
}

/// A soft mask.
#[cfg(not(rentnerpdf_pdf_viewer))]
#[derive(Clone, Hash)]
pub struct SoftMask<'a>(Rc<Repr<'a>>);

/// A validated soft mask marker used when soft masks are rejected up front.
#[cfg(rentnerpdf_pdf_viewer)]
#[derive(Clone, Hash)]
pub struct SoftMask<'a>(u128, std::marker::PhantomData<&'a ()>);

impl Debug for SoftMask<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        #[cfg(not(rentnerpdf_pdf_viewer))]
        {
            write!(f, "SoftMask({:032x})", self.0.dict_key)
        }
        #[cfg(rentnerpdf_pdf_viewer)]
        {
            write!(f, "SoftMask({:032x})", self.0)
        }
    }
}

impl PartialEq for SoftMask<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cache_key() == other.cache_key()
    }
}

impl Eq for SoftMask<'_> {}

impl CacheKey for SoftMask<'_> {
    fn cache_key(&self) -> u128 {
        hash128(self)
    }
}

impl<'a> SoftMask<'a> {
    pub(crate) fn new(
        dict: &Dict<'a>,
        context: &Context<'a>,
        parent_resources: Resources<'a>,
    ) -> Option<Self> {
        #[cfg(rentnerpdf_pdf_viewer)]
        {
            let _ = (context, parent_resources);
            let group_stream = dict.get::<Stream<'_>>(G)?;
            let group_dict = group_stream.dict();
            group_dict.get::<crate::interpreter::syntax::object::Rect>(BBOX)?;
            match dict.get::<Name<'_>>(S)?.deref() {
                LUMINOSITY => {
                    group_dict.get::<Dict<'_>>(GROUP)?.get::<Object<'_>>(CS)?;
                }
                ALPHA => {}
                _ => return None,
            }
            Some(Self(dict.cache_key(), std::marker::PhantomData))
        }
        #[cfg(not(rentnerpdf_pdf_viewer))]
        {
            let group_stream = dict.get::<Stream<'_>>(G)?;
            let group = FormXObject::new(&group_stream)?;
            let transfer_function = dict
                .get::<Object<'_>>(TR)
                .and_then(|o| Function::new(&o))
                .map(TransferFunction::new);
            let (mask_type, background) = match dict.get::<Name<'_>>(S)?.deref() {
                LUMINOSITY => {
                    let cs = ColorSpace::new(
                        group.dict.get::<Dict<'_>>(GROUP)?.get::<Object<'_>>(CS)?,
                        &context.interpreter_cache.object_cache,
                    )?;
                    let color = dict
                        .get::<ColorComponents>(BC)
                        .map(|c| Color::new(cs, c, 1.0))
                        .unwrap_or(Color::new(ColorSpace::device_gray(), vec![0.0], 1.0));

                    (MaskType::Luminosity, color)
                }
                ALPHA => (
                    MaskType::Alpha,
                    // Background color attribute should only be used with luminosity masks.
                    Color::new(ColorSpace::device_gray(), vec![0.0], 1.0),
                ),
                _ => return None,
            };
            let nesting_depth = context.nesting_depth() + 1;
            let parent_resources_key = group
                .resources
                .is_none()
                .then(|| parent_resources.cache_key());

            Some(Self(Rc::new(Repr {
                dict_key: dict.cache_key(),
                parent_resources_key,
                group,
                mask_type,
                root_transform: context.ctm(),
                transfer_function,
                bbox: context.bbox(),
                interpreter_cache: context.interpreter_cache.clone(),
                settings: context.settings.clone(),
                xref: context.xref,
                background,
                parent_resources,
                nesting_depth,
            })))
        }
    }

    /// Interpret the contents of the mask into the given device.
    #[cfg(not(rentnerpdf_pdf_viewer))]
    pub fn interpret(&self, device: &mut impl Device<'a>) {
        let state = State::new(self.0.root_transform);
        let mut ctx = Context::new_with(
            self.0.root_transform,
            self.0.bbox,
            &self.0.interpreter_cache,
            self.0.xref,
            self.0.settings.clone(),
            state,
            self.0.nesting_depth,
        );
        self.0
            .group
            .draw(&self.0.parent_resources, &mut ctx, device);
    }

    /// Return the underlying mask type.
    #[cfg(not(rentnerpdf_pdf_viewer))]
    pub fn mask_type(&self) -> MaskType {
        self.0.mask_type
    }

    /// The background color against which the mask should be composited.
    #[cfg(not(rentnerpdf_pdf_viewer))]
    pub fn background_color(&self) -> Color {
        self.0.background.clone()
    }

    /// Return the transfer function that should be used for the mask.
    #[cfg(not(rentnerpdf_pdf_viewer))]
    pub fn transfer_function(&self) -> Option<&TransferFunction> {
        self.0.transfer_function.as_ref()
    }
}
