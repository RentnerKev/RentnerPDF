//! Decoding the tiles of a codestream into components (ISO/IEC 15444-1, Annexes B, D, E and
//! G), adapted from `hayro-jpeg2000`'s `j2c::decode` module: packets, bitplanes,
//! dequantisation, the inverse transforms and the DC level shift.

use super::bitplane::{BitPlaneDecodeBuffers, BitPlaneDecodeContext};
use super::build::{CodeBlock, Decomposition, Layer, Precinct, Segment, SubBand, SubBandType};
use super::codestream::{ComponentInfo, Header, QuantizationStyle, WaveletTransform};
use super::idwt::IDWTOutput;
use super::memory::MemoryBudget;
use super::progression::{ProgressionData, progression_iterator};
use super::rect::IntRect;
use super::tag_tree::TagNode;
use super::tile::{ComponentTile, ResolutionTile, Tile};
use super::{ComponentData, bitplane, build, idwt, mct, segment, tile};
use crate::interpreter::codec::jpx::error::{
    DecodingError, Result, TileError, ValidationError, bail,
};
use crate::interpreter::codec::jpx::j2c::segment::MAX_BITPLANE_COUNT;
use crate::interpreter::codec::jpx::math::{F32x8, LANES, PaddedBuffer};
use crate::interpreter::codec::jpx::reader::BitReader;
use std::ops::Range;

pub(crate) fn decode<'a>(
    data: &'a [u8],
    header: &'a Header,
    ctx: &mut DecoderContext<'a>,
) -> Result<()> {
    ctx.budget = MemoryBudget::default();

    let mut reader = BitReader::new(data);
    let tiles = tile::parse(&mut reader, header, &mut ctx.budget)?;

    let Some(first_tile) = tiles.first() else {
        bail!(TileError::Invalid);
    };

    ctx.reset(header, first_tile)?;

    for tile in &tiles {
        let progression_iterator = progression_iterator(tile, header, &mut ctx.budget)?;

        decode_tile(
            tile,
            header,
            progression_iterator,
            &mut ctx.tile_decode_context,
            &mut ctx.channel_data,
            &mut ctx.storage,
            &mut ctx.budget,
        )?;
        ctx.budget.end_tile();
    }

    apply_multi_component_transform(&tiles, header, &mut ctx.channel_data)?;
    apply_sign_shift(&mut ctx.channel_data, &header.component_infos);

    Ok(())
}

/// Apply the inverse multi-component transform of every tile that uses it.
///
/// The transform and its wavelet are coding parameters of each tile (A.6.1). Upstream applies
/// the ones of the first tile to the whole image; that is still the fast path when all tiles
/// agree, otherwise each tile is transformed in its own area of the image.
fn apply_multi_component_transform(
    tiles: &[Tile<'_>],
    header: &Header,
    channel_data: &mut [ComponentData],
) -> Result<()> {
    let Some(first_tile) = tiles.first() else {
        return Ok(());
    };
    let transforms = |tile: &Tile<'_>| {
        tile.component_infos
            .iter()
            .take(3)
            .map(ComponentInfo::wavelet_transform)
            .collect::<Vec<_>>()
    };
    let first_transforms = transforms(first_tile);
    let uniform = tiles
        .iter()
        .all(|tile| tile.mct == first_tile.mct && transforms(tile) == first_transforms);

    if uniform {
        if first_tile.mct {
            mct::apply_inverse(channel_data, &first_tile.component_infos, None)?;
        }

        return Ok(());
    }

    let size_data = &header.size_data;
    let image_width = size_data.image_width();
    // The area of a tile in the decoded image, like the samples `store` writes.
    let output_rect = |tile: &Tile<'_>| {
        let start = |coordinate: u32, divisor: u64, offset: u32| {
            (u64::from(coordinate).div_ceil(divisor) as u32).saturating_sub(offset)
        };

        IntRect::from_ltrb(
            start(
                tile.rect.x0,
                size_data.x_divisor(),
                size_data.image_x_offset(),
            ),
            start(
                tile.rect.y0,
                size_data.y_divisor(),
                size_data.image_y_offset(),
            ),
            start(
                tile.rect.x1,
                size_data.x_divisor(),
                size_data.image_x_offset(),
            )
            .min(image_width),
            start(
                tile.rect.y1,
                size_data.y_divisor(),
                size_data.image_y_offset(),
            )
            .min(size_data.image_height()),
        )
    };

    for tile in tiles.iter().filter(|tile| tile.mct) {
        mct::apply_inverse(
            channel_data,
            &tile.component_infos,
            Some((output_rect(tile), image_width)),
        )?;
    }

    Ok(())
}

