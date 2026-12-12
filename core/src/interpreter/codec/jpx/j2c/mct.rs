//! The inverse multi-component transforms (ISO/IEC 15444-1, G.2 and G.3), adapted from
//! `hayro-jpeg2000`'s `j2c::mct` module: the reversible (RCT) and irreversible (ICT) colour
//! transforms of the first three components.

use super::ComponentData;
use super::codestream::{ComponentInfo, WaveletTransform};
use super::rect::IntRect;
use crate::interpreter::codec::jpx::error::{ColorError, Result, bail};
use crate::interpreter::codec::jpx::math::{F32x8, LANES};

/// Apply the inverse multi-component transform, as specified in G.2 and G.3.
///
/// Transforms the whole image, or with `region` only the rows of that rectangle in an image
/// of the given width, for tiles whose coding parameters differ from the others.
pub(crate) fn apply_inverse(
    components: &mut [ComponentData],
    component_infos: &[ComponentInfo],
    region: Option<(IntRect, u32)>,
) -> Result<()> {
    // Fewer than three components cannot be transformed; they are left as they are.
    let ([s0, s1, s2, ..], [i0, i1, i2, ..]) = (components, component_infos) else {
        return Ok(());
    };

    let transform = i0.wavelet_transform();

    if transform != i1.wavelet_transform() || i1.wavelet_transform() != i2.wavelet_transform() {
        bail!(ColorError::Mct);
    }

    if s0.container.len() != s1.container.len() || s1.container.len() != s2.container.len() {
        bail!(ColorError::Mct);
    }

    let Some((rect, image_width)) = region else {
        // The buffers are padded to a multiple of the lanes, so the chunks cover every sample.
        apply_inner(
            transform,
            &mut s0.container,
            &mut s1.container,
            &mut s2.container,
        );

        return Ok(());
    };

    // Each row of the region gets its own padded copy, so that it is transformed with the
    // same chunked formulas as the whole image.
    let width = rect.width() as usize;
    let mut rows = [
        vec![0.0; width.next_multiple_of(LANES)],
        vec![0.0; width.next_multiple_of(LANES)],
        vec![0.0; width.next_multiple_of(LANES)],
    ];
    for y in rect.y0..rect.y1 {
        let start = y as usize * image_width as usize + rect.x0 as usize;
        let range = start..start + width;
        let channels = [&mut s0.container, &mut s1.container, &mut s2.container];

        for (row, channel) in rows.iter_mut().zip(&channels) {
            let Some(samples) = channel.get(range.clone()) else {
                bail!(ColorError::Mct);
            };
            row[..width].copy_from_slice(samples);
        }

        let [r0, r1, r2] = &mut rows;
        apply_inner(transform, r0, r1, r2);

        for (row, channel) in rows.iter().zip(channels) {
            channel[range.clone()].copy_from_slice(&row[..width]);
        }
    }

    Ok(())
}

fn apply_inner(transform: WaveletTransform, s0: &mut [f32], s1: &mut [f32], s2: &mut [f32]) {
    match transform {
        // Irreversible MCT, specified in G.3.
        WaveletTransform::Irreversible97 => {
            for ((y0, y1), y2) in s0
                .as_chunks_mut::<LANES>()
                .0
                .iter_mut()
                .zip(s1.as_chunks_mut::<LANES>().0)
                .zip(s2.as_chunks_mut::<LANES>().0)
            {
                let y_0 = F32x8::from_slice(y0);
                let y_1 = F32x8::from_slice(y1);
                let y_2 = F32x8::from_slice(y2);

                let i0 = y_2.mul_add(F32x8::splat(1.402), y_0);
                let i1 = y_2.mul_add(
                    F32x8::splat(-0.71414),
                    y_1.mul_add(F32x8::splat(-0.34413), y_0),
                );
                let i2 = y_1.mul_add(F32x8::splat(1.772), y_0);

                i0.store(y0);
                i1.store(y1);
                i2.store(y2);
            }
        }
        // Reversible MCT, specified in G.2.
        WaveletTransform::Reversible53 => {
            for ((y0, y1), y2) in s0
                .as_chunks_mut::<LANES>()
                .0
                .iter_mut()
                .zip(s1.as_chunks_mut::<LANES>().0)
                .zip(s2.as_chunks_mut::<LANES>().0)
            {
                let y_0 = F32x8::from_slice(y0);
                let y_1 = F32x8::from_slice(y1);
                let y_2 = F32x8::from_slice(y2);

                let i1 = y_0 - ((y_2 + y_1) * 0.25).floor();
                let i0 = y_2 + i1;
                let i2 = y_1 + i1;

                i0.store(y0);
                i1.store(y1);
                i2.store(y2);
            }
        }
    }
}
