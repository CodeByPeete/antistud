use ldraw::{Change, Colour, Document, LineId, Meaning, Paint, Palette};
use tools::Select;

use crate::{Editor, Problem, Step};

/// Reads a colour as people and browsers write it: a number, `0x2RRGGBB` or `#rrggbb`.
pub fn read_colour(text: &str) -> Option<Colour> {
    let text = text.trim();
    text.strip_prefix('#').map_or_else(|| Colour::parse(text), |digits| Colour::parse(&format!("0x2{digits}")))
}

/// All colours by name. Of those with the same name there is only the one with the lowest number.
pub fn colour_table(palette: &Palette) -> Vec<(u32, &Paint)> {
    let mut table: Vec<_> = palette.iter().collect();
    table.sort_by(|(a, one), (b, other)| (one.name.to_lowercase(), a).cmp(&(other.name.to_lowercase(), b)));
    table.dedup_by(|(_, next), (_, first)| next.name.eq_ignore_ascii_case(&first.name));
    table
}

/// The digits of a colour number that somebody types on the number block.
#[derive(Clone, Debug, Default)]
pub struct TypedColour(String);

impl TypedColour {
    /// Takes the next digit. The third one completes the number, which counts if there is such a colour.
    pub fn press(&mut self, digit: char, palette: &Palette) -> Option<u32> {
        self.0.push(digit);
        if self.0.len() < 3 {
            return None;
        }
        let code = std::mem::take(&mut self.0).parse().ok()?;
        palette.iter().any(|(known, _)| known == code).then_some(code)
    }

    /// Forgets the digits until now. Says whether there were any.
    pub fn clear(&mut self) -> bool {
        !std::mem::take(&mut self.0).is_empty()
    }
}

impl Editor {
    /// Gives everything that is selected a colour.
    pub fn colour_selection(&mut self, colour: Colour) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let lines = &part.selection().lines;
        if lines.is_empty() {
            return Err(Problem::NothingSelected);
        }
        let edit =
            lines.iter().filter_map(|line| Some(Change::Replace(*line, coloured(part.document(), *line, colour)?)));
        self.edit(&edit.collect(), Select::Same, Step::New)
    }
}

/// The text of a line with another colour. Nothing if it has none or that one already.
fn coloured(document: &Document, line: LineId, colour: Colour) -> Option<String> {
    let line = document.line(line)?;
    let text = line.text();
    let before = if matches!(line.meaning(), Meaning::Textured(_)) { text.find("!:")? + 2 } else { 0 };
    let start = before + text[before..].find(|c: char| !c.is_whitespace())?;
    let after =
        &text[start..].strip_prefix(['1', '2', '3', '4', '5']).filter(|rest| rest.starts_with(char::is_whitespace))?;
    let from = text.len() - after.trim_start().len();
    let to = from + text[from..].find(char::is_whitespace)?;
    let new = colour.to_string();
    (text[from..to] != new).then(|| format!("{}{new}{}", &text[..from], &text[to..]))
}
