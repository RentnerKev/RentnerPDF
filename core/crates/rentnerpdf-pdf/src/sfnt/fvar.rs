//! The `fvar` table: the variation axes, and the normalization of user
//! coordinates into a [`Location`].

use super::avar::Avar;
use super::fixed::{F2Dot14, Fixed};
use super::read::{bytes, field};
use super::variations::DeltaSetIndex;
use super::{ReadError, Tag};

/// The `fvar` table.
#[derive(Clone, Copy)]
pub(crate) struct Fvar<'a>(&'a [u8]);

/// The size of an axis record.
const AXIS_RECORD: usize = 20;

impl<'a> Fvar<'a> {
    /// version, axesArrayOffset, reserved, axisCount, axisSize,
    /// instanceCount and instanceSize.
    const SIZE: usize = 16;

    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The number of axes that the header states.
    pub(crate) fn axis_count(&self) -> u16 {
        field(self.0, 8)
    }

    /// The axis records: all of them, or none if they do not fit the table
    /// (the axis size of the header is not used).
    pub(super) fn axes(self) -> impl ExactSizeIterator<Item = Axis> + 'a {
        let offset: u16 = field(self.0, 4);
        let data = match offset {
            0 => &[],
            offset => self.0.get(usize::from(offset)..).unwrap_or_default(),
        };
        let records = bytes(data, 0, usize::from(self.axis_count()), AXIS_RECORD);
        let (records, _) = records.as_chunks::<AXIS_RECORD>();
        records.iter().map(|record| Axis {
            tag: Tag::new(&[record[0], record[1], record[2], record[3]]),
            min: Fixed::from_bits(field(record, 4)),
            default: Fixed::from_bits(field(record, 8)),
            max: Fixed::from_bits(field(record, 12)),
        })
    }

    /// Normalizes the user coordinates for each axis as `read-fonts`'
    /// `Fvar::user_to_normalized` does: every setting applies to all axes
    /// with its tag, later settings win, the `avar` segment maps and (in
    /// version 2) deltas apply, and the result is rounded to 2.14.
    fn user_to_normalized(
        &self,
        avar: Option<&Avar<'_>>,
        user_coords: impl IntoIterator<Item = (Tag, Fixed)>,
        normalized: &mut [F2Dot14],
    ) {
        normalized.fill(F2Dot14::ZERO);
        let axes: Vec<Axis> = self.axes().collect();
        let len = axes.len().min(normalized.len());
        let normalized = &mut normalized[..len];
        let mut coords = vec![Fixed::ZERO; len];
        for (tag, value) in user_coords {
            for (axis, coord) in axes.iter().zip(coords.iter_mut()) {
                if axis.tag == tag {
                    *coord = axis.normalize(value);
                }
            }
        }
        if let Some(avar) = avar {
            for (i, coord) in coords.iter_mut().enumerate() {
                if let Some(Ok(map)) = avar.segment_map(i) {
                    *coord = map.apply(*coord);
                }
            }
        }
        let to_normalized = |normalized: &mut [F2Dot14], coords: &[Fixed]| {
            for (target, coord) in normalized.iter_mut().zip(coords) {
                *target = coord.to_f2dot14();
            }
        };
        let Some(avar) = avar.filter(|avar| !avar.is_version_1_0()) else {
            to_normalized(normalized, &coords);
            return;
        };
        let coords_2dot14: Vec<F2Dot14> = coords.iter().map(|coord| coord.to_f2dot14()).collect();
        if let Some(Ok(store)) = avar.var_store() {
            let index_map = avar.axis_index_map();
            for (i, coord) in coords.iter_mut().enumerate() {
                let index = if let Some(Ok(map)) = &index_map {
                    match map.get(i as u32) {
                        Ok(index) => index,
                        Err(_) => continue,
                    }
                } else {
                    DeltaSetIndex {
                        outer: 0,
                        inner: i as u16,
                    }
                };
                if let Ok(delta) = store.compute_float_delta(index, &coords_2dot14) {
                    let delta = round_f64_to_i32(delta * 4.0);
                    *coord = Fixed::from_bits(coord.to_bits().wrapping_add(delta))
                        .clamp(Fixed::NEG_ONE, Fixed::ONE);
                }
            }
        }
        to_normalized(normalized, &coords);
    }
}

/// Rounds to nearest with halves away from 0; saturates.
fn round_f64_to_i32(value: f64) -> i32 {
    if value >= 0.0 {
        (value + 0.5) as i32
    } else {
        (value - 0.5) as i32
    }
}

/// A variation axis and its range in user coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    tag: Tag,
    min: Fixed,
    default: Fixed,
    max: Fixed,
}

impl Axis {
    /// The four-byte axis tag.
    pub fn tag(&self) -> Tag {
        self.tag
    }

    /// The minimum coordinate.
    pub fn min_value(&self) -> f32 {
        self.min.to_f32()
    }

    /// The default coordinate.
    pub fn default_value(&self) -> f32 {
        self.default.to_f32()
    }

    /// The maximum coordinate.
    pub fn max_value(&self) -> f32 {
        self.max.to_f32()
    }

    /// The user coordinate `value` normalized to the range from -1 to 1:
    /// clamped to the axis range and scaled on either side of the default.
    fn normalize(&self, value: Fixed) -> Fixed {
        let max = self.max.max(self.min);
        let value = value.clamp(self.min, max);
        let value = match value.cmp(&self.default) {
            std::cmp::Ordering::Less => {
                -(self.default.saturating_sub(value) / self.default.saturating_sub(self.min))
            }
            std::cmp::Ordering::Greater => {
                value.saturating_sub(self.default) / max.saturating_sub(self.default)
            }
            std::cmp::Ordering::Equal => Fixed::ZERO,
        };
        value.clamp(Fixed::NEG_ONE, Fixed::ONE)
    }
}

/// A location in the design space of a variable font: one normalized
/// coordinate per axis of `fvar`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Location {
    coords: Vec<F2Dot14>,
}

impl Location {
    /// A location from normalized coordinates, one per axis.
    pub fn new(coords: Vec<F2Dot14>) -> Self {
        Self { coords }
    }

    /// The normalized coordinates, one per axis.
    pub fn coords(&self) -> &[F2Dot14] {
        &self.coords
    }

    /// Whether the location is the default instance: no axes, or every
    /// coordinate 0.
    pub fn is_default(&self) -> bool {
        self.coords.iter().all(|coord| *coord == F2Dot14::ZERO)
    }

    /// The coordinates, or none at the default location, which variations
    /// then skip.
    pub(crate) fn effective_coords(&self) -> &[F2Dot14] {
        if self.is_default() { &[] } else { &self.coords }
    }
}

/// The location for the user coordinates of `settings` (axis tag and value)
/// as `skrifa`'s `AxisCollection::location` computes it: one coordinate per
/// axis that the `fvar` header states, all 0 without `fvar`.
pub(super) fn location(
    fvar: Option<Fvar<'_>>,
    avar: Option<Avar<'_>>,
    settings: impl IntoIterator<Item = (Tag, f32)>,
) -> Location {
    let Some(fvar) = fvar else {
        return Location::default();
    };
    let mut coords = vec![F2Dot14::ZERO; usize::from(fvar.axis_count())];
    fvar.user_to_normalized(
        avar.as_ref(),
        settings
            .into_iter()
            .map(|(tag, value)| (tag, Fixed::from_f64(f64::from(value)))),
        &mut coords,
    );
    Location { coords }
}
