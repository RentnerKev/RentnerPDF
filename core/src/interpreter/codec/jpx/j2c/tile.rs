//! Tile-parts and the geometry of tiles, tile-components and resolutions (ISO/IEC 15444-1,
//! B.3 to B.6), adapted from `hayro-jpeg2000`'s `j2c::tile` module.

mod part;
mod resolution;

use super::codestream::{ComponentInfo, Header, ProgressionChange, ProgressionOrder, markers};
use super::memory::MemoryBudget;
use super::rect::IntRect;
use crate::interpreter::codec::jpx::error::Result;
use crate::interpreter::codec::jpx::reader::BitReader;
use part::parse_tile_part;
pub(crate) use resolution::{ComponentTile, ResolutionTile};
use std::borrow::Cow;

/// A single tile in the image.
#[derive(Clone, Debug)]
pub(crate) struct Tile<'a> {
    /// The concatenated tile parts that contain all the information for all
    /// constituent codeblocks.
    pub(crate) tile_parts: Vec<TilePart<'a>>,
    /// Parameters for each component. In most cases, those are directly
    /// inherited from the main header and borrowed from it. But in some cases,
    /// individual tiles might override them.
    pub(crate) component_infos: Cow<'a, [ComponentInfo]>,
    /// The rectangle making up the area of the tile. `x1` and `y1` are
    /// exclusive.
    pub(crate) rect: IntRect,
    pub(crate) progression_order: ProgressionOrder,
    /// The progression order changes from the tile-part headers. If there
    /// are any, they override the ones from the main header.
    pub(crate) progression_changes: Vec<ProgressionChange>,
    pub(crate) num_layers: u8,
    pub(crate) mct: bool,
}

/// A tile part where packet headers and packet data are interleaved.
#[derive(Clone, Debug)]
pub(crate) struct MergedTilePart<'a> {
    pub(crate) data: BitReader<'a>,
}

/// A tile part where packet headers and packet data are separated.
#[derive(Clone, Debug)]
pub(crate) struct SeparatedTilePart<'a> {
    pub(crate) headers: Vec<BitReader<'a>>,
    pub(crate) active_header_reader: usize,
    pub(crate) body: BitReader<'a>,
}

#[derive(Clone, Debug)]
pub(crate) enum TilePart<'a> {
    Merged(MergedTilePart<'a>),
    Separated(SeparatedTilePart<'a>),
}

impl<'a> TilePart<'a> {
    pub(crate) fn header(&mut self) -> &mut BitReader<'a> {
        match self {
            TilePart::Merged(m) => &mut m.data,
            TilePart::Separated(s) => {
                // Skip every exhausted header, including empty PPT segments; upstream skips
                // only one and then ends the tile-part early.
                while s.headers[s.active_header_reader].at_end()
                    && s.headers.len() - 1 > s.active_header_reader
                {
                    s.active_header_reader += 1;
                }

                &mut s.headers[s.active_header_reader]
            }
        }
    }

    pub(crate) fn body(&mut self) -> &mut BitReader<'a> {
        match self {
            TilePart::Merged(m) => &mut m.data,
            TilePart::Separated(s) => &mut s.body,
        }
    }
}

impl<'a> Tile<'a> {
    fn new(idx: u32, header: &'a Header) -> Self {
        let rect = {
            let size_data = &header.size_data;

            let x_coord = u64::from(size_data.tile_x_coord(idx));
            let y_coord = u64::from(size_data.tile_y_coord(idx));

            // See B-7, B-8, B-9 and B-10.
            let x0 = u64::max(
                u64::from(size_data.tile_x_offset) + x_coord * u64::from(size_data.tile_width),
                u64::from(size_data.image_area_x_offset),
            ) as u32;
            let y0 = u64::max(
                u64::from(size_data.tile_y_offset) + y_coord * u64::from(size_data.tile_height),
                u64::from(size_data.image_area_y_offset),
            ) as u32;

            // Note that `x1` and `y1` are exclusive.
            let x1 = u64::min(
                u64::from(size_data.tile_x_offset)
                    + (x_coord + 1) * u64::from(size_data.tile_width),
                u64::from(size_data.reference_grid_width),
            ) as u32;
            let y1 = u64::min(
                u64::from(size_data.tile_y_offset)
                    + (y_coord + 1) * u64::from(size_data.tile_height),
                u64::from(size_data.reference_grid_height),
            ) as u32;

            IntRect::from_ltrb(x0, y0, x1, y1)
        };

        Tile {
            // Will be filled once we start parsing.
            tile_parts: vec![],
            rect,
            // By default, each tile inherits the settings from the main
            // header. When parsing the tile parts, some of these settings
            // might be overridden.
            component_infos: Cow::Borrowed(&header.component_infos),
            progression_order: header.global_coding_style.progression_order,
            progression_changes: vec![],
            mct: header.global_coding_style.mct,
            num_layers: header.global_coding_style.num_layers,
        }
    }

    pub(crate) fn component_tiles(&self) -> impl Iterator<Item = ComponentTile<'_>> {
        self.component_infos
            .iter()
            .map(|i| ComponentTile::new(self, i))
    }
}

/// Create the tiles and parse their constituent tile parts.
pub(crate) fn parse<'a>(
    reader: &mut BitReader<'a>,
    main_header: &'a Header,
    budget: &mut MemoryBudget,
) -> Result<Vec<Tile<'a>>> {
    let tile_count = main_header.size_data.num_tiles()?;
    budget.retain::<Tile<'_>>(u64::from(tile_count))?;
    let mut tiles = (0..tile_count)
        .map(|idx| Tile::new(idx, main_header))
        .collect::<Vec<_>>();

    let mut tile_part_idx = 0;

    parse_tile_part(reader, main_header, &mut tiles, tile_part_idx, budget)?;
    tile_part_idx += 1;

    while reader.peek_marker() == Some(markers::SOT) {
        parse_tile_part(reader, main_header, &mut tiles, tile_part_idx, budget)?;
        tile_part_idx += 1;
    }

    Ok(tiles)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
