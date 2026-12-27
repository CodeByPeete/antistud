//! What happens to a number while somebody types it or turns a wheel over it.

use decimal::Decimal;

use crate::settings::{Kind, Unit};

/// What a text in the field of a number stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    /// This number, in the way it is stored.
    Number(String),
    /// Perhaps a formula. It is calculated when the field is finished.
    Unfinished,
    /// Nothing that can be calculated. The last number counts.
    Wrong,
}

/// How many digits a calculated number keeps behind the point.
const CALCULATED: i32 = 8;

/// The limits of a kind, and whether only whole numbers count. Numbers that are part of something larger, such as a
/// point, have those of a coordinate.
const fn limits(kind: &Kind) -> (Decimal, Decimal, bool) {
    match *kind {
        Kind::Number { least, most, .. } => (least, most, false),
        Kind::Whole { least, most } => (Decimal::new(least as i128, 0), Decimal::new(most as i128, 0), true),
        _ => (Decimal::new(-1_000_000, 0), Decimal::new(1_000_000, 0), false),
    }
}

/// The nearest number that a setting can have.
fn within(value: Decimal, kind: &Kind) -> Decimal {
    let (least, most, is_whole) = limits(kind);
    let value = if is_whole { value.round_places(0) } else { value };
    value.clamp(least, most).stripped()
}

/// Reads what is in a field. A number counts at once and with all its digits, a formula when the field `is_finished`.
/// What is beyond a limit becomes the limit.
pub fn typed(text: &str, kind: &Kind, is_finished: bool) -> Typed {
    let text = text.trim();
    if let Ok(value) = text.parse::<Decimal>() {
        return Typed::Number(within(value, kind).to_string());
    }
    if !is_finished {
        return Typed::Unfinished;
    }
    // Whole numbers are counts, nobody calculates them.
    match decimal::evaluate(text, &|_| None) {
        Ok(value) if !matches!(kind, Kind::Whole { .. }) => {
            Typed::Number(within(value.round_places(CALCULATED), kind).to_string())
        }
        _ => Typed::Wrong,
    }
}

/// The number after some steps up or down, as with a wheel. `length` is how far a step goes for something measured in
/// units of a part; everything else has steps of its own.
pub fn stepped(value: &str, kind: &Kind, steps: i32, length: Decimal) -> Option<String> {
    let step = match kind {
        Kind::Whole { .. } => Decimal::ONE,
        Kind::Number { unit: Unit::Angle | Unit::Percent, .. } => Decimal::ONE,
        Kind::Number { unit: Unit::None, .. } => Decimal::new(1, 2),
        _ => length,
    };
    let value: Decimal = value.trim().parse().ok()?;
    let digits = step.stripped().scale().max(2);
    Some(within((value + step * Decimal::from(steps)).round_places(digits), kind).to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop")]

    use super::*;

    const LENGTH: Kind = Kind::Number { least: Decimal::new(-100, 0), most: Decimal::new(100, 0), unit: Unit::Length };
    const COUNT: Kind = Kind::Whole { least: 1, most: 20 };

    fn number(text: &str) -> Typed {
        Typed::Number(text.into())
    }

    /// proves: DLG-001 DLG-005 DLG-007
    #[test]
    fn numbers_count_at_once_and_formulas_when_finished() {
        assert_eq!(typed("1.23456789012", &LENGTH, false), number("1.23456789012"));
        assert_eq!(typed("250", &LENGTH, false), number("100"));
        assert_eq!(typed("2*3", &LENGTH, false), Typed::Unfinished);
        assert_eq!(typed("2*3", &LENGTH, true), number("6"));
        assert_eq!(typed("1./3", &LENGTH, true), number(".33333333"));
        assert_eq!(typed("-", &LENGTH, true), Typed::Wrong);
        assert_eq!(typed("7", &COUNT, false), number("7"));
        assert_eq!(typed("0", &COUNT, false), number("1"));
        assert_eq!(typed("2*3", &COUNT, true), Typed::Wrong);
    }

    /// proves: DLG-001a DLG-003
    #[test]
    fn steps_have_the_size_of_the_grid_and_short_results() {
        let grid = Decimal::new(5, 1);
        assert_eq!(stepped("1.23456789", &LENGTH, 1, grid).unwrap(), "1.73");
        assert_eq!(stepped("99.9", &LENGTH, 3, grid).unwrap(), "100");
        assert_eq!(stepped("1", &LENGTH, -1, Decimal::new(1, 4)).unwrap(), ".9999");
        assert_eq!(stepped("19", &COUNT, 5, grid).unwrap(), "20");
        assert_eq!(stepped("much", &LENGTH, 1, grid), None);
    }
}