/// The buffers of a decoder, reusable for several images.
#[derive(Default)]
pub(crate) struct DecoderContext<'a> {
    tile_decode_context: TileDecodeContext,
    /// The raw, decoded samples for each channel.
    pub(crate) channel_data: Vec<ComponentData>,
    storage: DecompositionStorage<'a>,
    budget: MemoryBudget,
}

impl DecoderContext<'_> {
    fn reset(&mut self, header: &Header, initial_tile: &Tile<'_>) -> Result<()> {
        self.storage.reset();

        self.channel_data.clear();
        let sample_count = (header.size_data.image_width() as usize)
            .checked_mul(header.size_data.image_height() as usize)
            .ok_or(ValidationError::ImageTooLarge)?;
        let padded_len =
            PaddedBuffer::padded_len(sample_count).ok_or(ValidationError::ImageTooLarge)?;
        self.budget.retain::<f32>(
            (padded_len as u64).saturating_mul(initial_tile.component_infos.len() as u64),
        )?;

        // TODO: The sample buffers should be reused across runs!
        for info in initial_tile.component_infos.iter() {
            self.channel_data.push(ComponentData {
                container: PaddedBuffer::zeros(sample_count)
                    .ok_or(ValidationError::ImageTooLarge)?,
                bit_depth: info.size_info.precision,
            });
        }

        Ok(())
    }
}

fn decode_tile<'a, 'b>(
    tile: &'b Tile<'a>,
    header: &Header,
    progression_iterator: Box<dyn Iterator<Item = ProgressionData> + '_>,
    tile_ctx: &mut TileDecodeContext,
    channel_data: &mut [ComponentData],
    storage: &mut DecompositionStorage<'a>,
    budget: &mut MemoryBudget,
) -> Result<()> {
    storage.reset();

    // First, we build the decompositions, including their sub-bands, precincts
    // and code blocks.
    build::build(tile, storage, header.skipped_resolution_levels, budget)?;
    segment::parse(
        tile,
        progression_iterator,
        storage,
        budget.remaining::<Segment<'_>>(),
    )?;

    // Interleave bitplane decoding, IDWT, and storage for each component tile
    // so we can reuse the coefficient and IDWT buffers. The tile's own coding
    // parameters apply; upstream takes the wavelet and the resolution levels
    // from the main header here even when a tile-part header overrides them.
    for (idx, (component_info, channel)) in tile
        .component_infos
        .iter()
        .zip(channel_data.iter_mut())
        .enumerate()
    {
        // Code-blocks without coding passes are skipped, so their coefficients
        // have to be zero beforehand, also for the first component.
        let count = storage.tile_decompositions[idx].coefficient_count;
        storage.coefficients[..count].fill(0.0);
        // We then decode the bitplanes of each code block, yielding the
        // (possibly dequantized) coefficients of each code block.
        decode_component_tile_bit_planes(idx, tile, tile_ctx, storage, header)?;
        // Next, we apply the inverse discrete wavelet transform.
        idwt::apply(
            storage,
            tile_ctx,
            idx,
            header,
            component_info.wavelet_transform(),
        );
        // MCT is deferred until all tiles are stored so IDWT buffers can be reused per component.
        store(tile, header, tile_ctx, channel, component_info)?;
    }

    Ok(())
}

/// All decompositions for a single tile.
#[derive(Clone)]
pub(crate) struct TileDecompositions {
    pub(crate) first_ll_sub_band: usize,
    pub(crate) decompositions: Range<usize>,
    pub(crate) coefficient_count: usize,
}

