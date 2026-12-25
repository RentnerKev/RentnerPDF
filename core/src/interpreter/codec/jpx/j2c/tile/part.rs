//! Tile-parts: their headers, the overrides in them and their data
//! (ISO/IEC 15444-1, A.4.2 and A.6), adapted from `hayro-jpeg2000`'s `j2c::tile`
//! module.

use std::borrow::Cow;

use super::{MergedTilePart, SeparatedTilePart, Tile, TilePart};
use crate::interpreter::codec::jpx::error::{
    MarkerError, Result, TileError, ValidationError, bail,
};
use crate::interpreter::codec::jpx::j2c::codestream;
use crate::interpreter::codec::jpx::j2c::codestream::{
    CodingStyleComponent, CodingStyleDefault, ComponentInfo, Header, QuantizationInfo, markers,
    skip_marker_segment,
};
use crate::interpreter::codec::jpx::j2c::memory::MemoryBudget;
use crate::interpreter::codec::jpx::reader::BitReader;

/// The coding style, quantization and region of interest markers of a tile-part header.
///
/// They are applied once the header is read, in the precedence of A.6: the COD marker of a
/// tile before its COC markers and its QCD marker before its QCC markers, whatever their
/// order in the header. Upstream applies each marker as it comes, so there a COD marker after
/// a COC marker overrides it.
#[derive(Default)]
struct TileOverrides {
    cod: Option<CodingStyleDefault>,
    cocs: Vec<(usize, CodingStyleComponent)>,
    qcd: Option<QuantizationInfo>,
    qccs: Vec<(usize, QuantizationInfo)>,
    roi_shifts: Vec<(usize, u8)>,
}

impl TileOverrides {
    fn apply(
        self,
        tile: &mut Tile<'_>,
        main_header: &Header,
        budget: &mut MemoryBudget,
    ) -> Result<()> {
        if self.cod.is_none()
            && self.cocs.is_empty()
            && self.qcd.is_none()
            && self.qccs.is_empty()
            && self.roi_shifts.is_empty()
        {
            return Ok(());
        }

        if let Cow::Borrowed(infos) = &tile.component_infos {
            // The tile gets its own copy of the parameters of every component.
            budget.retain::<ComponentInfo>(infos.len() as u64)?;
            budget.retain::<u8>(infos.iter().map(ComponentInfo::heap_size).sum())?;
        }
        let infos = tile.component_infos.to_mut();

        if let Some(cod) = &self.cod {
            tile.mct = cod.mct;
            tile.num_layers = cod.num_layers;
            tile.progression_order = cod.progression_order;

            // The COD marker of a tile replaces all coding parameters of the main header,
            // including the SOP and EPH flags, which upstream combines with a bitwise or.
            for component in infos.iter_mut() {
                component.coding_style = cod.component_parameters.clone();
            }
        }

        let cod = self
            .cod
            .as_ref()
            .unwrap_or(&main_header.global_coding_style);
        for (component_index, coc) in self.cocs {
            if let Some(info) = infos.get_mut(component_index) {
                info.coding_style = coc.with_flags_of(&cod.component_parameters);
            }
        }

        if let Some(qcd) = &self.qcd {
            for component_info in infos.iter_mut() {
                component_info.quantization_info = qcd.clone();
            }
        }

        for (component_index, qcc) in self.qccs {
            if let Some(info) = infos.get_mut(component_index) {
                info.quantization_info = qcc;
            }
        }

        for (component_index, roi_shift) in self.roi_shifts {
            if let Some(info) = infos.get_mut(component_index) {
                info.roi_shift = roi_shift;
            }
        }

        Ok(())
    }
}

pub(super) fn parse_tile_part<'a>(
    reader: &mut BitReader<'a>,
    main_header: &'a Header,
    tiles: &mut [Tile<'a>],
    tile_part_idx: usize,
    budget: &mut MemoryBudget,
) -> Result<()> {
    if reader.read_marker()? != markers::SOT {
        bail!(MarkerError::Expected("SOT"));
    }

    let tile_part_header = sot_marker(reader).ok_or(MarkerError::ParseFailure("SOT"))?;

    if tile_part_header.tile_index as u32 >= main_header.size_data.num_tiles()? {
        bail!(TileError::InvalidIndex);
    }

    let data_len = if tile_part_header.tile_part_length == 0 {
        reader.tail().map(|d| d.len()).unwrap_or(0)
    } else {
        // Psot includes the 12-byte SOT marker segment.
        (tile_part_header.tile_part_length as usize)
            .checked_sub(12)
            .ok_or(TileError::Invalid)?
    };

    let start = reader.offset();

    let tile = tiles
        .get_mut(tile_part_header.tile_index as usize)
        .ok_or(TileError::InvalidIndex)?;

    let mut ppt_headers = vec![];
    let mut overrides = TileOverrides::default();

    let has_data = read_tile_part_header(
        reader,
        main_header,
        start..start.saturating_add(data_len),
        tile,
        &mut overrides,
        &mut ppt_headers,
    )?;
    overrides.apply(tile, main_header, budget)?;

    if !has_data {
        return Ok(());
    }

    let remaining_bytes = if let Some(len) = data_len.checked_sub(reader.offset() - start) {
        len
    } else {
        return Ok(());
    };

    ppt_headers.sort_by_key(|p1| p1.sequence_idx);
    let mut headers: Vec<_> = ppt_headers.iter().map(|i| BitReader::new(i.data)).collect();

    if let Some(ppm_marker) = main_header.ppm_packets.get(tile_part_idx) {
        headers.push(BitReader::new(ppm_marker));
    }

    let data = match reader.read_bytes(remaining_bytes) {
        Some(data) => data,
        // Use the remaining data if the tile-part is longer than the file.
        None => {
            let data = reader.tail().ok_or(TileError::Invalid)?;
            reader.jump_to_end();
            data
        }
    };

    let tile_part = if !headers.is_empty() {
        TilePart::Separated(SeparatedTilePart {
            headers,
            active_header_reader: 0,
            body: BitReader::new(data),
        })
    } else {
        TilePart::Merged(MergedTilePart {
            data: BitReader::new(data),
        })
    };

    tile.tile_parts.push(tile_part);

    Ok(())
}

