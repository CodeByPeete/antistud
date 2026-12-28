use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use imbl::Vector as Shared;
use serde::{Deserialize, Serialize};

use crate::meaning::{Meaning, Shape};
use crate::parse::{Constants, names_constants, parse};

/// Names one line for as long as it exists, wherever it moves and however its text changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LineId(u64);

impl LineId {
    /// The name as a number, for places that can only keep numbers.
    pub const fn number(self) -> u64 {
        self.0
    }

    /// The name with this number.
    pub const fn from_number(number: u64) -> Self {
        Self(number)
    }
}

/// One line of a part file.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    id: LineId,
    /// Written when somebody asks for it, if the line was changed through its [`Shape`].
    text: OnceLock<Box<str>>,
    ending: Ending,
    meaning: Meaning,
    /// Whether it defines or uses names for numbers.
    names_constants: bool,
}

impl Line {
    /// The lasting name of the line.
    pub const fn id(&self) -> LineId {
        self.id
    }

    /// Exactly what is written, without the line break.
    pub fn text(&self) -> &str {
        self.text.get_or_init(|| match &self.meaning {
            Meaning::Shape(shape) => shape.to_string().into(),
            _ => Box::default(),
        })
    }

    /// What it says.
    pub const fn meaning(&self) -> &Meaning {
        &self.meaning
    }
}

/// How a line is separated from the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Ending {
    /// The usual one in part files.
    #[default]
    CrLf,
    Lf,
    Cr,
}

impl Ending {
    const fn text(self) -> &'static str {
        match self {
            Self::CrLf => "\r\n",
            Self::Lf => "\n",
            Self::Cr => "\r",
        }
    }
}

/// How characters are stored in the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Encoding {
    #[default]
    Utf8,
    /// With a mark in front.
    MarkedUtf8,
    /// One byte per character, in files older than UTF-8.
    Latin1,
}

/// Where new lines go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// Before the first line.
    Start,
    /// Right behind this line.
    After(LineId),
    /// Behind the last line that isn't empty.
    End,
}

/// One part of an [`Edit`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    /// The line says something else now.
    Replace(LineId, String),
    /// The line says this shape now. The same as writing it, but quick enough for thousands of lines in every picture.
    Reshape(LineId, Arc<Shape>),
    /// The line is gone.
    Remove(LineId),
    /// New lines, in this order.
    Insert(Place, Vec<String>),
}

/// The only thing that turns one [`Document`] into the next. Its changes all refer to the Document it is applied to,
/// so their order only matters for lines inserted at the same place.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// What changes.
    pub changes: Vec<Change>,
}

impl Edit {
    /// Whether nothing changes.
    pub fn is_empty(&self) -> bool {
        self.changes.iter().all(|change| matches!(change, Change::Insert(_, texts) if texts.is_empty()))
    }
}

impl FromIterator<Change> for Edit {
    fn from_iter<I: IntoIterator<Item = Change>>(changes: I) -> Self {
        Self { changes: changes.into_iter().collect() }
    }
}

/// The Edit was made for a Document that has a line this one doesn't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outdated(pub LineId);

impl fmt::Display for Outdated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the part was changed in the meantime")
    }
}

impl std::error::Error for Outdated {}

/// What an [`Edit`] led to.
#[derive(Clone, Debug)]
pub struct Applied {
    /// The next Document.
    pub document: Document,
    /// The lines that are new in it, in their order.
    pub inserted: Vec<LineId>,
}

/// What is different between two Documents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Difference {
    /// Lines that are gone.
    pub removed: Vec<LineId>,
    /// Lines that are new or say something else.
    pub changed: Vec<LineId>,
    /// Whether lines that were in both kept their positions.
    pub same_positions: bool,
}

/// The text of a part and what it means. It never changes: an [`Edit`] makes a new one that shares all other lines.
///
/// There is always at least one line. As in every text editor, a line break at the end is followed by an empty line.
///
/// Sent to another program, it comes back with the same names of lines.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub struct Document {
    lines: Shared<Arc<Line>>,
    positions: Arc<OnceLock<HashMap<LineId, usize>>>,
    next: u64,
    encoding: Encoding,
}

/// A [`Document`] on its way to another program.
#[derive(Serialize, Deserialize)]
struct Sent {
    lines: Vec<(LineId, Box<str>, Ending)>,
    next: u64,
    encoding: Encoding,
}

impl From<Document> for Sent {
    fn from(document: Document) -> Self {
        let lines = document.lines.iter().map(|line| (line.id, line.text().into(), line.ending)).collect();
        Self { lines, next: document.next, encoding: document.encoding }
    }
}

