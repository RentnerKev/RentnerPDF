//! The boxes of pages: their templates, regions and letterhead.

use super::Builder;
use super::node::{BoxKind, PageTemplate};
use crate::error::Error;
use crate::ir::{Letterhead, PageNumberFormat, RegionKind, VariantKind};
use crate::layout::box_style::NodeRole;
use crate::layout::paint_style::fill;
use crate::layout::template::{Numbering, Region, Slots, TemplateLetterhead, Variants};
use crate::style::PageStyle;

impl Builder<'_> {
    pub(super) fn page(
        &mut self,
        index: usize,
        page: &crate::ir::Page,
        style: &PageStyle,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        self.template = index;
        let (width, height) = page.dimensions();
        let content_top = style.padding.top;
        let content_bottom = height - style.padding.bottom;
        let role = |min_height: f32| NodeRole::Root {
            width,
            padding_left: style.padding.left,
            padding_right: style.padding.right,
            min_height,
        };
        let root = self.push(
            &style.node,
            role((content_bottom - content_top).max(0.0)),
            None,
            index,
            BoxKind::Container,
        )?;
        self.page_notes(root, &page.notes)?;
        let mut styles = style.nodes.iter();
        self.children(root, &page.children, &mut styles, lang)?;
        let content_end = self.tree.nodes.len();

        let mut variants = Variants {
            base: Slots {
                header: Some(None),
                footer: Some(None),
                letterhead: Some(self.letterhead(index, None, page.letterhead.as_ref())),
            },
            ..Variants::default()
        };
        for kind in VariantKind::ALL {
            let Some(variant) = page.variant(kind) else {
                continue;
            };
            let letterhead = variant
                .letterhead
                .get()
                .map(|letterhead| self.letterhead(index, Some(kind), letterhead));
            // Regions are filled in below, once they are built.
            let slots = Slots {
                header: variant.header.get().map(|_| None),
                footer: variant.footer.get().map(|_| None),
                letterhead,
            };
            match kind {
                VariantKind::First => variants.first = Some(slots),
                VariantKind::Odd => variants.odd = Some(slots),
                VariantKind::Even => variants.even = Some(slots),
                VariantKind::Last => variants.last = Some(slots),
            }
        }

        for ((slot, node), region_style) in page.regions().zip(&style.regions) {
            let region_root = self.push(
                &region_style.root,
                role(0.0),
                None,
                index,
                BoxKind::Container,
            )?;
            let region = self.tree.regions.len();
            self.tree.regions.push(Region {
                root: region_root,
                end: 0,
                kind: slot.kind,
                path: slot.path(index),
                layouts: 0,
                dynamic: false,
            });
            self.region = Some(region);
            let built = self.children(
                region_root,
                std::slice::from_ref(node),
                &mut region_style.nodes.iter(),
                lang,
            );
            self.region = None;
            built?;
            let end = self.tree.nodes.len();
            if let Some(entry) = self.tree.regions.get_mut(region) {
                entry.end = end;
            }
            let slots = match slot.variant {
                None => Some(&mut variants.base),
                Some(VariantKind::First) => variants.first.as_mut(),
                Some(VariantKind::Odd) => variants.odd.as_mut(),
                Some(VariantKind::Even) => variants.even.as_mut(),
                Some(VariantKind::Last) => variants.last.as_mut(),
            };
            if let Some(slots) = slots {
                match slot.kind {
                    RegionKind::Header => slots.header = Some(Some(region)),
                    RegionKind::Footer => slots.footer = Some(Some(region)),
                }
            }
        }

        let numbering = page.numbering.as_ref();
        let color = self.pools.color(style.node.color);
        let gradient = self.gradient(style.node.computed, color, style.node.font_size);
        self.tree.templates.push(PageTemplate {
            root,
            content_end,
            width,
            height,
            content_top,
            content_bottom,
            background: style.background.map(fill),
            gradient,
            image: self.background_image(page.background, &style.node)?,
            opacity: self
                .pools
                .computed(style.node.computed)
                .opacity
                .unwrap_or(1.0),
            mirror_shift: if page.mirror_margins.unwrap_or(false) {
                style.padding.right - style.padding.left
            } else {
                0.0
            },
            variants,
            numbering: Numbering {
                start: numbering.and_then(|numbering| numbering.start),
                format: numbering
                    .and_then(|numbering| numbering.format)
                    .unwrap_or(PageNumberFormat::Decimal),
                labeled: numbering.is_some(),
            },
        });
        Ok(())
    }

    /// Registers a letterhead of template `index` (of `variant`, if any);
    /// `None` for none or a page the PDF does not have (decoding rejects it).
    fn letterhead(
        &mut self,
        index: usize,
        variant: Option<VariantKind>,
        letterhead: Option<&Letterhead>,
    ) -> Option<usize> {
        let letterhead = letterhead?;
        let page = letterhead.page.unwrap_or(0);
        let pdf = self.assets.pdf(letterhead.asset)?;
        let &(width, height) = pdf.pages.get(usize::try_from(page).ok()?)?;
        let path = match variant {
            None => format!("pages[{index}].letterhead"),
            Some(kind) => format!("pages[{index}].{}.letterhead", kind.name()),
        };
        self.tree.letterheads.push(TemplateLetterhead {
            asset: letterhead.asset,
            page,
            width,
            height,
            path,
        });
        Some(self.tree.letterheads.len() - 1)
    }
}
