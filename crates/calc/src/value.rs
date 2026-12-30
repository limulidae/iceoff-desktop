//! What is in a cell.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Why a formula comes to nothing.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Fault {
    Null,
    Div0,
    Value,
    Ref,
    Name,
    Num,
    Na,
    Spill,
    Calc,
    /// A formula that needs its own result.
    Round,
}

impl Fault {
    const ALL: [Fault; 10] =
        [Fault::Null, Fault::Div0, Fault::Value, Fault::Ref, Fault::Name, Fault::Num, Fault::Na, Fault::Spill, Fault::Calc, Fault::Round];

    pub fn code(self) -> &'static str {
        match self {
            Fault::Null => "#NULL!",
            Fault::Div0 => "#DIV/0!",
            Fault::Value => "#VALUE!",
            Fault::Ref => "#REF!",
            Fault::Name => "#NAME?",
            Fault::Num => "#NUM!",
            Fault::Na => "#N/A",
            Fault::Spill => "#SPILL!",
            Fault::Calc => "#CALC!",
            Fault::Round => "#ROUND!",
        }
    }

    /// The fault a text begins with.
    pub fn at(text: &str) -> Option<Fault> {
        Fault::ALL.into_iter().find(|f| text.get(..f.code().len()).is_some_and(|t| t.eq_ignore_ascii_case(f.code())))
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum Value {
    #[default]
    Empty,
    Number(f64),
    Text(Arc<str>),
    Bool(bool),
    Fault(Fault),
}

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        if n.is_finite() { Value::Number(n) } else { Value::Fault(Fault::Num) }
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(t: &str) -> Self {
        Value::Text(t.into())
    }
}

impl From<String> for Value {
    fn from(t: String) -> Self {
        Value::Text(t.into())
    }
}

impl From<Fault> for Value {
    fn from(f: Fault) -> Self {
        Value::Fault(f)
    }
}

impl<T: Into<Value>> From<Result<T, Fault>> for Value {
    fn from(r: Result<T, Fault>) -> Self {
        r.map_or_else(Value::Fault, Into::into)
    }
}

/// The shortest way to write a number that reads back as the same, with no more than fifteen digits, as everybody's spreadsheets have it.
pub fn plain(n: f64) -> String {
    if n == 0. {
        return "0".into();
    }
    let short = format!("{n:.14e}");
    let (digits, power) = short.split_once('e').unwrap_or((&short, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let (sign, digits) = digits.strip_prefix('-').map_or(("", digits), |d| ("-", d));
    let digits = digits.replace('.', "");
    let digits = digits.trim_end_matches('0');
    if (-10..21).contains(&power) {
        let text = match power {
            p if p < 0 => format!("0.{}{digits}", "0".repeat((-p - 1) as usize)),
            p if digits.len() as i32 <= p + 1 => format!("{digits}{}", "0".repeat((p + 1) as usize - digits.len())),
            p => format!("{}.{}", &digits[..=p as usize], &digits[p as usize + 1..]),
        };
        return format!("{sign}{text}");
    }
    let rest = if digits.len() > 1 { format!(".{}", &digits[1..]) } else { String::new() };
    format!("{sign}{}{rest}E{}{:02}", &digits[..1], if power < 0 { '-' } else { '+' }, power.abs())
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Empty => Ok(()),
            Value::Number(n) => f.write_str(&plain(*n)),
            Value::Text(t) => f.write_str(t),
            Value::Bool(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
            Value::Fault(e) => f.write_str(e.code()),
        }
    }
}

impl Value {
    pub fn is_empty(&self) -> bool {
        matches!(self, Value::Empty)
    }

    /// As a number to reckon with. Words that are a number count as one, as `"3"+1` does.
    pub fn number(&self) -> Result<f64, Fault> {
        match self {
            Value::Empty => Ok(0.),
            Value::Number(n) => Ok(*n),
            Value::Bool(b) => Ok(f64::from(u8::from(*b))),
            Value::Text(t) => crate::typed::number_in(t).ok_or(Fault::Value),
            Value::Fault(f) => Err(*f),
        }
    }

    pub fn truth(&self) -> Result<bool, Fault> {
        match self {
            Value::Empty => Ok(false),
            Value::Number(n) => Ok(*n != 0.),
            Value::Bool(b) => Ok(*b),
            Value::Text(t) if t.eq_ignore_ascii_case("true") => Ok(true),
            Value::Text(t) if t.eq_ignore_ascii_case("false") => Ok(false),
            Value::Text(_) => Err(Fault::Value),
            Value::Fault(f) => Err(*f),
        }
    }

    pub fn text(&self) -> Result<Arc<str>, Fault> {
        match self {
            Value::Text(t) => Ok(t.clone()),
            Value::Fault(f) => Err(*f),
            v => Ok(v.to_string().into()),
        }
    }

    /// The order things are sorted and compared in: numbers, words, then true and false. What is empty is like whatever it is held against.
    pub fn order(&self, other: &Value) -> Ordering {
        let kind = |v: &Value| match v {
            Value::Empty => 0,
            Value::Number(_) => 1,
            Value::Text(_) => 2,
            Value::Bool(_) => 3,
            Value::Fault(_) => 4,
        };
        match (self, other) {
            (Value::Number(a), Value::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (Value::Text(a), Value::Text(b)) => caseless(a, b),
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Empty, Value::Number(b)) => 0f64.partial_cmp(b).unwrap_or(Ordering::Equal),
            (Value::Number(a), Value::Empty) => a.partial_cmp(&0.).unwrap_or(Ordering::Equal),
            (Value::Empty, Value::Text(b)) => "".cmp(b),
            (Value::Text(a), Value::Empty) => (**a).cmp(""),
            (Value::Empty, Value::Bool(b)) => false.cmp(b),
            (Value::Bool(a), Value::Empty) => a.cmp(&false),
            _ => kind(self).cmp(&kind(other)),
        }
    }
}

/// Compared without regard to large and small letters.
pub fn caseless(a: &str, b: &str) -> Ordering {
    let small = |t: &'_ str| t.chars().flat_map(char::to_lowercase).collect::<Vec<_>>();
    if a.is_ascii() && b.is_ascii() {
        return a.bytes().map(|c| c.to_ascii_lowercase()).cmp(b.bytes().map(|c| c.to_ascii_lowercase()));
    }
    small(a).cmp(&small(b))
}

/// Several values, row by row: what a range holds, or what a formula that fills more than its own cell comes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub rows: usize,
    pub columns: usize,
    pub values: Vec<Value>,
}