impl TileDecompositions {
    pub(crate) fn sub_band_iter(
        &self,
        resolution: u8,
        decompositions: &[Decomposition],
    ) -> SubBandIter {
        let indices = if resolution == 0 {
            [
                self.first_ll_sub_band,
                self.first_ll_sub_band,
                self.first_ll_sub_band,
            ]
        } else {
            decompositions[self.decompositions.clone()][resolution as usize - 1].sub_bands
        };

        SubBandIter {
            next_idx: 0,
            indices,
            resolution,
        }
    }
}

#[derive(Clone)]
pub(crate) struct SubBandIter {
    resolution: u8,
    next_idx: usize,
    indices: [usize; 3],
}

impl Iterator for SubBandIter {
    type Item = usize;

    fn next(&mut self) -> Option<Self::Item> {
        let value = if self.resolution == 0 {
            if self.next_idx > 0 {
                None
            } else {
                Some(self.indices[0])
            }
        } else if self.next_idx >= self.indices.len() {
            None
        } else {
            Some(self.indices[self.next_idx])
        };

        self.next_idx += 1;

        value
    }
}

/// A buffer so that we can reuse allocations for layers/code blocks/etc.
/// across different tiles.
#[derive(Default)]
pub(crate) struct DecompositionStorage<'a> {
    pub(crate) segments: Vec<Segment<'a>>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) code_blocks: Vec<CodeBlock>,
    pub(crate) precincts: Vec<Precinct>,
    pub(crate) tag_tree_nodes: Vec<TagNode>,
    pub(crate) coefficients: Vec<f32>,
    pub(crate) sub_bands: Vec<SubBand>,
    pub(crate) decompositions: Vec<Decomposition>,
    pub(crate) tile_decompositions: Vec<TileDecompositions>,
}

impl DecompositionStorage<'_> {
    fn reset(&mut self) {
        self.segments.clear();
        self.layers.clear();
        self.code_blocks.clear();
        // No need to clear the coefficients, as they will be resized
        // and then overridden.
        self.precincts.clear();
        self.sub_bands.clear();
        self.decompositions.clear();
        self.tile_decompositions.clear();
        self.tag_tree_nodes.clear();
    }
}

/// A reusable context used during the decoding of a single tile.
///
/// Some of the fields are temporary in nature and reset after moving on to the
/// next tile, some contain global state.
#[derive(Default)]
pub(crate) struct TileDecodeContext {
    /// A reusable buffer for the IDWT output.
    pub(crate) idwt_output: IDWTOutput,
    /// A scratch buffer used during IDWT.
    pub(crate) idwt_scratch_buffer: Vec<f32>,
    /// A reusable context for decoding code blocks.
    pub(crate) bit_plane_decode_context: BitPlaneDecodeContext,
    /// Reusable buffers for decoding bitplanes.
    pub(crate) bit_plane_decode_buffers: BitPlaneDecodeBuffers,
    /// Reusable rows of the horizontal inverse wavelet transform.
    pub(crate) idwt_rows: idwt::RowBuffers,
}

fn decode_component_tile_bit_planes<'a>(
    component_idx: usize,
    tile: &Tile<'a>,
    tile_ctx: &mut TileDecodeContext,
    storage: &mut DecompositionStorage<'a>,
    header: &Header,
) -> Result<()> {
    let component_info = &tile.component_infos[component_idx];

    // Only decode the resolution levels we actually care about.
    for resolution in 0..component_info
        .num_resolution_levels()
        .saturating_sub(header.skipped_resolution_levels)
    {
        let tile_composition = &storage.tile_decompositions[component_idx];
        let sub_band_iter = tile_composition.sub_band_iter(resolution, &storage.decompositions);

        for sub_band_idx in sub_band_iter {
            decode_sub_band_bitplanes(sub_band_idx, resolution, component_info, tile_ctx, storage)?;
        }
    }

    Ok(())
}

