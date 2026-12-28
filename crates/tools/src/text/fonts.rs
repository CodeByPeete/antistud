use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use mesh::plane::{Flat, bends, bounds, straighten};
use serde::{Deserialize, Serialize};
use skrifa::font::name::NameId;
use skrifa::{DrawMemory, Font, PathSink, ScaleError, ScalerFont};

/// The contents of font files (TrueType or OpenType) by the names that people choose them by. [`Fonts::BUILT_IN`] is
/// always there.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fonts(BTreeMap<String, Arc<[u8]>>);

impl fmt::Debug for Fonts {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_list().entries(self.0.keys()).finish()
    }
}

/// A file that isn't a font that can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl fmt::Display for Unreadable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("this is no font that can be read")
    }
}

impl std::error::Error for Unreadable {}

impl Fonts {
    /// The font that needs no file.
    pub const BUILT_IN: &str = "JetBrains Mono Regular";

    /// Adds a font by the content of its file. If the file holds several fonts, the one with this full name is used, or
    /// the first one.
    pub fn add(&mut self, name: &str, file: impl Into<Arc<[u8]>>) -> Result<(), Unreadable> {
        let file = file.into();
        read(name, &file).ok_or(Unreadable)?;
        self.0.insert(name.to_owned(), file);
        Ok(())
    }

    /// The names of all fonts in the order of the alphabet.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let names: BTreeSet<_> = self.0.keys().map(String::as_str).chain([Self::BUILT_IN]).collect();
        names.into_iter()
    }

    /// The same with only one of them.
    #[must_use]
    pub fn only(&self, name: &str) -> Self {
        Self(self.0.get_key_value(name).map(|(name, file)| (name.clone(), file.clone())).into_iter().collect())
    }

    /// The font with this name.
    pub(super) fn get(&self, name: &str) -> Option<Font> {
        match self.0.get(name) {
            Some(file) => read(name, file),
            None if name == Self::BUILT_IN => {
                Font::new(&include_bytes!("../../fonts/JetBrainsMono-Regular.ttf")[..], 0)
            }
            None => None,
        }
    }
}

fn read(name: &str, file: &Arc<[u8]>) -> Option<Font> {
    let file: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(file.clone());
    let first = Font::new(file.clone(), 0).filter(|font| font.num_glyphs() > 0)?;
    let mut others = (0..).map_while(|index| Font::new(file.clone(), index));
    let is_wanted = |font: &Font| full_name(font).is_some_and(|full| full == name);
    others.find(is_wanted).or(Some(first))
}

fn full_name(font: &Font) -> Option<String> {
    Some(font.names().get(NameId::FULL_NAME)?.english_or_first()?.name().chars().collect())
}

/// A letter at its place in a line of text that begins at 0. Y goes down.
pub(super) struct Letter {
    /// Its closed outlines, which consist of straight lines. What they go around in sum is filled.
    pub outlines: Vec<Vec<Flat>>,
    /// How high it is, including the bends of its curves.
    pub height: f64,
}

/// The letters of a text one after the other, without any further typography. A curve is divided until its control points
/// are nearer to the straight lines than `flatness`. The size is the one of the usual square of a letter.
pub(super) fn letters(
    font: &Font,
    text: &str,
    size: u32,
    flatness: f64,
) -> impl Iterator<Item = Result<Letter, ScaleError>> {
    let scaled = ScalerFont::unhinted(font.clone(), Some(size as f32));
    let mut from = 0.0;
    text.chars().filter(|character| !character.is_control()).map(move |character| {
        let glyph = font.charmap().map_unicode(character).unwrap_or_default();
        let mut pen = Pen { from, flatness, outlines: Vec::new(), curve: Vec::new(), bends: Vec::new() };
        if let Some(outline) = scaled.outline(glyph) {
            outline.draw(DrawMemory::Scratch, &mut pen)?;
        }
        // The original has whole steps between letters, as on a screen.
        from += f64::from(font.glyph_metrics().scaled_f32(size as f32).h_advance(glyph)).round();
        let [[_, highest], [_, lowest]] = bounds(pen.outlines.iter().flatten().chain(&pen.bends));
        for outline in &mut pen.outlines {
            outline.dedup();
            if outline.len() > 1 && outline.first() == outline.last() {
                outline.pop();
            }
        }
        Ok(Letter { outlines: pen.outlines, height: (lowest - highest).max(0.0) })
    })
}

/// Turns what a font draws into straight lines.
struct Pen {
    from: f64,
    flatness: f64,
    outlines: Vec<Vec<Flat>>,
    /// The place of the pen, then the points of the curve it draws.
    curve: Vec<Flat>,
    /// Where curves turn from up to down or back.
    bends: Vec<Flat>,
}

impl Pen {
    fn draw(&mut self, points: &[[f32; 2]]) {
        self.curve.extend(points.iter().map(|[x, y]| [self.from + f64::from(*x), -f64::from(*y)]));
        self.bends.extend(bends(&self.curve));
        if let Some(outline) = self.outlines.last_mut() {
            straighten(&self.curve, self.flatness, outline);
        }
        self.curve.drain(..self.curve.len() - 1);
    }
}

impl PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.outlines.push(Vec::new());
        self.curve.clear();
        self.draw(&[[x, y]]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.draw(&[[x, y]]);
    }

    fn quad_to(&mut self, ax: f32, ay: f32, x: f32, y: f32) {
        self.draw(&[[ax, ay], [x, y]]);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.draw(&[[ax, ay], [bx, by], [x, y]]);
    }

    fn close(&mut self) {}
}
