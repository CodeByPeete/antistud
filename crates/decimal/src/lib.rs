//! Exact decimal numbers for coordinates that people type and read.
//!
//! [`Decimal`] is a fixed-size value: sums, products, quotients and roots are rounded to 32
//! significant digits, halves away from zero. [`Decimal::tidy`] removes the traces of rounding,
//! and [`evaluate`] works out a typed formula.

mod formula;
mod number;
mod tidy;
mod trigonometry;

pub use formula::{FormulaError, evaluate};
pub use number::{Decimal, ParseError};
pub use tidy::Tidy;
