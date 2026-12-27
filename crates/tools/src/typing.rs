//! What happens to a number while somebody types it or turns a wheel over it.

use decimal::Decimal;
use ldraw::Point;
use mesh::Vector;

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

/// How many digits an angle shows.
const ANGLE_DIGITS: i32 = 6;

/// A direction as its length, its angle from the z axis and its angle around it, both in degrees.
pub fn spherical(direction: Point) -> [Decimal; 3] {
    let [x, y, z] = direction.map(Decimal::to_f64).0;
    let angles = [x.hypot(y).atan2(z).to_degrees(), y.atan2(x).to_degrees()];
    let [from_z, around_z] = angles.map(|angle| Decimal::from_f64(angle).round_places(ANGLE_DIGITS).stripped());
    [direction.length().round_places(CALCULATED).stripped(), from_z, around_z]
}

/// The direction with this length and these angles, see [`spherical`].
pub fn direction([length, from_z, around_z]: [Decimal; 3]) -> Point {
    let [length, from_z, around_z] = [length, from_z, around_z].map(Decimal::to_f64);
    let ((up, along), (y, x)) = (from_z.to_radians().sin_cos(), around_z.to_radians().sin_cos());
    Vector([length * up * x, length * up * y, length * along])
        .map(|value| Decimal::from_f64(value).round_places(CALCULATED).stripped())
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

    /// proves: DLG-021 DLG-022
    #[test]
    fn a_direction_has_angles() {
        let number = |value| Decimal::new(value, 0);
        assert_eq!(spherical(Vector([0, 0, 2].map(number))), [2, 0, 0].map(number));
        assert_eq!(spherical(Vector([0, -3, 0].map(number))), [3, 90, -90].map(number));
        let slanted = direction([10, 90, 60].map(number));
        assert_eq!(slanted, Vector([number(5), Decimal::new(866_025_404, 8), number(0)]));
        assert_eq!(spherical(slanted), [10, 90, 60].map(number));
        assert_eq!(direction([0, 45, 45].map(number)), Vector([0; 3].map(number)));
    }
}
