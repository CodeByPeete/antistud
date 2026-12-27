mod fonts;

use decimal::Decimal;
use ldraw::{Change, Colour, Shape};
use mesh::Vector;
use mesh::plane::{Flat, area, bounds, divided, winding};

use crate::primitive::made;
use crate::settings::{Kind, Unit, WrongSetting, choice, settings};
use crate::tool::{Input, Operation, Output, Refusal, Section};
pub use fonts::{Fonts, Unreadable};
use fonts::{Letter, letters};

choice! {
    /// What is behind the letters.
    pub enum Background {
        /// A rectangle behind the whole text.
        One = "one", "One for the whole text";
        /// A rectangle behind every letter.
        Each = "each", "One for each letter";
        /// Nothing.
        None = "none", "None";
    }
}

/// The colour of the background.
const BEHIND: Colour = Colour::Direct([0xF2, 0xF2, 0xE5]);
/// Outlines with a smaller area are left out.
const LEAST_AREA: f64 = 1e-5;
/// Places of coordinates.
const PLACES: i32 = 3;
/// How many of the smallest steps between coordinates are 1.
const STEPS: f64 = 1000.0;
/// More characters or corners than this are refused.
const CHARACTERS: usize = 1000;
const CORNERS: usize = 200_000;

settings! {
    /// Writes a text with triangles.
    pub struct MakeText {
        /// What to write.
        text: String = String::new(), "Text", Kind::Text, "";
        /// The font.
        font: String = Fonts::BUILT_IN.to_owned(), "Font", Kind::Font, "";
        /// The size of the font.
        size: u32 = 32, "Font size", Kind::Whole { least: 1, most: 1000 },
            "Curves are divided at this size. The height says how large the text gets.";
        /// The colour of the letters.
        colour: Colour = Colour::Direct([0x19, 0x19, 0x19]), "Colour", Kind::Colour, "";
        /// The height of the letters.
        height: Decimal = Decimal::new(100, 0), "Height",
            Kind::Number { least: Decimal::new(1, 4), most: Decimal::new(10000, 0), unit: Unit::Length },
            "The height of the highest letter.";
        /// How exact curves are.
        flatness: Decimal = Decimal::new(2, 1), "Coarseness of curves",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(1000, 0), unit: Unit::None },
            "The largest distance from a curve to its straight lines, at the size of the font.";
        /// What is behind the letters.
        background: Background = Background::One, "Background", Background::KIND, "";
        /// Around the letters.
        margin: Decimal = Decimal::ONE, "Margin",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(100, 0), unit: Unit::Percent },
            "Of the width and the height of what is in front.", when "background" = ["one", "each"];
    }
}

impl MakeText {
    /// The triangles of some letters and what is behind them, with the letters so many times larger. Their corners
    /// are in the smallest steps between coordinates.
    fn triangles(&self, letters: &[Letter], scale: f64) -> Vec<(Colour, [Flat; 3])> {
        let [least, most] = bounds(letters.iter().flat_map(|letter| &letter.outlines).flatten());
        // Corners are whole numbers of the smallest step from here on, so that no triangle turns over by rounding.
        let placed = |corner: Flat| corner.map(|value| (value * scale * STEPS).round());
        let letters = letters.iter().map(|letter| -> Vec<Vec<Flat>> {
            let outlines = letter.outlines.iter().filter(|outline| area(outline).abs() >= LEAST_AREA);
            outlines.map(|outline| outline.iter().copied().map(placed).collect()).collect()
        });
        let letters: Vec<_> = letters.collect();
        if letters.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        let margin = [0, 1].map(|axis| (most[axis] - least[axis]) * self.margin.to_f64() / 100.0);
        let ([left, top], [right, bottom]) =
            ([0, 1].map(|axis| least[axis] - margin[axis]), [0, 1].map(|axis| most[axis] + margin[axis]));
        let frame = [[left, top], [right, top], [right, bottom], [left, bottom]].map(placed);
        let behind = (self.background != Background::None).then_some(BEHIND);
        let outlines = letters.iter().flatten().map(Vec::as_slice);
        let triangles = divided(outlines.chain(behind.map(|_| &frame[..])));
        let letters: Vec<_> = letters.iter().map(|outlines| (bounds(outlines.iter().flatten()), outlines)).collect();
        let coloured = triangles.into_iter().filter_map(|triangle| {
            let middle = [0, 1].map(|axis| triangle.iter().map(|corner| corner[axis]).sum::<f64>() / 3.0);
            let is_in = |([least, most], outlines): &([Flat; 2], &Vec<Vec<Flat>>)| {
                (0..2).all(|axis| (least[axis]..=most[axis]).contains(&middle[axis]))
                    && outlines.iter().map(|outline| winding(outline, middle)).sum::<i32>() != 0
            };
            let colour = if letters.iter().any(is_in) { Some(self.colour) } else { behind };
            Some((colour?, triangle))
        });
        coloured.collect()
    }
}

impl Operation for MakeText {
    const ID: &'static str = "text";
    const TITLE: &'static str = "Text";
    const SECTION: Section = Section::Make;
    const FORMERLY: &'static [&'static str] = &["Txt2Dat"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let text = self.text.trim();
        if text.is_empty() {
            return Err(Refusal::Impossible("There is no text yet".into()));
        }
        if text.chars().count() > CHARACTERS {
            return Err(WrongSetting { id: "text".into() }.into());
        }
        let font = input.fonts.get(&self.font).ok_or_else(|| WrongSetting { id: "font".into() })?;
        let letters = letters(&font, text, self.size, self.flatness.to_f64())
            .map_err(|_| Refusal::Impossible("The font can't draw this text".into()))?;
        let highest = letters.iter().map(|letter| letter.height).fold(0.0, f64::max);
        if highest <= 0.0 {
            return Err(Refusal::Impossible("The font has nothing to draw for this text".into()));
        }
        if letters.iter().flat_map(|letter| &letter.outlines).map(Vec::len).sum::<usize>() > CORNERS {
            return Err(Refusal::Impossible("The text gets too many triangles, make its curves coarser".into()));
        }
        let groups = letters.chunks(if self.background == Background::One { letters.len() } else { 1 });
        let scale = self.height.to_f64() / highest;
        // The front is where the text can be read.
        let shape = |(colour, corners): (Colour, [Flat; 3])| {
            let point = |[x, y]: Flat| Vector([x, y, 0.0].map(f64::round)).to() * Decimal::new(1, PLACES);
            Shape::triangle(colour, corners.map(point)).flipped()
        };
        let shapes: Vec<Shape> = groups.flat_map(|group| self.triangles(group, scale)).map(shape).collect();
        let mut output = made(input.place, &shapes);
        if let Some(Change::Insert(_, lines)) = output.edit.changes.first_mut() {
            let height = self.height.stripped();
            let about = [
                format!("0 !LPE Font         : {}", self.font),
                format!("0 !LPE Font size    : {}", self.size),
                format!("0 !LPE Height (LDU) : {height}"),
            ];
            lines.splice(..0, about);
        }
        Ok(output)
    }
}
