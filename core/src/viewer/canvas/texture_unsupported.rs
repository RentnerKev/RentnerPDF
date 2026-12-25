//! The viewer of direct layouts has no PDF content, so it only paints solid colors.

use std::rc::Rc;

use super::Canvas;
use super::ink::Ink;
use super::pixels::PixelRect;
use crate::interpreter::{Paint, SoftMask};
use crate::viewer::Error;

#[derive(Default)]
pub(super) struct Textures;

impl Textures {
    pub(super) fn cell_paint<'a>(&self) -> Option<Paint<'a>> {
        None
    }
}

pub(super) enum Texture {}

impl Ink for &Texture {
    fn uniform(&self) -> Option<[u8; 4]> {
        match **self {}
    }

    fn color(&self, _x: usize, _y: usize) -> [u8; 4] {
        match **self {}
    }
}

pub(super) enum Coverage {}

impl Coverage {
    #[cfg(not(rentnerpdf_layout_viewer))]
    pub(super) fn at(&self, _x: usize, _y: usize) -> u8 {
        match *self {}
    }
}

impl Canvas<'_> {
    pub(super) fn texture(
        &mut self,
        _paint: &Paint<'_>,
        _mask: Option<&SoftMask<'_>>,
        _bounds: PixelRect,
        _is_stroke: bool,
    ) -> Result<Option<Texture>, Error> {
        Err(Error::UnsupportedContent)
    }

    pub(super) fn discard(&mut self, texture: Texture) {
        match texture {}
    }

    pub(super) fn soft_mask(
        &mut self,
        _mask: &SoftMask<'_>,
        _bounds: PixelRect,
    ) -> Result<Rc<Coverage>, Error> {
        Err(Error::UnsupportedContent)
    }
}