fn decode_sub_band_bitplanes(
    sub_band_idx: usize,
    resolution: u8,
    component_info: &ComponentInfo,
    tile_ctx: &mut TileDecodeContext,
    storage: &mut DecompositionStorage<'_>,
) -> Result<()> {
    let sub_band = &storage.sub_bands[sub_band_idx];

    let quantised =
        component_info.quantization_info.quantization_style != QuantizationStyle::NoQuantization;
    let irreversible = component_info.wavelet_transform() == WaveletTransform::Irreversible97;
    let dequantization_step = {
        if !quantised {
            1.0
        } else {
            let (exponent, mantissa) =
                component_info.exponent_mantissa(sub_band.sub_band_type, resolution)?;

            let r_b = {
                let log_gain = match sub_band.sub_band_type {
                    SubBandType::LowLow => 0,
                    SubBandType::LowHigh => 1,
                    SubBandType::HighLow => 1,
                    SubBandType::HighHigh => 2,
                };

                component_info.size_info.precision as u16 + log_gain
            };

            crate::interpreter::codec::jpx::math::pow2i(r_b as i32 - exponent as i32)
                * (1.0 + (mantissa as f32) / 2048.0)
        }
    };

    let num_bitplanes = {
        let (exponent, _) = component_info.exponent_mantissa(sub_band.sub_band_type, resolution)?;
        // Equations (E-2) and (H-3).
        let num_bitplanes = (component_info.quantization_info.guard_bits as u16)
            .checked_add(exponent)
            .and_then(|x| x.checked_sub(1))
            .and_then(|x| x.checked_add(component_info.roi_shift as u16))
            .ok_or(DecodingError::InvalidBitplaneCount)?;

        if num_bitplanes > MAX_BITPLANE_COUNT as u16 {
            bail!(DecodingError::TooManyBitplanes);
        }

        num_bitplanes as u8
    };

    for precinct in sub_band
        .precincts
        .clone()
        .map(|idx| &storage.precincts[idx])
    {
        for code_block in precinct
            .code_blocks
            .clone()
            .map(|idx| &storage.code_blocks[idx])
        {
            // Without coding passes, every coefficient stays zero, which the
            // coefficients already are.
            if code_block.number_of_coding_passes == 0 {
                continue;
            }

            bitplane::decode(
                code_block,
                sub_band.sub_band_type,
                num_bitplanes,
                &component_info.coding_style.parameters.code_block_style,
                tile_ctx,
                storage,
            )?;

            let x_offset = code_block.rect.x0 - sub_band.rect.x0;
            let y_offset = code_block.rect.y0 - sub_band.rect.y0;

            let base_store = &mut storage.coefficients[sub_band.coefficients.clone()];
            let mut base_idx =
                y_offset as usize * sub_band.rect.width() as usize + x_offset as usize;

            for (coefficients, coefficient_states) in
                tile_ctx.bit_plane_decode_context.coefficient_rows()
            {
                let out_row = &mut base_store[base_idx..];

                for ((output, coefficient), coefficient_state) in
                    out_row.iter_mut().zip(coefficients).zip(coefficient_states)
                {
                    *output = coefficient.reconstructed(
                        coefficient_state,
                        irreversible,
                        component_info.roi_shift,
                    );
                    *output *= dequantization_step;
                }

                base_idx += sub_band.rect.width() as usize;
            }
        }
    }

    Ok(())
}

fn apply_sign_shift(channel_data: &mut [ComponentData], component_infos: &[ComponentInfo]) {
    for (channel, component_info) in channel_data.iter_mut().zip(component_infos.iter()) {
        let offset = (1_u32 << (component_info.size_info.precision - 1)) as f32;
        let offset_v = F32x8::splat(offset);
        for chunk in channel.container.as_chunks_mut::<LANES>().0 {
            let v = F32x8::from_slice(chunk);
            (v + offset_v).store(chunk);
        }
    }
}

