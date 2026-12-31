use crate::{Error, Result};
use std::{fmt, iter::Sum, ops};

/// The only currency offered for now. Accounts store the code so others can follow.
pub const PHP: &str = "PHP";

/// A whole number of centavos. Never a floating point number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Centavos(pub i64);

impl Centavos {
    pub const ZERO: Centavos = Centavos(0);
    /// ₱1 trillion less one centavo. Keeps every possible total far inside an i64.
    pub const MAX: Centavos = Centavos(99_999_999_999_999);

    /// Reads "1234.5", "1,234.50" or "₱1,234.50". Anything doubtful, such as
    /// "1,23" or "1.234", is refused rather than guessed.
    pub fn parse(text: &str) -> Result<Centavos> {
        let t = text.trim();
        let (negative, t) = match t.strip_prefix('-') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, t),
        };
        let t = t.strip_prefix('₱').unwrap_or(t).trim_start();
        let (whole, cents) = t.split_once('.').unwrap_or((t, ""));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());

        if cents.len() > 2 || !digits(cents) || (whole.is_empty() && cents.is_empty()) {
            return Err(Error::BadAmount);
        }
        let whole = if whole.contains(',') {
            let mut groups = whole.split(',');
            let first = groups.next().unwrap_or("");
            if first.is_empty() || first.len() > 3 || !digits(first) {
                return Err(Error::BadAmount);
            }
            if groups.any(|g| g.len() != 3 || !digits(g)) {
                return Err(Error::BadAmount);
            }
            whole.replace(',', "")
        } else {
            if !digits(whole) {
                return Err(Error::BadAmount);
            }
            whole.to_string()
        };

        let whole = whole.trim_start_matches('0');
        if whole.len() > 12 {
            return Err(Error::TooLarge);
        }
        let pesos: i64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| Error::BadAmount)? };
        let cents: i64 = format!("{cents:0<2}").parse().map_err(|_| Error::BadAmount)?;
        let value = pesos * 100 + cents;
        Ok(Centavos(if negative { -value } else { value }))
    }

    /// For amounts a person enters: more than zero and not absurdly large.
    pub fn positive(self) -> Result<Centavos> {
        if self.0 <= 0 {
            Err(Error::NotPositive)
        } else {
            self.in_range()
        }
    }

    pub fn in_range(self) -> Result<Centavos> {
        if self.0.unsigned_abs() > Self::MAX.0 as u64 {
            Err(Error::TooLarge)
        } else {
            Ok(self)
        }
    }

    pub fn abs(self) -> Centavos {
        Centavos(self.0.abs())
    }
}

impl fmt::Display for Centavos {
    /// ₱1,234.50, with the minus sign in front of the peso sign.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0.unsigned_abs();
        let pesos = (n / 100).to_string();
        let mut grouped = String::with_capacity(pesos.len() + pesos.len() / 3);
        for (i, c) in pesos.chars().enumerate() {
            if i > 0 && (pesos.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(c);
        }
        let sign = if self.0 < 0 { "-" } else { "" };
        write!(f, "{sign}₱{grouped}.{:02}", n % 100)
    }
}

impl ops::Add for Centavos {
    type Output = Centavos;
    fn add(self, o: Centavos) -> Centavos {
        Centavos(self.0 + o.0)
    }
}
impl ops::Sub for Centavos {
    type Output = Centavos;
    fn sub(self, o: Centavos) -> Centavos {
        Centavos(self.0 - o.0)
    }
}
impl ops::Neg for Centavos {
    type Output = Centavos;
    fn neg(self) -> Centavos {
        Centavos(-self.0)
    }
}
impl ops::AddAssign for Centavos {
    fn add_assign(&mut self, o: Centavos) {
        self.0 += o.0
    }
}
impl ops::SubAssign for Centavos {
    fn sub_assign(&mut self, o: Centavos) {
        self.0 -= o.0
    }
}
impl Sum for Centavos {
    fn sum<I: Iterator<Item = Centavos>>(iter: I) -> Centavos {
        iter.fold(Centavos::ZERO, ops::Add::add)
    }
}

impl rusqlite::types::FromSql for Centavos {
    fn column_result(v: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        i64::column_result(v).map(Centavos)
    }
}
impl rusqlite::ToSql for Centavos {
    fn to_sql(&self, a: rusqlite::types::Assign) -> rusqlite::Result<()> {
        self.0.to_sql(a)
    }
}
