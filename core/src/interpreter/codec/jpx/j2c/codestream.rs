//! The main header of a codestream (ISO/IEC 15444-1, A.4 to A.9), adapted from
//! `hayro-jpeg2000`'s `j2c::codestream` module: image and tile sizes, coding styles,
//! quantisation, regions of interest, progression order changes and packed packet headers.

/// The marker codes (the second byte after 0xFF) the decoder handles.
pub(crate) mod markers;
pub(super) mod parameters;
mod segments;
pub(super) mod size;

pub(crate) use parameters::{
    CodeBlockStyle, CodingStyleComponent, CodingStyleDefault, ComponentInfo, ProgressionChange,
    ProgressionOrder, QuantizationInfo, QuantizationStyle, WaveletTransform,
};
pub(crate) use segments::{
    coc_marker, cod_marker, poc_marker, qcc_marker, qcd_marker, rgn_marker, skip_marker_segment,
};
use segments::{com_marker, ppm_marker, ppm_packets, tlm_marker};
pub(crate) use size::SizeData;
use size::size_marker;

use crate::interpreter::codec::jpx::error::{
    LimitError, MarkerError, Result, ValidationError, bail,
};
use crate::interpreter::codec::jpx::reader::BitReader;

const MAX_LAYER_COUNT: u8 = 32;
const MAX_RESOLUTION_COUNT: u8 = 32;
const MAX_PRECINCT_EXPONENT: u8 = 31;
/// Tile-part headers address tiles 0 to 65534 (A.4.2, `Isot`).
const MAX_TILE_COUNT: u32 = 65535;
/// One step size for the LL band and three per decomposition level (Table A.27); further
/// entries are never read.
const MAX_STEP_SIZE_COUNT: usize = 1 + 3 * MAX_RESOLUTION_COUNT as usize;

#[derive(Debug)]
pub(crate) struct Header {
    pub(crate) size_data: SizeData,
    pub(crate) global_coding_style: CodingStyleDefault,
    pub(crate) component_infos: Vec<ComponentInfo>,
    pub(crate) ppm_packets: Vec<PpmPacket>,
    pub(crate) progression_changes: Vec<ProgressionChange>,
    pub(crate) skipped_resolution_levels: u8,
}

#[derive(Debug, Clone)]
pub(crate) struct PpmMarkerData<'a> {
    pub(crate) sequence_idx: u8,
    pub(crate) data: &'a [u8],
}

/// The packed packet headers of a single tile-part.
pub(crate) type PpmPacket = Vec<u8>;

