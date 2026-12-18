//! Scalar values and arithmetic shared by literal loading and runtime services.
use std::{cmp::Ordering, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Real(f64),
    Text(Arc<str>),
    List(usize),
    Map(usize),
}

use Value::*;

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Text(s.into())
    }
}

impl Value {
    pub fn kind(&self) -> &'static str {
        match self {
            Nil => "لاشيء",
            Bool(_) => "منطق",
            Int(_) => "صحيح",
            Real(_) => "عشري",
            Text(_) => "نص",
            List(_) => "قائمة",
            Map(_) => "قاموس",
        }
    }

    pub fn string(&self) -> Result<&str, String> {
        match self {
            Text(s) => Ok(s),
            _ => Err(format!("توقعت نصا، وجدت {}", self.kind())),
        }
    }

    pub fn integer(&self) -> Result<i64, String> {
        match self {
            Int(x) => Ok(*x),
            _ => Err("توقعت عددا صحيحا".into()),
        }
    }

    pub fn index(&self) -> Result<usize, String> {
        self.integer()?
            .try_into()
            .map_err(|_| "فهرس سالب أو كبير".into())
    }

    pub fn real(&self) -> Result<f64, String> {
        match self {
            Int(x) => Ok(*x as f64),
            Real(x) => Ok(*x),
            _ => Err(format!("توقعت عددا، وجدت {}", self.kind())),
        }
    }

    pub fn finite(x: f64) -> Result<Self, String> {
        if x.is_finite() {
            Ok(Real(x))
        } else {
            Err("نتيجة عددية غير منتهية".into())
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let s: String = s
            .trim()
            .chars()
            .map(|c| match c {
                '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
                '۰'..='۹' => (b'0' + (c as u32 - '۰' as u32) as u8) as char,
                '٫' => '.',
                _ => c,
            })
            .collect();
        let error = || "عدد غير صالح أو خارج المجال".to_string();
        if s.contains(['.', 'e', 'E']) {
            Self::finite(s.parse().map_err(|_| error())?)
        } else {
            Ok(Int(s.parse().map_err(|_| error())?))
        }
    }

    pub fn equal(&self, other: &Self) -> bool {
        match (self, other) {
            (Int(_), Real(_)) | (Real(_), Int(_)) => self.order(other) == Ok(Ordering::Equal),
            _ => self == other,
        }
    }

    // Compare an integer and a finite real without rounding a large i64 to f64.
    pub fn order(&self, other: &Self) -> Result<Ordering, String> {
        match (self, other) {
            (Int(a), Int(b)) => Ok(a.cmp(b)),
            (Real(a), Real(b)) => a.partial_cmp(b).ok_or("مقارنة غير صالحة".into()),
            (Text(a), Text(b)) => Ok(a.cmp(b)),
            (Int(a), Real(b)) => Ok((*a as i128).cmp(&(*b as i128)).then_with(|| {
                if b.fract() > 0.0 {
                    Ordering::Less
                } else if b.fract() < 0.0 {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            })),
            (Real(_), Int(_)) => other.order(self).map(Ordering::reverse),
            _ => Err("المقارنة تتطلب عددين أو نصين".into()),
        }
    }

    pub fn arithmetic(&self, op: u32, other: &Self) -> Result<Self, String> {
        match op {
            10 => return Ok(Bool(self.equal(other))),
            11 => return Ok(Bool(!self.equal(other))),
            12..=15 => {
                let o = self.order(other)?;
                return Ok(Bool(match op {
                    12 => o.is_lt(),
                    13 => o.is_le(),
                    14 => o.is_gt(),
                    _ => o.is_ge(),
                }));
            }
            19..=21 if matches!(other, Int(0) | Real(0.0)) => return Err("قسمة على صفر".into()),
            _ => (),
        }
        if let (Int(a), Int(b)) = (self, other) {
            let result = match op {
                16 => a.checked_add(*b),
                17 => a.checked_sub(*b),
                18 => a.checked_mul(*b),
                19 => return Self::finite(*a as f64 / *b as f64),
                20 => a.checked_rem(*b),
                21 => a.checked_div(*b),
                _ => return Err("عملية عددية غير معروفة".into()),
            };
            return result.map(Int).ok_or("تجاوز مجال العدد الصحيح".into());
        }
        let (x, y) = (self.real()?, other.real()?);
        Self::finite(match op {
            16 => x + y,
            17 => x - y,
            18 => x * y,
            19 => x / y,
            20 => x % y,
            _ => return Err("القسمة الصحيحة تتطلب عددين صحيحين".into()),
        })
    }
}