/// Read the markers of a tile-part header, which spans `range` of the codestream, up to its
/// SOD marker. Returns whether the tile-part continues with data.
fn read_tile_part_header<'a>(
    reader: &mut BitReader<'a>,
    main_header: &Header,
    range: std::ops::Range<usize>,
    tile: &mut Tile<'a>,
    overrides: &mut TileOverrides,
    ppt_headers: &mut Vec<PptMarkerData<'a>>,
) -> Result<bool> {
    let num_components = tile.component_infos.len();
    let csiz = num_components as u16;
    let component = |index: u16| {
        let index = usize::from(index);
        if index < num_components {
            Ok(index)
        } else {
            Err(ValidationError::InvalidComponentMetadata)
        }
    };

    loop {
        // Some files have tile-parts without an SOD marker.
        if reader.offset() >= range.end {
            return Ok(false);
        }

        let Some(marker) = reader.peek_marker() else {
            return Ok(false);
        };

        match marker {
            markers::SOD => {
                reader.read_marker()?;
                return Ok(true);
            }
            // COD, COC, QCD and QCC should only be used in the _first_
            // tile-part header, if they appear at all.
            markers::COD => {
                reader.read_marker()?;
                let cod = codestream::cod_marker(reader).ok_or(MarkerError::ParseFailure("COD"))?;
                overrides.cod = Some(cod);
            }
            markers::COC => {
                reader.read_marker()?;
                let (component_index, coc) =
                    codestream::coc_marker(reader, csiz).ok_or(MarkerError::ParseFailure("COC"))?;
                overrides.cocs.push((component(component_index)?, coc));
            }
            markers::QCD => {
                reader.read_marker()?;
                let qcd = codestream::qcd_marker(reader).ok_or(MarkerError::ParseFailure("QCD"))?;
                overrides.qcd = Some(qcd);
            }
            markers::QCC => {
                reader.read_marker()?;
                let (component_index, qcc) =
                    codestream::qcc_marker(reader, csiz).ok_or(MarkerError::ParseFailure("QCC"))?;
                overrides.qccs.push((component(component_index)?, qcc));
            }
            markers::EOC => return Ok(true),
            markers::PPT => {
                if !main_header.ppm_packets.is_empty() {
                    bail!(TileError::PpmPptConflict);
                }

                reader.read_marker()?;
                ppt_headers.push(ppt_marker(reader).ok_or(MarkerError::ParseFailure("PPT"))?);
            }
            markers::RGN => {
                reader.read_marker()?;
                let (component_index, roi_shift) =
                    codestream::rgn_marker(reader, csiz).ok_or(MarkerError::ParseFailure("RGN"))?;
                overrides
                    .roi_shifts
                    .push((component(component_index)?, roi_shift));
            }
            markers::POC => {
                reader.read_marker()?;
                tile.progression_changes.extend(
                    codestream::poc_marker(reader, csiz).ok_or(MarkerError::ParseFailure("POC"))?,
                );
            }
            markers::PLT => {
                // Can be inferred ourselves.
                reader.read_marker()?;
                skip_marker_segment(reader).ok_or(MarkerError::ParseFailure("PLT"))?;
            }
            markers::COM => {
                reader.read_marker()?;
                skip_marker_segment(reader).ok_or(MarkerError::ParseFailure("COM"))?;
            }
            (0x30..=0x3F) => {
                // "All markers with the marker code between 0xFF30 and 0xFF3F
                // have no marker segment parameters. They shall be skipped by
                // the decoder."
                reader.read_marker()?;
            }
            _ => {
                bail!(MarkerError::Unsupported);
            }
        }
    }
}

struct TilePartHeader {
    tile_index: u16,
    tile_part_length: u32,
}

struct PptMarkerData<'a> {
    data: &'a [u8],
    sequence_idx: u8,
}

/// PPT marker (A.7.5).
fn ppt_marker<'a>(reader: &mut BitReader<'a>) -> Option<PptMarkerData<'a>> {
    let length = reader.read_u16()?.checked_sub(2)?;
    let header_len = length.checked_sub(1)?;
    let sequence_idx = reader.read_byte()?;
    Some(PptMarkerData {
        data: reader.read_bytes(header_len as usize)?,
        sequence_idx,
    })
}

/// SOT marker (A.4.2).
fn sot_marker(reader: &mut BitReader<'_>) -> Option<TilePartHeader> {
    // Length.
    let _ = reader.read_u16()?;

    let tile_index = reader.read_u16()?;
    let tile_part_length = reader.read_u32()?;

    // We infer those ourselves.
    let _tile_part_index = reader.read_byte()? as u16;
    let _num_tile_parts = reader.read_byte()?;

    Some(TilePartHeader {
        tile_index,
        tile_part_length,
    })
}