pub(crate) fn read_header<'a>(
    reader: &mut BitReader<'a>,
    target_resolution: Option<(u32, u32)>,
) -> Result<Header> {
    if reader.read_marker()? != markers::SIZ {
        bail!(MarkerError::Expected("SIZ"));
    }

    let mut size_data = size_marker(reader)?;

    // Upstream accepts more tiles, but no tile-part can refer to them; creating them would
    // only cost memory.
    if size_data.num_tiles()? > MAX_TILE_COUNT {
        bail!(LimitError::TooManyTiles);
    }

    // Uniform subsampling can leave no sample of the image area (B-2), which upstream decodes
    // into an empty image.
    if size_data.image_width() == 0 || size_data.image_height() == 0 {
        bail!(ValidationError::InvalidDimensions);
    }

    let mut cod = None;
    let mut qcd = None;

    let num_components = size_data.component_sizes.len() as u16;
    let mut cod_components = vec![None; num_components as usize];
    let mut qcd_components = vec![None; num_components as usize];
    let mut roi_shifts = vec![0; num_components as usize];
    let mut ppm_markers = vec![];
    let mut progression_changes = vec![];

    loop {
        match reader.peek_marker().ok_or(MarkerError::Invalid)? {
            markers::SOT => break,
            markers::COD => {
                reader.read_marker()?;
                cod = Some(cod_marker(reader).ok_or(MarkerError::ParseFailure("COD"))?);
            }
            markers::COC => {
                reader.read_marker()?;
                let (component_index, coc) =
                    coc_marker(reader, num_components).ok_or(MarkerError::ParseFailure("COC"))?;
                *cod_components
                    .get_mut(component_index as usize)
                    .ok_or(MarkerError::ParseFailure("COC"))? = Some(coc);
            }
            markers::QCD => {
                reader.read_marker()?;
                qcd = Some(qcd_marker(reader).ok_or(MarkerError::ParseFailure("QCD"))?);
            }
            markers::QCC => {
                reader.read_marker()?;
                let (component_index, qcc) =
                    qcc_marker(reader, num_components).ok_or(MarkerError::ParseFailure("QCC"))?;
                *qcd_components
                    .get_mut(component_index as usize)
                    .ok_or(MarkerError::ParseFailure("QCC"))? = Some(qcc);
            }
            markers::RGN => {
                reader.read_marker()?;
                let (component_index, roi_shift) =
                    rgn_marker(reader, num_components).ok_or(MarkerError::ParseFailure("RGN"))?;
                *roi_shifts
                    .get_mut(component_index as usize)
                    .ok_or(MarkerError::ParseFailure("RGN"))? = roi_shift;
            }
            markers::TLM => {
                reader.read_marker()?;
                tlm_marker(reader).ok_or(MarkerError::ParseFailure("TLM"))?;
            }
            markers::COM => {
                reader.read_marker()?;
                com_marker(reader).ok_or(MarkerError::ParseFailure("COM"))?;
            }
            markers::PPM => {
                reader.read_marker()?;
                ppm_markers.push(ppm_marker(reader).ok_or(MarkerError::ParseFailure("PPM"))?);
            }
            markers::POC => {
                reader.read_marker()?;
                progression_changes.extend(
                    poc_marker(reader, num_components).ok_or(MarkerError::ParseFailure("POC"))?,
                );
            }
            markers::CRG => {
                reader.read_marker()?;
                // Upstream ignores a truncated segment and reads on in the middle of it.
                skip_marker_segment(reader).ok_or(MarkerError::ParseFailure("CRG"))?;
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

    let cod = cod.ok_or(MarkerError::Missing("COD"))?;
    let qcd = qcd.ok_or(MarkerError::Missing("QCD"))?;

    let component_infos: Vec<ComponentInfo> = size_data
        .component_sizes
        .iter()
        .enumerate()
        .map(|(idx, csi)| ComponentInfo {
            size_info: *csi,
            coding_style: cod_components[idx]
                .clone()
                .map(|coc| coc.with_flags_of(&cod.component_parameters))
                .unwrap_or(cod.component_parameters.clone()),
            quantization_info: qcd_components[idx].clone().unwrap_or(qcd.clone()),
            roi_shift: roi_shifts[idx],
        })
        .collect();

    // Components can have different number of resolution levels. In that case, we
    // can only skip as many resolution levels as the component with the smallest
    // number of resolution levels.
    let min_num_resolution_levels = component_infos
        .iter()
        .map(|c| c.num_resolution_levels())
        .min()
        .unwrap_or(1);
    let skipped_resolution_levels =
        if let Some((target_width, target_height)) = target_resolution {
            let width_log = size_data
                .image_width()
                .checked_div(target_width)
                .and_then(|v| v.checked_ilog2())
                .unwrap_or(0);
            let height_log = size_data
                .image_height()
                .checked_div(target_height)
                .and_then(|v| v.checked_ilog2())
                .unwrap_or(0);

            width_log.min(height_log) as u8
        } else {
            0
        }
        .min(min_num_resolution_levels - 1);

    // If the user defined a maximum resolution level that is lower than the
    // maximum available one, the final image needs to be shrinked further.
    size_data.x_resolution_shrink_factor *= 1 << skipped_resolution_levels;
    size_data.y_resolution_shrink_factor *= 1 << skipped_resolution_levels;

    let ppm_packets = ppm_packets(ppm_markers).ok_or(MarkerError::ParseFailure("PPM"))?;

    let header = Header {
        size_data,
        global_coding_style: cod.clone(),
        component_infos,
        ppm_packets,
        progression_changes,
        skipped_resolution_levels,
    };

    validate(&header)?;

    Ok(header)
}

fn validate(header: &Header) -> Result<()> {
    for info in &header.component_infos {
        let max_resolution_idx = info.coding_style.parameters.num_resolution_levels - 1;
        let quantization_style = info.quantization_info.quantization_style;
        let num_precinct_exponents = info.quantization_info.step_sizes.len();

        if num_precinct_exponents == 0 {
            bail!(ValidationError::MissingPrecinctExponents);
        } else if matches!(
            quantization_style,
            QuantizationStyle::NoQuantization | QuantizationStyle::ScalarExpounded
        ) {
            // Must cover the largest index accessed in `exponent_mantissa`.
            if max_resolution_idx == 0 {
                if num_precinct_exponents == 0 {
                    bail!(ValidationError::InsufficientExponents);
                }
            } else if 1 + (max_resolution_idx as usize - 1) * 3 + 2 >= num_precinct_exponents {
                bail!(ValidationError::InsufficientExponents);
            }
        }
    }

    Ok(())
}