fn store<'a>(
    tile: &'a Tile<'a>,
    header: &Header,
    tile_ctx: &mut TileDecodeContext,
    channel_data: &mut ComponentData,
    component_info: &ComponentInfo,
) -> Result<()> {
    let idwt_output = &mut tile_ctx.idwt_output;

    let component_tile = ComponentTile::new(tile, component_info);
    let resolution_tile = ResolutionTile::new(
        component_tile,
        component_info
            .num_resolution_levels()
            .saturating_sub(1)
            .saturating_sub(header.skipped_resolution_levels),
    );

    // Resolution levels can be empty (B-14), in which case there is nothing
    // to store.
    if idwt_output.rect.width() == 0 || idwt_output.rect.height() == 0 {
        return Ok(());
    }

    let (scale_x, scale_y) = (
        component_info.size_info.horizontal_resolution,
        component_info.size_info.vertical_resolution,
    );

    let (image_x_offset, image_y_offset) = (
        header.size_data.image_x_offset(),
        header.size_data.image_y_offset(),
    );

    if scale_x == 1 && scale_y == 1 {
        let skip_x = image_x_offset.saturating_sub(idwt_output.rect.x0);
        let skip_y = image_y_offset.saturating_sub(idwt_output.rect.y0);

        let input_row_iter = idwt_output
            .coefficients
            .chunks_exact(idwt_output.rect.width() as usize)
            .skip(skip_y as usize)
            .take(idwt_output.rect.height() as usize);

        let output_row_iter = channel_data
            .container
            .chunks_exact_mut(header.size_data.image_width() as usize)
            .skip(resolution_tile.rect.y0.saturating_sub(image_y_offset) as usize);

        for (input_row, output_row) in input_row_iter.zip(output_row_iter) {
            let Some(input_row) = input_row.get(skip_x as usize..) else {
                continue;
            };
            let Some(output_row) = output_row
                .get_mut(resolution_tile.rect.x0.saturating_sub(image_x_offset) as usize..)
                .and_then(|row| row.get_mut(..input_row.len()))
            else {
                continue;
            };

            output_row.copy_from_slice(input_row);
        }
    } else {
        // Positions on the reference grid are computed in 64 bits, where
        // upstream's 32-bit products overflow at the end of the grid.
        let image_width = u64::from(header.size_data.image_width());
        let image_height = u64::from(header.size_data.image_height());
        let (image_x_offset, image_y_offset) =
            (u64::from(image_x_offset), u64::from(image_y_offset));
        let (scale_x, scale_y) = (u64::from(scale_x), u64::from(scale_y));

        let x_shrink_factor = u64::from(header.size_data.x_shrink_factor);
        let y_shrink_factor = u64::from(header.size_data.y_shrink_factor);

        // Otherwise, copy sample by sample.
        let first_x = (tile.rect.x0 == header.size_data.image_area_x_offset)
            .then_some(resolution_tile.rect.x0);
        let first_y = (tile.rect.y0 == header.size_data.image_area_y_offset)
            .then_some(resolution_tile.rect.y0);

        for y in resolution_tile.rect.y0..resolution_tile.rect.y1 {
            let relative_y = y.saturating_sub(idwt_output.rect.y0) as usize;
            let reference_grid_y = if first_y == Some(y) {
                image_y_offset
            } else {
                (scale_y * u64::from(y)) / y_shrink_factor
            };
            let y_end = (scale_y * (u64::from(y) + 1)) / y_shrink_factor;

            for x in resolution_tile.rect.x0..resolution_tile.rect.x1 {
                let relative_x = x.saturating_sub(idwt_output.rect.x0) as usize;
                let reference_grid_x = if first_x == Some(x) {
                    image_x_offset
                } else {
                    (scale_x * u64::from(x)) / x_shrink_factor
                };
                let x_end = (scale_x * (u64::from(x) + 1)) / x_shrink_factor;

                let Some(&sample) = idwt_output
                    .coefficients
                    .get(relative_y * idwt_output.rect.width() as usize + relative_x)
                else {
                    continue;
                };

                for x_position in u64::max(reference_grid_x, image_x_offset)
                    ..u64::min(x_end, image_width + image_x_offset)
                {
                    for y_position in u64::max(reference_grid_y, image_y_offset)
                        ..u64::min(y_end, image_height + image_y_offset)
                    {
                        // Inside the image, whose sample count fits into `usize`.
                        let pos = ((y_position - image_y_offset) * image_width
                            + (x_position - image_x_offset))
                            as usize;

                        if let Some(value) = channel_data.container.get_mut(pos) {
                            *value = sample;
                        }
                    }
                }
            }
        }
    }

    Ok(())
}