impl Grid {
    pub fn new(rows: usize, columns: usize, values: Vec<Value>) -> Self {
        debug_assert_eq!(rows * columns, values.len());
        Self { columns, rows, values }
    }

    pub fn from_rows(rows: Vec<Vec<Value>>) -> Self {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let all = rows.len();
        let values = rows
            .into_iter()
            .flat_map(|mut r| {
                r.resize(columns, Value::Fault(Fault::Na));
                r
            })
            .collect();
        Self { columns, rows: all, values }
    }

    pub fn get(&self, row: usize, column: usize) -> &Value {
        &self.values[row * self.columns + column]
    }

    /// The value there, where a single row, column or value is as wide or high as it is asked for.
    pub fn wide(&self, row: usize, column: usize) -> Value {
        let (r, c) = (if self.rows == 1 { 0 } else { row }, if self.columns == 1 { 0 } else { column });
        if r < self.rows && c < self.columns { self.get(r, c).clone() } else { Value::Fault(Fault::Na) }
    }

    pub fn row(&self, row: usize) -> &[Value] {
        &self.values[row * self.columns..(row + 1) * self.columns]
    }

    pub fn turned(&self) -> Self {
        let values = (0..self.columns).flat_map(|c| (0..self.rows).map(move |r| self.get(r, c).clone())).collect();
        Self { columns: self.rows, rows: self.columns, values }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_short() {
        let all = [
            (0.1 + 0.2, "0.3"),
            (1e6, "1000000"),
            (-1234.5, "-1234.5"),
            (1e21, "1E+21"),
            (1.5e-12, "1.5E-12"),
            (0.00001, "0.00001"),
            (123_456_789_012_345_680., "123456789012346000"),
            (100., "100"),
            (71_456., "71456"),
        ];
        for (n, text) in all {
            assert_eq!(plain(n), text);
        }
    }

    #[test]
    fn values_have_an_order() {
        assert_eq!(Value::from("b").order(&Value::from("A")), Ordering::Greater);
        assert_eq!(Value::from("Ä").order(&Value::from("ä")), Ordering::Equal);
        assert_eq!(Value::from(9.).order(&Value::from("1")), Ordering::Less);
        assert_eq!(Value::Empty.order(&Value::from(0.)), Ordering::Equal);
    }
}
