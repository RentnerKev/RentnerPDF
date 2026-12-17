use super::super::fixed::Point;
use super::graphics::{
    HintPoint, ON_CURVE, TOUCH_X, TOUCH_Y, Vector, difference, mul_div, shifted,
};
use super::{InvalidProgram, Machine, Result};

#[derive(Clone, Copy, PartialEq, Eq)]
struct PointRef {
    zone: u8,
    index: usize,
}

impl Machine<'_> {
    fn reference(&self, zone: usize, index: usize) -> PointRef {
        PointRef {
            zone: self.state.graphics.zones[zone],
            index,
        }
    }

    fn pop_point(&mut self, zone: usize) -> Result<PointRef> {
        let index = self.index()?;
        Ok(self.reference(zone, index))
    }

    fn point(&self, at: PointRef) -> Result<HintPoint> {
        let data = if at.zone == 0 {
            self.state.twilight.as_slice()
        } else {
            &*self.glyph
        };
        data.get(at.index).copied().ok_or(InvalidProgram)
    }

    fn point_mut(&mut self, at: PointRef) -> Result<&mut HintPoint> {
        let data = if at.zone == 0 {
            self.state.twilight.as_mut_slice()
        } else {
            &mut *self.glyph
        };
        data.get_mut(at.index).ok_or(InvalidProgram)
    }

    fn repeat_count(&mut self) -> Result<usize> {
        let count = std::mem::replace(&mut self.state.graphics.repeat, 1);
        self.charge(count)?;
        Ok(count)
    }

    fn move_by(&mut self, at: PointRef, distance: i32) -> Result<()> {
        let graphics = &self.state.graphics;
        self.shift_by(
            at,
            graphics.freedom.shift(graphics.projection, distance),
            true,
        )
    }

    fn shift_by(&mut self, at: PointRef, offset: Point<i32>, touch: bool) -> Result<()> {
        let touched = if touch {
            self.state.graphics.freedom.touched()
        } else {
            0
        };
        let point = self.point_mut(at)?;
        point.current = shifted(point.current, offset);
        point.flags |= touched;
        Ok(())
    }

    fn distance(&self, first: PointRef, second: PointRef, original: bool) -> Result<i32> {
        let first = self.point(first)?;
        let second = self.point(second)?;
        let graphics = &self.state.graphics;
        Ok(if original {
            graphics
                .dual
                .projection(difference(second.original, first.original))
        } else {
            graphics
                .projection
                .projection(difference(second.current, first.current))
        })
    }

    pub(super) fn line_vector(&mut self, opcode: u8) -> Result<()> {
        let first = self.pop_point(2)?;
        let second = self.pop_point(1)?;
        let first = self.point(first)?;
        let second = self.point(second)?;
        let vector = |a, b| {
            let diff = difference(b, a);
            Vector::unit(diff.x, diff.y, opcode & 1 != 0)
        };
        let current = vector(first.current, second.current);
        match opcode {
            0x06 | 0x07 => {
                self.state.graphics.projection = current;
                self.state.graphics.dual = current;
            }
            0x08 | 0x09 => self.state.graphics.freedom = current,
            _ => {
                self.state.graphics.dual = vector(first.original, second.original);
                self.state.graphics.projection = current;
            }
        }
        Ok(())
    }

    pub(super) fn point_instruction(&mut self, opcode: u8) -> Result<()> {
        match opcode {
            0x0F => self.intersection(),
            0x27 => {
                let b = self.pop_point(1)?;
                let a = self.pop_point(0)?;
                let delta = self.distance(a, b, false)? / 2;
                self.move_by(a, delta)?;
                self.move_by(b, -delta)
            }
            0x29 => {
                let at = self.pop_point(0)?;
                let mask = self.state.graphics.freedom.touched();
                self.point_mut(at)?.flags &= !mask;
                Ok(())
            }
            0x2E | 0x2F => self.move_absolute(opcode & 1 != 0, None),
            0x30 | 0x31 => self.interpolate_untouched(opcode & 1 != 0),
            0x32..=0x38 => self.shift_points(opcode),
            0x39 => self.interpolate_points(),
            0x3A | 0x3B => self.move_relative(opcode, None, true),
            0x3C => {
                let rp = self.reference(0, self.state.graphics.reference[0]);
                for _ in 0..self.repeat_count()? {
                    let at = self.pop_point(1)?;
                    self.move_by(at, self.distance(at, rp, false)?)?;
                }
                Ok(())
            }
            0x3E | 0x3F => {
                let index = self.index()?;
                let value = *self.state.cvt.get(index).ok_or(InvalidProgram)?;
                self.move_absolute(opcode & 1 != 0, Some(value))
            }
            0x46 | 0x47 => {
                let at = self.pop_point(2)?;
                let point = self.point(at)?;
                let graphics = &self.state.graphics;
                let axis = if opcode & 1 == 0 {
                    graphics.projection
                } else {
                    graphics.dual
                };
                let point = if opcode & 1 == 0 {
                    point.current
                } else {
                    point.original
                };
                self.push(axis.projection(point))
            }
            0x48 => {
                let target = self.pop()?;
                let at = self.pop_point(2)?;
                let distance = self
                    .state
                    .graphics
                    .projection
                    .projection(self.point(at)?.current);
                self.move_by(at, target.wrapping_sub(distance))?;
                if at.zone == 0 {
                    let point = self.point_mut(at)?;
                    point.original = point.current;
                }
                Ok(())
            }
            0x49 | 0x4A => {
                let b = self.pop_point(1)?;
                let a = self.pop_point(0)?;
                // From the point on top of the stack to the one below it.
                self.push(self.distance(b, a, opcode == 0x4A)?)
            }
            0x5D | 0x71..=0x75 => self.delta(opcode),
            0x80 => {
                for _ in 0..self.repeat_count()? {
                    let index = self.index()?;
                    self.glyph.get_mut(index).ok_or(InvalidProgram)?.flags ^= ON_CURVE;
                }
                Ok(())
            }
            0x81 | 0x82 => {
                let hi = self.index()?;
                let lo = self.index()?;
                let points = self.glyph.get_mut(lo..=hi).ok_or(InvalidProgram)?;
                for point in points {
                    point.flags = (point.flags & !ON_CURVE) | u8::from(opcode == 0x81);
                }
                self.charge(hi.saturating_sub(lo) + 1)
            }
            0xC0..=0xDF => self.move_relative(opcode, None, false),
            0xE0..=0xFF => {
                // A zero in this one-based selector (CVT index -1) denotes a
                // distance of zero without accessing the control value table.
                let cvt = self.pop()?;
                let value = if cvt == -1 {
                    0
                } else {
                    *self
                        .state
                        .cvt
                        .get(usize::try_from(cvt).map_err(|_| InvalidProgram)?)
                        .ok_or(InvalidProgram)?
                };
                self.move_relative(opcode, Some(value), false)
            }
            _ => Err(InvalidProgram),
        }
    }

    fn move_absolute(&mut self, round: bool, cvt: Option<i32>) -> Result<()> {
        let at = self.pop_point(0)?;
        let projection = self.state.graphics.projection;
        if let Some(distance) = cvt
            && at.zone == 0
        {
            let value = self.state.graphics.freedom.scale(distance);
            let point = self.point_mut(at)?;
            point.current = value;
            point.original = value;
        }
        let current = projection.projection(self.point(at)?.current);
        let mut target = cvt.unwrap_or(current);
        if round {
            if current.abs_diff(target) > self.state.graphics.cvt_cut_in.unsigned_abs() {
                target = current;
            }
            target = self.state.graphics.round.apply(target);
        }
        self.move_by(at, target.wrapping_sub(current))?;
        self.state.graphics.reference[0] = at.index;
        self.state.graphics.reference[1] = at.index;
        Ok(())
    }

    fn move_relative(&mut self, opcode: u8, cvt: Option<i32>, explicit: bool) -> Result<()> {
        let explicit_distance = if explicit { Some(self.pop()?) } else { None };
        let at = self.pop_point(1)?;
        let from = self.reference(0, self.state.graphics.reference[0]);
        if let Some(distance) = cvt.or(explicit_distance)
            && at.zone == 0
        {
            let reference = self.point(from)?;
            let vector = self.state.graphics.freedom;
            let position = shifted(reference.original, vector.scale(distance));
            let point = self.point_mut(at)?;
            point.original = position;
            point.current = position;
        }
        let original = self.distance(from, at, true)?;
        let current = self.distance(from, at, false)?;
        let graphics = &self.state.graphics;
        let reference_distance = |distance: i32| {
            if distance
                .unsigned_abs()
                .abs_diff(graphics.single_width.unsigned_abs())
                < graphics.single_cut_in.unsigned_abs()
            {
                graphics
                    .single_width
                    .wrapping_abs()
                    .wrapping_mul(if distance < 0 { -1 } else { 1 })
            } else {
                distance
            }
        };
        let mut target =
            explicit_distance.unwrap_or_else(|| reference_distance(cvt.unwrap_or(original)));
        if !explicit {
            if cvt.is_some() && graphics.auto_flip && (original ^ target) < 0 {
                target = target.wrapping_neg();
            }
            if opcode & 4 != 0 {
                if cvt.is_some()
                    && at.zone == from.zone
                    && target.abs_diff(original) > graphics.cvt_cut_in.unsigned_abs()
                {
                    target = original;
                }
                target = graphics.round.apply(target);
            }
            if opcode & 8 != 0 {
                target = if original < 0 {
                    target.min(graphics.minimum.wrapping_neg())
                } else {
                    target.max(graphics.minimum)
                };
            }
        }
        self.move_by(at, target.wrapping_sub(current))?;
        self.state.graphics.reference[1] = from.index;
        self.state.graphics.reference[2] = at.index;
        if opcode & (if explicit { 1 } else { 16 }) != 0 {
            self.state.graphics.reference[0] = at.index;
        }
        Ok(())
    }

    fn shift_points(&mut self, opcode: u8) -> Result<()> {
        if opcode == 0x38 {
            let dx = self.pop()?;
            let shift = self.state.graphics.freedom.scale(dx);
            for _ in 0..self.repeat_count()? {
                let target = self.pop_point(2)?;
                self.shift_by(target, shift, true)?;
            }
            return Ok(());
        }
        let graphics = &self.state.graphics;
        let reference = if opcode & 1 != 0 {
            self.reference(0, graphics.reference[1])
        } else {
            self.reference(1, graphics.reference[2])
        };
        let point = self.point(reference)?;
        let displacement = graphics
            .projection
            .projection(difference(point.current, point.original));
        let shift = graphics.freedom.shift(graphics.projection, displacement);
        match opcode {
            0x32 | 0x33 => {
                for _ in 0..self.repeat_count()? {
                    let target = self.pop_point(2)?;
                    self.shift_by(target, shift, true)?;
                }
            }
            0x34 | 0x35 => {
                let contour = self.index()?;
                let zone = self.state.graphics.zones[2];
                let (start, end) = if zone == 0 {
                    if contour != 0 {
                        return Err(InvalidProgram);
                    }
                    (0, self.state.twilight.len())
                } else {
                    self.contour(contour)?
                };
                self.charge(end - start)?;
                for index in start..end {
                    let target = PointRef { zone, index };
                    if target != reference {
                        self.shift_by(target, shift, true)?;
                    }
                }
            }
            _ => {
                let zone = u8::try_from(self.index()?).map_err(|_| InvalidProgram)?;
                let count = match zone {
                    0 => self.state.twilight.len(),
                    1 => self.glyph.len().saturating_sub(4),
                    _ => return Err(InvalidProgram),
                };
                self.charge(count)?;
                for index in 0..count {
                    let target = PointRef { zone, index };
                    if target != reference {
                        self.shift_by(target, shift, false)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn contour(&self, index: usize) -> Result<(usize, usize)> {
        let end = usize::from(*self.contours.get(index).ok_or(InvalidProgram)?) + 1;
        let start = if index > 0 {
            usize::from(self.contours[index - 1]) + 1
        } else {
            0
        };
        if start > end || end > self.glyph.len() {
            return Err(InvalidProgram);
        }
        Ok((start, end))
    }

    fn interpolate_points(&mut self) -> Result<()> {
        let p1 = self.reference(0, self.state.graphics.reference[1]);
        let p2 = self.reference(1, self.state.graphics.reference[2]);
        let original = self.distance(p1, p2, true)?;
        let current = self.distance(p1, p2, false)?;
        for _ in 0..self.repeat_count()? {
            let p = self.pop_point(2)?;
            let old_distance = self.distance(p1, p, true)?;
            let new_distance = if original != 0 {
                mul_div(old_distance, current, original)
            } else if old_distance == 0 {
                0
            } else {
                old_distance
            };
            let distance = self.distance(p1, p, false)?;
            self.move_by(p, new_distance.wrapping_sub(distance))?;
        }
        Ok(())
    }

    fn interpolate_untouched(&mut self, x_axis: bool) -> Result<()> {
        self.charge(self.glyph.len())?;
        let mask = if x_axis { TOUCH_X } else { TOUCH_Y };
        for index in 0..self.contours.len() {
            let (start, end) = self.contour(index)?;
            let points = &mut self.glyph[start..end];
            let anchors: Vec<usize> = points
                .iter()
                .enumerate()
                .filter_map(|(i, point)| (point.flags & mask != 0).then_some(i))
                .collect();
            let Some(&first) = anchors.first() else {
                continue;
            };
            if anchors.len() == 1 {
                // The contour follows its only point from where the other points are now.
                let offset = difference(points[first].current, points[first].original);
                for (index, point) in points.iter_mut().enumerate() {
                    if index != first && x_axis {
                        point.current.x = point.current.x.wrapping_add(offset.x);
                    } else if index != first {
                        point.current.y = point.current.y.wrapping_add(offset.y);
                    }
                }
                continue;
            }
            let mut last = first;
            for &next in anchors.iter().skip(1).chain(std::iter::once(&first)) {
                let a = points[last];
                let b = points[next];
                let position = |point: Point<i32>| if x_axis { point.x } else { point.y };
                let (a, b) = (position(a.original), position(b.original));
                let (ac, bc) = (
                    position(points[last].current),
                    position(points[next].current),
                );
                let mut i = (last + 1) % points.len();
                while i != next {
                    let point = &mut points[i];
                    let value = interpolate(a, b, ac, bc, position(point.original));
                    if x_axis {
                        point.current.x = value;
                    } else {
                        point.current.y = value;
                    }
                    i = (i + 1) % points.len();
                }
                last = next;
            }
        }
        Ok(())
    }

    fn delta(&mut self, opcode: u8) -> Result<()> {
        let count = self.index()?;
        self.charge(count)?;
        let cvt = opcode >= 0x73;
        let group = match opcode {
            0x71 | 0x74 => 16,
            0x72 | 0x75 => 32,
            _ => 0,
        };
        let size = self
            .state
            .ppem
            .wrapping_sub(self.state.graphics.delta_base)
            .wrapping_sub(group);
        for _ in 0..count {
            let index = self.index()?;
            let argument = self.pop()?;
            if (argument >> 4) & 15 == size {
                let step = (argument & 15) - 8;
                let step = if step >= 0 { step + 1 } else { step };
                let delta = step * (64 >> self.state.graphics.delta_shift);
                if cvt {
                    let value = self.state.cvt.get_mut(index).ok_or(InvalidProgram)?;
                    *value = value.wrapping_add(delta);
                } else {
                    self.move_by(self.reference(0, index), delta)?;
                }
            }
        }
        Ok(())
    }

    fn intersection(&mut self) -> Result<()> {
        let b1 = self.pop_point(0)?;
        let b0 = self.pop_point(0)?;
        let a1 = self.pop_point(1)?;
        let a0 = self.pop_point(1)?;
        let out = self.pop_point(2)?;
        let [a0, a1, b0, b1] = [
            self.point(a0)?,
            self.point(a1)?,
            self.point(b0)?,
            self.point(b1)?,
        ]
        .map(|point| point.current.map(f64::from));
        let u = Point::new(a1.x - a0.x, a1.y - a0.y);
        let v = Point::new(b1.x - b0.x, b1.y - b0.y);
        let cross = u.x * v.y - u.y * v.x;
        let dot = u.x * v.x + u.y * v.y;
        let result = if cross.abs() * 19.0 > dot.abs() {
            let t = ((b0.x - a0.x) * v.y - (b0.y - a0.y) * v.x) / cross;
            Point::new(a0.x + t * u.x, a0.y + t * u.y)
        } else {
            Point::new(
                (a0.x + a1.x + b0.x + b1.x) / 4.0,
                (a0.y + a1.y + b0.y + b1.y) / 4.0,
            )
        };
        let point = self.point_mut(out)?;
        point.current = result.map(|value| value.round() as i32);
        point.flags |= TOUCH_X | TOUCH_Y;
        Ok(())
    }
}

fn interpolate(left: i32, right: i32, current_left: i32, current_right: i32, point: i32) -> i32 {
    if left > right {
        return interpolate(right, left, current_right, current_left, point);
    }
    if point <= left {
        point.wrapping_add(current_left.wrapping_sub(left))
    } else if point >= right {
        point.wrapping_add(current_right.wrapping_sub(right))
    } else {
        current_left.wrapping_add(mul_div(
            point.wrapping_sub(left),
            current_right.wrapping_sub(current_left),
            right.wrapping_sub(left),
        ))
    }
}
