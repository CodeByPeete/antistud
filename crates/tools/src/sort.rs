use std::cmp::Reverse;
use std::collections::BTreeMap;

use ldraw::{Change, Colour, Document, Drawn, Edit, LineId, Meaning, TextureLine};

use crate::Selection;
use crate::settings::{Kind, choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Select};

choice! {
    /// What decides the order of lines.
    pub enum Order {
        /// The first number of the line.
        Type = "type", "Line type";
        /// The colour.
        Colour = "colour", "Colour";
        /// The first number, then the colour.
        TypeAndColour = "type-and-colour", "Line type, then colour";
    }
}

choice! {
    /// Which lines are sorted.
    pub enum Range {
        /// All.
        Everything = "everything", "Whole part";
        /// Those from the first to the last that is selected.
        Selection = "selection", "From the first to the last selected line";
    }
}

settings! {
    /// Puts lines in order.
    pub struct Sort {
        /// What decides.
        by: Order = Order::Type, "Sort by", Order::KIND, "";
        /// Whether the largest comes first.
        descending: bool = false, "Largest first", Kind::Switch, "";
        /// Which lines.
        range: Range = Range::Everything, "Lines", Range::KIND, "";
        /// Whether remarks and commands move too.
        mixed: bool = false, "Move remarks and commands too", Kind::Switch,
            "Otherwise they stay where they are, and only the lines between them are sorted.";
    }
}

/// Lines that stay together: a command for the next line and that line.
struct Block {
    positions: Vec<usize>,
    kind: char,
    /// Nothing comes first, then colours of the palette, then mixed ones.
    colour: Option<(bool, u32)>,
}

impl Block {
    /// Remarks, commands and what can't be read.
    fn is_fixed(&self) -> bool {
        !matches!(self.kind, '1'..='5')
    }
}

fn blocks(document: &Document, range: std::ops::RangeInclusive<usize>) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut waiting: Vec<usize> = Vec::new();
    for position in range {
        let Some(line) = document.line_at(position) else { continue };
        let alone = |position: usize| Block { positions: vec![position], kind: '0', colour: None };
        match line.meaning() {
            Meaning::InvertNext => waiting.push(position),
            Meaning::Texture(command) if matches!(**command, TextureLine::Next(_)) => waiting.push(position),
            Meaning::Blank if !waiting.is_empty() => waiting.push(position),
            meaning => {
                let kind = line.text().trim_start().chars().next().unwrap_or('0');
                let colour = match Drawn::of(meaning) {
                    Some(Drawn::Shape(shape)) if kind != '0' => Some(shape.colour),
                    Some(Drawn::Reference(reference)) if kind != '0' => Some(reference.colour),
                    _ => None,
                };
                let colour = colour.map(|colour| match colour {
                    Colour::Code(code) => (false, code),
                    Colour::Direct([red, green, blue]) => (true, u32::from_be_bytes([0, red, green, blue])),
                });
                // Only something that is drawn is worth waiting for.
                if colour.is_none() {
                    blocks.extend(waiting.drain(..).map(alone));
                }
                let positions = waiting.drain(..).chain([position]).collect();
                blocks.push(Block { positions, kind, colour });
            }
        }
    }
    blocks.extend(waiting.into_iter().map(|position| Block { positions: vec![position], kind: '0', colour: None }));
    blocks
}

impl Operation for Sort {
    const ID: &'static str = "sort";
    const TITLE: &'static str = "Sort lines";
    const FORMERLY: &'static [&'static str] = &["Sort", "Sort Content"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let document = input.document;
        let range = match self.range {
            Range::Everything => 0..=document.len().saturating_sub(1),
            Range::Selection => {
                let positions = input.selection.lines.iter().filter_map(|id| document.position(*id));
                let (first, last) = positions.fold((usize::MAX, 0), |(first, last), at| (first.min(at), last.max(at)));
                if first > last {
                    return Err(Refusal::NeedsSelection("lines".into()));
                }
                first..=last
            }
        };
        let start = *range.start();
        let mut blocks = blocks(document, range);
        for run in blocks.chunk_by_mut(|a, b| self.mixed || !a.is_fixed() && !b.is_fixed()) {
            let key = |block: &Block| match self.by {
                Order::Type => (block.kind, None),
                Order::Colour => ('0', block.colour),
                Order::TypeAndColour => (block.kind, block.colour),
            };
            // Both ways keep the order of equal lines.
            if self.descending {
                run.sort_by_key(|block| Reverse(key(block)));
            } else {
                run.sort_by_key(key);
            }
        }
        let order: Vec<usize> = blocks.into_iter().flat_map(|block| block.positions).collect();
        let (edit, selection) = reorder(document, start, &order, input.selection);
        let count = Count::new(edit.changes.len(), "line moved", "lines moved");
        Ok(Output { edit, select: Select::These(selection), counts: vec![count] })
    }
}

/// The Edit that puts lines in another order, and what is selected afterwards. `order` has the positions of the lines
/// that go to `start`, `start + 1` and so on; they must be the same positions.
pub fn reorder(document: &Document, start: usize, order: &[usize], selection: &Selection) -> (Edit, Selection) {
    let mut places: BTreeMap<LineId, LineId> = BTreeMap::new();
    let mut edit = Edit::default();
    for (to, from) in order.iter().enumerate() {
        let (Some(old), Some(new)) = (document.line_at(start + to), document.line_at(*from)) else { continue };
        places.insert(new.id(), old.id());
        if old.text() != new.text() {
            edit.changes.push(Change::Replace(old.id(), new.text().to_owned()));
        }
    }
    let place = |id: LineId| places.get(&id).copied().unwrap_or(id);
    let selection = Selection {
        lines: selection.lines.iter().map(|id| place(*id)).collect(),
        inside: selection.inside.iter().map(|(id, at)| (place(*id), *at)).collect(),
        points: selection.points.clone(),
    };
    (edit, selection)
}