impl From<Sent> for Document {
    fn from(sent: Sent) -> Self {
        let mut constants = Constants::default();
        let line = |(id, text, ending): (_, Box<str>, _)| Arc::new(Line::new(id, &text, ending, &mut constants));
        let lines = sent.lines.into_iter().map(line).collect();
        Self { lines, positions: Arc::default(), next: sent.next, encoding: sent.encoding }
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::parse("")
    }
}

impl PartialEq for Document {
    /// Whether both hold the same text.
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && self.lines.iter().zip(&other.lines).all(|(a, b)| Arc::ptr_eq(a, b) || a.text() == b.text())
    }
}

impl Document {
    /// Reads a file. Everything is accepted; [`Document::write`] gives back the same bytes.
    pub fn read(bytes: &[u8]) -> Self {
        let (encoding, text) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
            Some(rest) if std::str::from_utf8(rest).is_ok() => (Encoding::MarkedUtf8, String::from_utf8_lossy(rest)),
            _ => match std::str::from_utf8(bytes) {
                Ok(text) => (Encoding::Utf8, Cow::Borrowed(text)),
                Err(_) => (Encoding::Latin1, Cow::Owned(bytes.iter().map(|byte| char::from(*byte)).collect())),
            },
        };
        Self { encoding, ..Self::parse(&text) }
    }

    /// The bytes of the file.
    pub fn write(&self) -> Vec<u8> {
        let text = self.text();
        match self.encoding {
            Encoding::Utf8 => text.into_bytes(),
            Encoding::MarkedUtf8 => [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
            Encoding::Latin1 if text.chars().all(|c| u32::from(c) < 256) => text.chars().map(|c| c as u8).collect(),
            Encoding::Latin1 => text.into_bytes(),
        }
    }

    /// Reads text with any kind of line breaks.
    pub fn parse(text: &str) -> Self {
        let mut lines = Vec::new();
        let mut rest = text;
        let mut constants = Constants::default();
        let mut push = |text: &str, ending| {
            let line = Line::new(LineId(lines.len() as u64), text, ending, &mut constants);
            lines.push(Arc::new(line));
        };
        while let Some(at) = rest.find(['\r', '\n']) {
            let ending = match rest.as_bytes()[at..] {
                [b'\r', b'\n', ..] => Ending::CrLf,
                [b'\n', ..] => Ending::Lf,
                _ => Ending::Cr,
            };
            push(&rest[..at], ending);
            rest = &rest[at + ending.text().len()..];
        }
        push(rest, Ending::default());
        // The last line has no break of its own; if one is added behind it, it is like the others.
        if let [.., before, last] = lines.as_mut_slice() {
            Arc::make_mut(last).ending = before.ending;
        }
        Self { next: lines.len() as u64, lines: lines.into(), positions: Arc::default(), encoding: Encoding::Utf8 }
    }

    /// The whole text.
    pub fn text(&self) -> String {
        let length = self.lines.iter().map(|line| line.text().len() + 2).sum();
        let mut text = String::with_capacity(length);
        for (at, line) in self.lines.iter().enumerate() {
            text.push_str(line.text());
            if at + 1 < self.lines.len() {
                text.push_str(line.ending.text());
            }
        }
        text
    }

    /// All lines from the top. A line that didn't change is the same `Arc` in every Document.
    pub fn lines(&self) -> impl DoubleEndedIterator<Item = &Arc<Line>> + ExactSizeIterator {
        self.lines.iter()
    }

    /// How many lines there are, at least one.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether there is no text at all.
    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].text().is_empty()
    }

    /// The line at a position, counted from 0.
    pub fn line_at(&self, position: usize) -> Option<&Arc<Line>> {
        self.lines.get(position)
    }

    /// Where a line stands, counted from 0.
    pub fn position(&self, id: LineId) -> Option<usize> {
        let positions =
            self.positions.get_or_init(|| self.lines.iter().enumerate().map(|(at, line)| (line.id, at)).collect());
        positions.get(&id).copied()
    }

    /// The line with this name.
    pub fn line(&self, id: LineId) -> Option<&Arc<Line>> {
        self.line_at(self.position(id)?)
    }

    /// Makes the next Document.
    pub fn apply(&self, edit: &Edit) -> Result<Applied, Outdated> {
        let known = |id: LineId| self.position(id).ok_or(Outdated(id));
        let only_replaces =
            edit.changes.iter().all(|change| matches!(change, Change::Replace(..) | Change::Reshape(..)));
        let mut next = self.clone();
        let mut inserted = Vec::new();
        let mut constants_changed = false;
        if only_replaces {
            // Changing many lines of a tree one by one is slower than making a new one.
            let mut all = (edit.changes.len() > self.len() / 8).then(|| vec![None; self.len()]);
            let (mut following, mut near) = (0, self.lines.focus());
            for change in &edit.changes {
                let (Change::Replace(id, _) | Change::Reshape(id, _)) = change else { continue };
                // Mostly it is the line behind the one before, which is quicker to see than to look up.
                let is_following = near.get(following).is_some_and(|line| line.id == *id);
                let at = if is_following { following } else { known(*id)? };
                following = at + 1;
                let Some(before) = near.get(at) else { return Err(Outdated(*id)) };
                let line = match change {
                    Change::Reshape(_, shape) => before.drawing(shape),
                    Change::Replace(_, text) => before.saying(text),
                    _ => continue,
                };
                constants_changed |= line.names_constants || before.names_constants;
                match &mut all {
                    Some(all) => all[at] = Some(Arc::new(line)),
                    None => drop(next.lines.set(at, Arc::new(line))),
                }
            }
            if let Some(all) = all {
                let lines = self.lines.iter().zip(all).map(|(before, new)| new.unwrap_or_else(|| before.clone()));
                next.lines = lines.collect();
            }
        } else {
            enum Fate<'a> {
                Replaced(&'a str),
                Reshaped(&'a Arc<Shape>),
                Removed,
            }
            let mut fates = HashMap::new();
            let mut arrivals: HashMap<usize, Vec<&String>> = HashMap::new();
            for change in &edit.changes {
                match change {
                    Change::Replace(id, text) => {
                        fates.entry(known(*id)?).or_insert(Fate::Replaced(text));
                    }
                    Change::Reshape(id, shape) => {
                        fates.entry(known(*id)?).or_insert(Fate::Reshaped(shape));
                    }
                    Change::Remove(id) => {
                        fates.insert(known(*id)?, Fate::Removed);
                    }
                    Change::Insert(place, texts) => {
                        let at = match place {
                            Place::Start => 0,
                            Place::After(id) => known(*id)? + 1,
                            Place::End => self.content_end(),
                        };
                        arrivals.entry(at).or_default().extend(texts);
                    }
                }
            }
            let mut lines = Vec::with_capacity(self.lines.len() + arrivals.len());
            let ending = self.lines[0].ending;
            constants_changed = arrivals.values().flatten().any(|text| names_constants(text));
            let mut insert = |lines: &mut Vec<Arc<Line>>, at: usize| {
                for text in arrivals.get(&at).into_iter().flatten() {
                    let id = LineId(next.next);
                    next.next += 1;
                    inserted.push(id);
                    lines.push(Arc::new(Line::new(id, text, ending, &mut Constants::default())));
                }
            };
            for (at, line) in self.lines.iter().enumerate() {
                insert(&mut lines, at);
                match fates.get(&at) {
                    None => lines.push(line.clone()),
                    Some(Fate::Removed) => constants_changed |= line.names_constants,
                    Some(Fate::Reshaped(shape)) => {
                        constants_changed |= line.names_constants;
                        lines.push(Arc::new(line.drawing(shape)));
                    }
                    Some(Fate::Replaced(text)) => {
                        let new = line.saying(text);
                        constants_changed |= new.names_constants || line.names_constants;
                        lines.push(Arc::new(new));
                    }
                }
            }
            insert(&mut lines, self.lines.len());
            if lines.is_empty() {
                let id = LineId(next.next);
                next.next += 1;
                lines.push(Arc::new(Line::new(id, "", ending, &mut Constants::default())));
            }
            next.lines = lines.into();
            next.positions = Arc::default();
        }
        if constants_changed {
            next.resolve_constants();
        }
        Ok(Applied { document: next, inserted })
    }

    /// Whether both are the same Document, not only the same text.
    pub fn is_same(&self, other: &Self) -> bool {
        self.lines.ptr_eq(&other.lines)
    }

    /// The Edit that puts other lines in the place of those at some positions. Lines keep their names as long as
    /// there is a new one for them.
    pub fn splice(&self, positions: Range<usize>, texts: &[&str]) -> Edit {
        let old: Vec<&Arc<Line>> = self.lines.iter().skip(positions.start).take(positions.len()).collect();
        let mut changes: Vec<Change> = old
            .iter()
            .zip(texts)
            .filter(|(line, text)| line.text() != **text)
            .map(|(line, text)| Change::Replace(line.id, (*text).to_owned()))
            .collect();
        changes.extend(old.iter().skip(texts.len()).map(|line| Change::Remove(line.id)));
        if texts.len() > old.len() {
            let before = (positions.start + old.len()).checked_sub(1).and_then(|at| self.line_at(at));
            let place = before.map_or(Place::Start, |line| Place::After(line.id));
            changes.push(Change::Insert(place, texts[old.len()..].iter().map(|text| (*text).to_owned()).collect()));
        }
        Edit { changes }
    }

    /// The positions of the lines that stand at some positions in `other`, an earlier or later Document of the same
    /// part. Lines that are only in `other` have an empty place here, behind the line that they follow there.
    pub fn positions_from(&self, other: &Self, positions: Range<usize>) -> Range<usize> {
        let behind = |at: usize| {
            let lines = other.lines.iter().take(at).rev();
            lines.filter_map(|line| self.position(line.id)).next().map_or(0, |position| position + 1)
        };
        let is_to_end = positions.end >= other.len();
        let mut known = other.lines.iter().skip(positions.start).take(positions.len());
        let first = known.find_map(|line| self.position(line.id)).filter(|_| positions.start > 0);
        let start = first.unwrap_or_else(|| behind(positions.start));
        start..if is_to_end { self.len() } else { behind(positions.end).max(start) }
    }

    /// The position behind the last line with text.
    fn content_end(&self) -> usize {
        let empty = self.lines.iter().rev().take_while(|line| line.text().trim_ascii().is_empty()).count();
        self.lines.len() - empty
    }

    /// Reads again all lines that depend on constants, from the top.
    fn resolve_constants(&mut self) {
        let mut constants = Constants::default();
        for at in 0..self.lines.len() {
            let line = &self.lines[at];
            if !line.names_constants {
                continue;
            }
            let new = Line::new(line.id, line.text(), line.ending, &mut constants);
            if new.meaning != line.meaning {
                self.lines.set(at, Arc::new(new));
            }
        }
    }

    /// The positions of lines in `before` that say something else now, each with the positions of the lines that are
    /// there instead. Both are in order and none touches another.
    pub fn changed_ranges(&self, before: &Self) -> Vec<(Range<usize>, Range<usize>)> {
        let same = |pair: &(&Arc<Line>, &Arc<Line>)| Arc::ptr_eq(pair.0, pair.1);
        if self.len() != before.len() {
            let start = self.lines.iter().zip(&before.lines).take_while(same).count();
            let longest = self.len().min(before.len()) - start;
            let end = self.lines.iter().rev().zip(before.lines.iter().rev()).take(longest).take_while(same).count();
            return vec![(start..before.len() - end, start..self.len() - end)];
        }
        let mut ranges: Vec<Range<usize>> = Vec::new();
        let pairs = self.lines.iter().zip(&before.lines).enumerate();
        for (at, _) in pairs.filter(|(_, pair)| !same(pair)) {
            match ranges.last_mut() {
                Some(last) if last.end == at => last.end += 1,
                _ => ranges.push(at..at + 1),
            }
        }
        ranges.into_iter().map(|range| (range.clone(), range)).collect()
    }

    /// What is different in `self` compared with an earlier or later Document of the same part.
    pub fn difference(&self, other: &Self) -> Difference {
        let same = |pair: &(&Arc<Line>, &Arc<Line>)| Arc::ptr_eq(pair.0, pair.1);
        let start = self.lines.iter().zip(&other.lines).take_while(same).count();
        let longest = self.len().min(other.len()) - start;
        let end = self.lines.iter().rev().zip(other.lines.iter().rev()).take(longest).take_while(same).count();
        let mut before: HashMap<LineId, (usize, &Arc<Line>)> = (start..other.len() - end)
            .zip(other.lines.iter().skip(start))
            .map(|(at, line)| (line.id, (at, line)))
            .collect();
        let mut result = Difference { same_positions: self.len() == other.len(), ..Difference::default() };
        for (at, line) in (start..self.len() - end).zip(self.lines.iter().skip(start)) {
            match before.remove(&line.id) {
                Some((old_at, old)) => {
                    result.same_positions &= old_at == at;
                    if !Arc::ptr_eq(old, line) {
                        result.changed.push(line.id);
                    }
                }
                None => {
                    result.same_positions = false;
                    result.changed.push(line.id);
                }
            }
        }
        result.removed = before.into_keys().collect();
        result.removed.sort_unstable();
        result
    }
}

impl Line {
    fn new(id: LineId, text: &str, ending: Ending, constants: &mut Constants) -> Self {
        let meaning = parse(text, constants);
        if let Meaning::Constant(constant) = &meaning {
            constants.define(constant);
        }
        Self { id, text: OnceLock::from(Box::from(text)), ending, meaning, names_constants: names_constants(text) }
    }

    /// Whether it defines or uses names for numbers, so that it means something else among other lines.
    pub const fn names_constants(&self) -> bool {
        self.names_constants
    }

    fn saying(&self, text: &str) -> Self {
        Self::new(self.id, text, self.ending, &mut Constants::default())
    }

    fn drawing(&self, shape: &Arc<Shape>) -> Self {
        let meaning = Meaning::Shape(shape.clone());
        Self { id: self.id, text: OnceLock::new(), ending: self.ending, meaning, names_constants: false }
    }
}
