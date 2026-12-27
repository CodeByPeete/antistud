use std::fmt;

use decimal::Decimal;
use ldraw::Point;
use mesh::{Matrix, Placement, Vector};
use tools::{Axes, turn};

use crate::{Act, Snap};

/// A movement in whole steps, seen from the handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Moves so far along each axis.
    Move(Point),
    /// Moves so far across the picture; these are coordinates of the part.
    Pan(Point),
    /// Turns by degrees around some axes, first x and last z.
    Turn(Axes, Decimal),
    /// Turns by degrees around a direction, seen against it counter-clockwise.
    Roll(Point, Decimal),
    /// Makes everything so many times as large along some axes.
    Scale(Axes, Decimal),
}

impl Motion {
    /// One step forward or back along the axes, as the arrow keys do it. `toward` points to the viewer. Nothing if there
    /// is nothing to do without an axis or while selecting.
    pub fn step(act: Act, axes: Axes, forward: bool, snap: &Snap, toward: Vector) -> Option<Self> {
        let signed = |value: Decimal| if forward { value } else { -value };
        let turn = signed(snap.steps().turn);
        match act {
            _ if axes == Axes::NONE => None,
            Act::Select => None,
            Act::Move | Act::All => Some(Self::Move(snap.along(axes, forward))),
            Act::Rotate if axes == Axes::ALL => Some(Self::Roll(exact(toward), turn)),
            Act::Rotate => Some(Self::Turn(axes, turn)),
            Act::Scale => Some(Self::Scale(axes, snap.factor(if forward { 1 } else { -1 }))),
        }
    }

    /// Whether nothing moves.
    pub fn is_nothing(&self) -> bool {
        match self {
            Self::Move(by) | Self::Pan(by) => *by == Point::ZERO,
            Self::Turn(_, degrees) | Self::Roll(_, degrees) => degrees.is_zero(),
            Self::Scale(_, factor) => *factor == Decimal::ONE,
        }
    }

    /// The same as a placement, if the handles are here.
    pub fn placement(&self, pivot: &Placement<Decimal>) -> Placement<Decimal> {
        let axes = pivot.matrix.columns();
        let matrix = match self {
            _ if self.is_nothing() => Matrix::IDENTITY,
            Self::Move(by) => return Placement::at(pivot.matrix * *by),
            Self::Pan(by) => return Placement::at(*by),
            Self::Turn(around, degrees) => {
                around.each().fold(Matrix::IDENTITY, |turned, axis| turned * rotation(axes[axis], *degrees))
            }
            Self::Roll(around, degrees) => rotation(*around, *degrees),
            Self::Scale(along, factor) => {
                // The part along each axis grows, and nothing else changes: not even by rounding.
                let across = pivot.matrix.inverse().map_or(axes, |inverse| inverse.0);
                along.each().fold(Matrix::IDENTITY, |scaled, axis| {
                    let growing = axes[axis] * (*factor - Decimal::ONE);
                    let rows = [0, 1, 2].map(|row| scaled[row] + across[axis] * growing[row]);
                    Matrix(rows)
                })
            }
        };
        Placement { matrix, offset: Point::ZERO }.around(pivot.offset)
    }
}

impl fmt::Display for Motion {
    /// What people read next to the pointer.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Move(by) => {
                let moved = "XYZ".chars().zip(by.0).filter(|(_, value)| !value.is_zero());
                let words =
                    moved.map(|(axis, value)| format!("{axis} {}{value}", if value.is_negative() { "" } else { "+" }));
                out.write_str(&words.collect::<Vec<_>>().join("  "))
            }
            Self::Pan(by) => write!(out, "{}", by.length().round_places(4)),
            Self::Turn(_, degrees) | Self::Roll(_, degrees) => write!(out, "{degrees}°"),
            Self::Scale(_, factor) => write!(out, "{}%", (*factor * Decimal::new(100, 0)).round_places(2)),
        }
    }
}

/// Turns by degrees around a direction of length 1. Quarter turns around the axes of the part are exact.
fn rotation(around: Point, degrees: Decimal) -> Matrix<Decimal> {
    let (sin, cos) = turn(degrees);
    Matrix::from_columns(
        Vector::AXES
            .map(|axis| axis * cos + around.cross(axis) * sin + around * (around.dot(axis) * (Decimal::ONE - cos))),
    )
}

/// A direction of the screen without the traces of calculating with floats.
pub(super) fn exact(direction: Vector) -> Point {
    const PLACES: i32 = 15;
    direction.map(|value| Decimal::from_f64(value).round_places(PLACES).stripped())
}
