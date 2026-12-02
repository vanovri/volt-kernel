use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// IEEE-754 double-precision complex number for AC phasor and impedance algebra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Complex64 {
    pub re: f64,
    pub im: f64,
}

impl Complex64 {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };
    pub const ONE: Self = Self { re: 1.0, im: 0.0 };
    pub const I: Self = Self { re: 0.0, im: 1.0 };

    #[inline]
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    #[inline]
    pub fn from_polar(mag: f64, angle_rad: f64) -> Self {
        Self {
            re: mag * angle_rad.cos(),
            im: mag * angle_rad.sin(),
        }
    }

    #[inline]
    pub fn from_polar_deg(mag: f64, angle_deg: f64) -> Self {
        Self::from_polar(mag, angle_deg.to_radians())
    }

    #[inline]
    pub fn norm_sq(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    #[inline]
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    #[inline]
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    #[inline]
    pub fn arg_deg(self) -> f64 {
        self.arg().to_degrees()
    }

    #[inline]
    pub fn conj(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }

    #[inline]
    pub fn inv(self) -> Self {
        let d = self.norm_sq();
        if d == 0.0 {
            Self::ZERO
        } else {
            Self {
                re: self.re / d,
                im: -self.im / d,
            }
        }
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self {
            re: self.re * s,
            im: self.im * s,
        }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    /// Fortescue operator a = 1∠120° = -0.5 + j*sqrt(3)/2.
    #[inline]
    pub fn a_op() -> Self {
        Self::new(-0.5, 0.8660254037844386)
    }

    /// Fortescue operator a² = 1∠240° = -0.5 - j*sqrt(3)/2.
    #[inline]
    pub fn a2_op() -> Self {
        Self::new(-0.5, -0.8660254037844386)
    }

    /// Transform symmetrical components (V0, V1, V2) -> phase phasors (Va, Vb, Vc).
    pub fn seq_to_phase(v0: Self, v1: Self, v2: Self) -> [Self; 3] {
        let a = Self::a_op();
        let a2 = Self::a2_op();
        let va = v0 + v1 + v2;
        let vb = v0 + a2 * v1 + a * v2;
        let vc = v0 + a * v1 + a2 * v2;
        [va, vb, vc]
    }
}

impl Add for Complex64 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self {
            re: self.re + rhs.re,
            im: self.im + rhs.im,
        }
    }
}

impl AddAssign for Complex64 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.re += rhs.re;
        self.im += rhs.im;
    }
}

impl Sub for Complex64 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self {
            re: self.re - rhs.re,
            im: self.im - rhs.im,
        }
    }
}

impl SubAssign for Complex64 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.re -= rhs.re;
        self.im -= rhs.im;
    }
}

impl Neg for Complex64 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self {
            re: -self.re,
            im: -self.im,
        }
    }
}

impl Mul for Complex64 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            re: self.re * rhs.re - self.im * rhs.im,
            im: self.re * rhs.im + self.im * rhs.re,
        }
    }
}

impl Div for Complex64 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: Self) -> Self {
        // Smith's numerically stable complex division to avoid overflow/underflow
        if rhs.re.abs() >= rhs.im.abs() {
            if rhs.re == 0.0 {
                return Self::ZERO;
            }
            let r = rhs.im / rhs.re;
            let denom = rhs.re + rhs.im * r;
            Self {
                re: (self.re + self.im * r) / denom,
                im: (self.im - self.re * r) / denom,
            }
        } else {
            let r = rhs.re / rhs.im;
            let denom = rhs.im + rhs.re * r;
            Self {
                re: (self.re * r + self.im) / denom,
                im: (self.im * r - self.re) / denom,
            }
        }
    }
}
