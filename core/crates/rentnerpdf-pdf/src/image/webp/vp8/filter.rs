//! VP8 in-loop deblocking (RFC 6386 §15).

use super::{Plane, clamp};

#[derive(Clone, Copy)]
pub(super) struct Filter {
    pub(super) level: i32,
    pub(super) sharpness: i32,
    pub(super) simple: bool,
}

impl Filter {
    pub(super) fn plane(self, plane: &mut Plane, x: usize, y: usize, size: usize, inner: bool) {
        let interior = if self.sharpness == 0 {
            self.level
        } else {
            (self.level >> if self.sharpness > 4 { 2 } else { 1 }).min(9 - self.sharpness)
        }
        .max(1);
        let edge = Edge {
            simple: self.simple,
            interior,
            limit: 2 * self.level + interior,
            variance: if self.level >= 40 {
                2
            } else {
                i32::from(self.level >= 15)
            },
        };
        let stride = plane.stride;
        let pixels = &mut plane.pixels;
        let origin = y * stride + x;
        let outer = Edge {
            limit: edge.limit + 4,
            ..edge
        };
        if x != 0 {
            outer.line(pixels, origin, 1, stride, size, true);
        }
        if inner {
            for offset in (4..size).step_by(4) {
                edge.line(pixels, origin + offset, 1, stride, size, false);
            }
        }
        if y != 0 {
            outer.line(pixels, origin, stride, 1, size, true);
        }
        if inner {
            for offset in (4..size).step_by(4) {
                edge.line(pixels, origin + offset * stride, stride, 1, size, false);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Edge {
    simple: bool,
    interior: i32,
    limit: i32,
    variance: i32,
}

impl Edge {
    fn line(
        self,
        pixels: &mut [u8],
        origin: usize,
        across: usize,
        along: usize,
        len: usize,
        outer: bool,
    ) {
        for i in 0..len {
            let at = origin + i * along;
            let [p1, p0, q0, q1] =
                [at - 2 * across, at - across, at, at + across].map(|i| i32::from(pixels[i]));
            if 2 * (p0 - q0).abs() + (p1 - q1).abs() / 2 > self.limit {
                continue;
            }

            let high_variance = (p1 - p0).abs() > self.variance || (q1 - q0).abs() > self.variance;
            if !self.simple {
                let [p3, p2, q2, q3] = [
                    at - 4 * across,
                    at - 3 * across,
                    at + 2 * across,
                    at + 3 * across,
                ]
                .map(|i| i32::from(pixels[i]));
                if [p3 - p2, p2 - p1, p1 - p0, q1 - q0, q2 - q1, q3 - q2]
                    .into_iter()
                    .any(|d| d.abs() > self.interior)
                {
                    continue;
                }
            }

            let delta = 3 * (q0 - p0);
            let wide = self.simple || high_variance || outer;
            let adjustment = (delta + if wide { signed(p1 - q1) } else { 0 }).clamp(-128, 127);
            if outer && !self.simple && !high_variance {
                for (offset, weight) in [27, 18, 9].into_iter().enumerate() {
                    let before = at - (offset + 1) * across;
                    let after = at + offset * across;
                    let amount = (adjustment * weight + 63) >> 7;
                    pixels[before] = clamp(i32::from(pixels[before]) + amount);
                    pixels[after] = clamp(i32::from(pixels[after]) - amount);
                }
            } else {
                let lower = signed(adjustment + 3) >> 3;
                let upper = signed(adjustment + 4) >> 3;
                pixels[at - across] = clamp(p0 + lower);
                pixels[at] = clamp(q0 - upper);
                if !self.simple && !high_variance {
                    let amount = (upper + 1) >> 1;
                    pixels[at - 2 * across] = clamp(p1 + amount);
                    pixels[at + across] = clamp(q1 - amount);
                }
            }
        }
    }
}

fn signed(value: i32) -> i32 {
    value.clamp(-128, 127)
}
