use super::super::fixed::Point;

pub(super) const ON_CURVE: u8 = 1;
pub(super) const TOUCH_X: u8 = 2;
pub(super) const TOUCH_Y: u8 = 4;
const VECTOR_ONE: i32 = 1 << 14;

#[derive(Clone, Copy, Default)]
pub(super) struct HintPoint {
    pub(super) current: Point<i32>,
    pub(super) original: Point<i32>,
    pub(super) flags: u8,
}

#[derive(Clone, Copy)]
pub(super) struct Vector(pub(super) i32, pub(super) i32);

impl Vector {
    pub(super) const X: Self = Self(VECTOR_ONE, 0);
    pub(super) const Y: Self = Self(0, VECTOR_ONE);

    pub(super) fn unit(x: i32, y: i32, perpendicular: bool) -> Self {
        if x == 0 && y == 0 {
            return Self::X;
        }
        let (x, y) = (f64::from(x), f64::from(y));
        let (x, y) = if perpendicular { (-y, x) } else { (x, y) };
        let norm = f64::from(VECTOR_ONE) / x.hypot(y);
        Self((x * norm).round() as i32, (y * norm).round() as i32)
    }

    pub(super) fn projection(self, point: Point<i32>) -> i32 {
        let v = i64::from(self.0) * i64::from(point.x) + i64::from(self.1) * i64::from(point.y);
        rounded_div(v, i64::from(VECTOR_ONE))
    }

    pub(super) fn scale(self, distance: i32) -> Point<i32> {
        Point::new(
            mul_div(self.0, distance, VECTOR_ONE),
            mul_div(self.1, distance, VECTOR_ONE),
        )
    }

    pub(super) fn shift(self, projection: Self, distance: i32) -> Point<i32> {
        let mut dot = projection.projection(Point::new(self.0, self.1));
        if dot.unsigned_abs() < 0x400 {
            dot = VECTOR_ONE;
        }
        Point::new(
            mul_div(self.0, distance, dot),
            mul_div(self.1, distance, dot),
        )
    }

    pub(super) fn touched(self) -> u8 {
        (if self.0 != 0 { TOUCH_X } else { 0 }) | (if self.1 != 0 { TOUCH_Y } else { 0 })
    }
}

fn rounded_div(numerator: i64, denominator: i64) -> i32 {
    if denominator == 0 {
        return 0;
    }
    let negative = (numerator < 0) != (denominator < 0);
    let divisor = denominator.unsigned_abs();
    let result = (numerator.unsigned_abs() + (divisor >> 1)) / divisor;
    if negative {
        -(result as i64) as i32
    } else {
        result as i32
    }
}

pub(super) fn mul_div(value: i32, numerator: i32, denominator: i32) -> i32 {
    rounded_div(
        i64::from(value) * i64::from(numerator),
        i64::from(denominator),
    )
}

pub(super) fn difference(a: Point<i32>, b: Point<i32>) -> Point<i32> {
    Point::new(a.x.wrapping_sub(b.x), a.y.wrapping_sub(b.y))
}

pub(super) fn shifted(a: Point<i32>, b: Point<i32>) -> Point<i32> {
    Point::new(a.x.wrapping_add(b.x), a.y.wrapping_add(b.y))
}

pub(super) fn grid(value: i32) -> i32 {
    value.wrapping_add(32) & !63
}

#[derive(Clone, Copy)]
pub(super) enum Round {
    Off,
    Up,
    Down,
    Grid,
    Double,
    Half,
    Super {
        period: i32,
        phase: i32,
        threshold: i32,
    },
}

impl Round {
    pub(super) fn super_round(selector: i32, diagonal: bool) -> Self {
        // A diagonal grid unit is 1/sqrt(2) pixels. Keep eight additional
        // fraction bits until the three parameters have been calculated.
        let base = if diagonal { 0x2D41 } else { 0x4000 };
        let period = match selector & 0xC0 {
            0 => base / 2,
            0x80 => 2 * base,
            _ => base,
        };
        let phase = period * ((selector >> 4) & 3) / 4;
        let threshold = match selector & 15 {
            0 => period - 1,
            value => (value - 4) * period / 8,
        };
        Self::Super {
            period: period / 256,
            phase: phase / 256,
            threshold: threshold / 256,
        }
    }

    pub(super) fn apply(self, value: i32) -> i32 {
        let magnitude = i64::from(value).abs();
        let rounded = match self {
            Self::Off => magnitude,
            Self::Up => (magnitude + 63) & !63,
            Self::Down => magnitude & !63,
            Self::Grid => (magnitude + 32) & !63,
            Self::Double => (magnitude + 16) & !31,
            Self::Half => (magnitude & !63) + 32,
            Self::Super {
                period,
                phase,
                threshold,
            } => {
                let (period, phase, threshold) =
                    (i64::from(period), i64::from(phase), i64::from(threshold));
                let step = (magnitude - phase + threshold).div_euclid(period);
                (step * period + phase).max(phase)
            }
        };
        (if value < 0 { -rounded } else { rounded }) as i32
    }
}

#[derive(Clone)]
pub(super) struct Graphics {
    pub(super) freedom: Vector,
    pub(super) projection: Vector,
    pub(super) dual: Vector,
    pub(super) zones: [u8; 3],
    pub(super) reference: [usize; 3],
    pub(super) repeat: usize,
    pub(super) round: Round,
    pub(super) minimum: i32,
    pub(super) cvt_cut_in: i32,
    pub(super) single_width: i32,
    pub(super) single_cut_in: i32,
    pub(super) delta_base: i32,
    pub(super) delta_shift: u8,
    pub(super) auto_flip: bool,
    pub(super) instructions: u8,
}

impl Default for Graphics {
    fn default() -> Self {
        Self {
            freedom: Vector::X,
            projection: Vector::X,
            dual: Vector::X,
            zones: [1; 3],
            reference: [0; 3],
            repeat: 1,
            round: Round::Grid,
            minimum: 64,
            cvt_cut_in: 68,
            single_width: 0,
            single_cut_in: 0,
            delta_base: 9,
            delta_shift: 3,
            auto_flip: true,
            instructions: 0,
        }
    }
}
