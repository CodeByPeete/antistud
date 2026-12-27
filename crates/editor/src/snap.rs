use decimal::{Decimal, Tidy};
use serde::{Deserialize, Serialize};

/// How far one step goes when something is moved, turned or scaled by hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    /// Units of a part.
    pub shift: Decimal,
    /// Degrees.
    pub turn: Decimal,
    /// How many times as large.
    pub scale: Decimal,
}

/// A size of [`Steps`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapSize {
    /// The smallest steps.
    Fine,
    /// The usual steps.
    #[default]
    Medium,
    /// Large steps.
    Coarse,
    /// From plate to plate: 8 units up and down, 10 units to the sides.
    Plate,
}

/// All sizes and which one is used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snap {
    /// The one that is used.
    pub size: SnapSize,
    /// The steps of each size, in the order of [`SnapSize`].
    pub steps: [Steps; 4],
    /// A length that scaling changes by one shift at a time, or 0 to scale by a factor.
    pub length: Decimal,
}

impl Default for Snap {
    fn default() -> Self {
        let steps = |shift, turn, scale| Steps { shift, turn, scale };
        Self {
            size: SnapSize::Medium,
            steps: [
                steps(Decimal::new(1, 4), Decimal::ONE, Decimal::new(1_001, 3)),
                steps(Decimal::new(1, 2), Decimal::new(1_125, 2), Decimal::new(11, 1)),
                steps(Decimal::ONE, Decimal::new(90, 0), Decimal::TWO),
                steps(Decimal::new(10, 0), Decimal::new(90, 0), Decimal::ONE),
            ],
            length: Decimal::ZERO,
        }
    }
}

impl Snap {
    /// The steps that are used now.
    pub const fn steps(&self) -> &Steps {
        &self.steps[self.size as usize]
    }

    /// How thoroughly traces of rounding may be removed without undoing the smallest steps.
    pub fn tidy(&self) -> Tidy {
        if self.steps().shift < Decimal::new(1, 3) { Tidy::Fine } else { Tidy::Usual }
    }
}
