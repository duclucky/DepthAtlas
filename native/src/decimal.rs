//! Signed fixed point. Wide intermediates, no binary floating point for token amounts.
use ethnum::I256;
use num_bigint::BigInt;
use serde_json::Value;
use std::ops::{Add, Div, Mul, Neg, Sub};
use std::sync::LazyLock;
const PLACES: usize = 34;
const BASE: i128 = 10i128.pow(34);
const STEP: i128 = 10i128.pow(27);
static ONE: LazyLock<BigInt> = LazyLock::new(|| BigInt::from(BASE));
fn wide(a: I256) -> BigInt {
    BigInt::from_signed_bytes_le(&a.to_le_bytes())
}
fn narrow(n: BigInt) -> I256 {
    let s = n.to_signed_bytes_le();
    let mut a = [if n.sign() == num_bigint::Sign::Minus {
        255
    } else {
        0
    }; 32];
    a[..s.len()].copy_from_slice(&s);
    I256::from_le_bytes(a)
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PartialOrd, Ord)]
pub struct D(I256);
pub fn d(x: i64) -> D {
    D(I256::from(x) * BASE)
}
pub fn dec(s: &str) -> D {
    let (a, b) = s
        .trim_start_matches('-')
        .split_once('.')
        .unwrap_or((s.trim_start_matches('-'), ""));
    let raw = format!("{a}{:0<34}", &b[..b.len().min(PLACES)]);
    let i = raw.parse::<I256>().expect("validated decimal");
    D(if s.starts_with('-') { -i } else { i })
}
pub fn val(x: &Value) -> D {
    if let Some(t) = x.as_str() {
        dec(t)
    } else {
        d(x.as_i64().expect("decimal"))
    }
}
pub fn amount(v: &Value, lo: D, hi: D) -> Result<D, &'static str> {
    let s = v.as_str().ok_or("DECIMAL_REQUIRED")?;
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    if s.len() > 40
        || a.is_empty()
        || s.ends_with('.')
        || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())
        || b.trim_end_matches('0').len() > 7
    {
        return Err("DECIMAL_INVALID");
    }
    let x = dec(s);
    if x < lo || x > hi {
        return Err("OUT_OF_RANGE");
    }
    Ok(x)
}
impl Add for D {
    type Output = D;
    fn add(self, x: D) -> D {
        D(self.0 + x.0)
    }
}
impl Sub for D {
    type Output = D;
    fn sub(self, x: D) -> D {
        D(self.0 - x.0)
    }
}
impl Neg for D {
    type Output = D;
    fn neg(self) -> D {
        D(-self.0)
    }
}
impl Mul for D {
    type Output = D;
    fn mul(self, x: D) -> D {
        D(if let Some(t) = self.0.checked_mul(x.0) {
            t / BASE
        } else {
            narrow(wide(self.0) * wide(x.0) / &*ONE)
        })
    }
}
impl Div for D {
    type Output = D;
    fn div(self, x: D) -> D {
        D(if let Some(t) = self.0.checked_mul(I256::from(BASE)) {
            t / x.0
        } else {
            narrow(wide(self.0) * &*ONE / wide(x.0))
        })
    }
}
impl std::iter::Sum for D {
    fn sum<I: Iterator<Item = D>>(iter: I) -> D {
        iter.fold(d(0), |x, y| x + y)
    }
}
impl D {
    pub fn sqrt(self) -> D {
        D(narrow((wide(self.0) * &*ONE).sqrt()))
    }
    pub fn abs(self) -> D {
        D(self.0.abs())
    }
    pub fn int(self) -> i64 {
        (self.0 / BASE).as_i64()
    }
    pub fn down(self) -> D {
        D(self.0 / STEP * STEP)
    }
    pub fn ceil(self) -> D {
        let x = self.down();
        if x < self { D(x.0 + STEP) } else { x }
    }
    pub fn rounded(self) -> D {
        let whole = self.0 / STEP;
        let tail = (self.0 % STEP).abs();
        if tail > STEP / 2 || (tail == STEP / 2 && whole % 2i128 != 0) {
            D((whole + self.0.signum()) * STEP)
        } else {
            self.down()
        }
    }
    pub fn text(self) -> String {
        self.rounded().fixed()
    }
    pub fn fixed(self) -> String {
        let x = self.0 / STEP;
        format!(
            "{}{}.{:07}",
            if x < 0 { "-" } else { "" },
            x.abs() / 10000000i128,
            (x.abs() % 10000000i128).as_i64()
        )
    }
    pub fn bps(self) -> String {
        self.ceil().fixed()
    }
    pub fn full(self) -> String {
        let frac = format!("{:034}", (self.0 % BASE).abs().as_i128());
        format!(
            "{}{}.{}",
            if self.0 < 0 { "-" } else { "" },
            self.0.abs() / BASE,
            frac
        )
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_rules() {
        assert_eq!((d(2) / d(3)).fixed(), "0.6666666");
        assert_eq!(dec("1.23456785").text(), "1.2345678");
        assert_eq!(dec("1.23456795").text(), "1.2345680");
        assert_eq!((d(2).sqrt()).text(), "1.4142136");
        assert_eq!(
            (d(1000000000) * d(1000000000)).full(),
            "1000000000000000000"
        );
        assert_eq!(dec("-1.00200000").full(), "-1.002");
    }
}

// Serialize positive reserve ratios at the reference context's precision.
// Round once, ties to even. Preserve significant trailing zeros for evidence IDs.
pub fn ratio_text(numerator: &str, denominator: &str, digits: usize) -> String {
    use num_bigint::BigUint;
    use num_traits::{One, Zero};
    let parts = |s: &str| {
        (
            s.replace('.', "")
                .parse::<BigUint>()
                .expect("validated amounts"),
            s.split_once('.').map_or(0, |(_, f)| f.len()),
        )
    };
    let (n, a) = parts(numerator);
    let (m, b) = parts(denominator);
    let ten = BigUint::from(10u8);
    let num = n * ten.pow(b as u32);
    let den = m * ten.pow(a as u32);
    let mut out = (&num / &den).to_string();
    let mut r = num % &den;
    let mut significant = if out == "0" { 0 } else { out.len() };
    if r.is_zero() {
        return out;
    }
    out.push('.');
    while significant < digits && !r.is_zero() {
        r *= &ten;
        let x = &r / &den;
        r %= &den;
        if !x.is_zero() || significant > 0 {
            significant += 1
        }
        out.push_str(&x.to_string())
    }
    let twice = r * 2u8;
    if twice > den || (twice == den && out.as_bytes().last().unwrap() % 2 == 1) {
        let width = out.len() - out.find('.').unwrap() - 1;
        let v = out.replace('.', "").parse::<BigUint>().unwrap() + BigUint::one();
        let mut rounded = format!("{v:0w$}", w = width + 1);
        rounded.insert(rounded.len() - width, '.');
        if rounded
            .trim_start_matches(['0', '.'])
            .replace('.', "")
            .len()
            > digits
        {
            rounded.pop();
        }
        return rounded;
    }
    out
}
#[test]
fn reference_digits() {
    assert_eq!(ratio_text("1", "3", 6), "0.333333");
    assert_eq!(ratio_text("1", "8", 2), "0.12");
    assert_eq!(ratio_text("3", "8", 2), "0.38");
    assert_eq!(ratio_text("0.001", "0.3", 3), "0.00333");
}
