use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use decimal::Decimal;
use mesh::{Vector, VertexKey};
use serde::{Deserialize, Serialize};

use crate::facts::KnownFiles;
use crate::header;
use crate::issue::{Detail, Issue, IssueKind};
use crate::library::Found;
use crate::meaning::{Facing, Fault, Meaning, Point, Reference, Shape, ShapeKind, tidy};
use crate::outline::Drawn;
use crate::solid::Solid;
use crate::{Colour, Document, FileKey, Library, Line, LineId, Palette};

/// Points closer than this are the same.
const SAME: f64 = 0.0001;
/// Corners with a smaller or larger angle are on one line.
const STRAIGHT: std::ops::RangeInclusive<f64> = 0.025..=179.9;
/// How far the length of an axis may be from 1 before it counts as stretched.
const STRETCHED: f64 = 1e-6;

/// How much a quad may be bent, in degrees between its two halves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// More than this is worth a warning.
    pub warning: f64,
    /// More than this is an error.
    pub error: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { warning: 1.0, error: 3.0 }
    }
}

impl Limits {
    /// The angles that make sense as a limit.
    pub const RANGE: std::ops::RangeInclusive<f64> = 0.01..=179.9999;
}

/// Who changes a part. New lines of the header take it from here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Author {
    /// The name in life.
    pub name: String,
    /// The name on ldraw.org.
    pub user: String,
    /// The text of the licence, or nothing for the usual one.
    pub licence: String,
}

/// A part and what is needed to judge it.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// The part.
    pub document: &'a Document,
    /// The name of its file.
    pub name: &'a str,
    /// Where it is in the library, if it is there.
    pub file: Option<&'a FileKey>,
    /// The files it uses. What isn't loaded yet isn't judged yet.
    pub library: &'a Arc<Library>,
    /// The colours that exist.
    pub palette: &'a Arc<Palette>,
    /// How much quads may be bent.
    pub limits: Limits,
    /// Who changes it.
    pub author: &'a Author,
}

/// What is found in one line alone.
type Found1 = (IssueKind, Detail);

/// What makes two lines draw the same.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Content {
    Shape(ShapeKind, [Option<VertexKey>; 4]),
    Reference(Box<(bool, String, [Decimal; 12])>),
}

/// Everything that is wrong with a part. It follows the part: after a change, only what depends on it is looked at
/// again, so that it keeps up with typing in the largest parts.
#[derive(Clone, Debug, Default)]
pub struct Checks {
    seen: Option<Seen>,
    issues: Arc<[Issue]>,
    files: KnownFiles,
    /// What is wrong with single lines.
    own: BTreeMap<LineId, Vec<Found1>>,
    /// Lines that draw the same. The ones that occur once are the most.
    contents: HashMap<Content, Vec<LineId>>,
    /// Contents that occur more than once.
    repeated: BTreeSet<LineId>,
    /// Lines whose meaning depends on those around them.
    neighbourly: BTreeSet<LineId>,
    /// References that are turned inside out by a line before them.
    inverted: BTreeSet<LineId>,
}

/// What was checked the last time.
#[derive(Clone, Debug)]
struct Seen {
    document: Document,
    library: Arc<Library>,
    palette: Arc<Palette>,
    limits: Limits,
    name: Box<str>,
    file: Option<FileKey>,
}

impl Seen {
    fn new(subject: &Subject<'_>) -> Self {
        Self {
            document: subject.document.clone(),
            library: subject.library.clone(),
            palette: subject.palette.clone(),
            limits: subject.limits,
            name: subject.name.into(),
            file: subject.file.cloned(),
        }
    }

    /// Whether everything but the text and the files is the same.
    fn has_rules_of(&self, subject: &Subject<'_>) -> bool {
        Arc::ptr_eq(&self.palette, subject.palette)
            && self.limits == subject.limits
            && self.file.as_ref() == subject.file
    }

    fn is(&self, subject: &Subject<'_>) -> bool {
        self.has_rules_of(subject)
            && self.document.is_same(subject.document)
            && Arc::ptr_eq(&self.library, subject.library)
            && *self.name == *subject.name
    }
}

impl Checks {
    /// Brings everything up to date and lists it in the order of the lines. What is missing comes first.
    pub fn follow(&mut self, subject: &Subject<'_>) -> Arc<[Issue]> {
        if self.seen.as_ref().is_some_and(|seen| seen.is(subject)) {
            return self.issues.clone();
        }
        let document = subject.document;
        let before = self.seen.replace(Seen::new(subject)).filter(|seen| seen.has_rules_of(subject));
        let ids = |lines: &mut dyn Iterator<Item = &Arc<Line>>| lines.map(|line| line.id()).collect::<BTreeSet<_>>();
        let (old, gone, new) = match before {
            None => {
                *self = Self { seen: self.seen.take(), ..Self::default() };
                (Document::default(), Vec::new(), ids(&mut document.lines()))
            }
            Some(seen) => {
                let difference = document.difference(&seen.document);
                let mut new: BTreeSet<LineId> = difference.changed.into_iter().collect();
                if !Arc::ptr_eq(&seen.library, subject.library) {
                    self.files = KnownFiles::default();
                    new.extend(ids(&mut document.lines().filter(|line| line.text().trim_start().starts_with('1'))));
                }
                (seen.document, difference.removed, new)
            }
        };
        for line in gone.iter().chain(&new).filter_map(|id| old.line(*id)) {
            self.forget(line);
        }
        for line in new.iter().filter_map(|id| document.line(*id)) {
            let found = self.check(line, subject);
            if !found.is_empty() {
                self.own.insert(line.id(), found);
            }
            if depends_on_neighbours(line.meaning()) {
                self.neighbourly.insert(line.id());
            }
        }
        let mut issues = header::check(subject);
        let inverted = self.neighbours(subject, &mut issues);
        let before = std::mem::replace(&mut self.inverted, inverted);
        let turned: Vec<LineId> = before.symmetric_difference(&self.inverted).copied().collect();
        for id in turned.iter().filter(|id| !new.contains(id)) {
            if let Some(line) = document.line(*id) {
                self.drop_content(line, before.contains(id));
                self.add_content(line);
            }
        }
        for line in new.iter().filter_map(|id| document.line(*id)) {
            self.add_content(line);
        }
        self.copies(document, &mut issues);
        for (line, found) in &self.own {
            issues.extend(found.iter().map(|(kind, detail)| issue(*kind, *line, detail.clone())));
        }
        issues.sort_by_cached_key(|issue| (issue.line.and_then(|line| document.position(line)), issue.kind));
        self.issues = issues.into();
        self.issues.clone()
    }

    fn forget(&mut self, line: &Line) {
        self.own.remove(&line.id());
        self.neighbourly.remove(&line.id());
        self.drop_content(line, self.inverted.contains(&line.id()));
    }

    fn drop_content(&mut self, line: &Line, inverted: bool) {
        let Some(content) = content(line, inverted) else { return };
        if let Some(lines) = self.contents.get_mut(&content) {
            lines.retain(|id| *id != line.id());
            if lines.is_empty() {
                self.contents.remove(&content);
            }
        }
        self.repeated.remove(&line.id());
    }

    fn add_content(&mut self, line: &Line) {
        let Some(content) = content(line, self.inverted.contains(&line.id())) else { return };
        let lines = self.contents.entry(content).or_default();
        lines.push(line.id());
        if lines.len() > 1 {
            self.repeated.insert(line.id());
        }
    }

    /// Finds lines that draw the same as one before them.
    fn copies(&self, document: &Document, issues: &mut Vec<Issue>) {
        let mut done = BTreeSet::new();
        for id in &self.repeated {
            let Some(line) = document.line(*id) else { continue };
            let Some(content) = content(line, self.inverted.contains(id)) else { continue };
            let Some(lines) = self.contents.get(&content).filter(|lines| lines.len() > 1) else { continue };
            let mut lines = lines.clone();
            lines.sort_by_key(|id| document.position(*id));
            if done.insert(lines[0]) {
                let copy = |line: &LineId| issue(IssueKind::Copy, *line, Detail::Line(lines[0]));
                issues.extend(lines[1..].iter().map(copy));
            }
        }
    }

    /// Checks lines that depend on those around them. Gives the references that are turned inside out.
    fn neighbours(&mut self, subject: &Subject<'_>, issues: &mut Vec<Issue>) -> BTreeSet<LineId> {
        let document = subject.document;
        let mut inverted = BTreeSet::new();
        for id in &self.neighbourly {
            let Some(position) = document.position(*id) else { continue };
            let Some(line) = document.line_at(position) else { continue };
            if matches!(line.meaning(), Meaning::InvertNext) {
                let next = document.lines().skip(position + 1).find(|line| *line.meaning() != Meaning::Blank);
                match next.map(|next| (next, next.meaning())) {
                    Some((next, Meaning::Reference(reference))) => {
                        inverted.insert(next.id());
                        if let Some(axis) = flat_axis(&mut self.files, reference, subject) {
                            issues.push(issue(IssueKind::InvertsFlat, *id, Detail::Axis(axis)));
                        }
                    }
                    // A broken reference has an issue of its own.
                    Some((next, Meaning::Faulty(_))) if next.text().trim_start().starts_with("1 ") => {}
                    _ => issues.push(issue(IssueKind::InvertsNothing, *id, Detail::None)),
                }
                continue;
            }
            // A command that says the same as the one before it, with nothing but remarks between them.
            let before = (0..position).rev().filter_map(|at| document.line_at(at)).find(|line| {
                !matches!(line.meaning(), Meaning::Blank | Meaning::Comment | Meaning::Facing(_) | Meaning::InvertNext)
            });
            if let Some(before) = before.filter(|before| before.meaning() == line.meaning()) {
                issues.push(issue(IssueKind::Copy, *id, Detail::Line(before.id())));
            }
        }
        inverted
    }

    /// Finds what is wrong with a line, whatever stands around it.
    fn check(&mut self, line: &Line, subject: &Subject<'_>) -> Vec<Found1> {
        let mut found = Vec::new();
        let mut add = |kind, detail| found.push((kind, detail));
        let words: Vec<&str> = line.text().split_ascii_whitespace().collect();
        match line.meaning() {
            Meaning::Faulty(fault) => {
                add_fault(*fault, &mut add);
                let is_named = matches!(fault, Fault::Number | Fault::Slash | Fault::Flattened) && words[0] == "1";
                if is_named {
                    let name = words[14..].join(" ");
                    if *fault == Fault::Number && name.contains('/') {
                        add(IssueKind::Slash, Detail::None);
                    }
                    if matches!(subject.library.find(&name), Found::Missing) {
                        add(IssueKind::MissingFile, Detail::None);
                    }
                    check_name(&name, words.len(), &mut add);
                }
            }
            Meaning::Reference(reference) => {
                if check_colour(reference.colour, subject.palette, &mut add) {
                    self.check_reference(reference, subject, &mut add);
                    check_name(&reference.name, words.len(), &mut add);
                    if reference.colour == Colour::EDGE {
                        add(IssueKind::FaceColour, Detail::None);
                    }
                }
            }
            Meaning::Shape(shape) => {
                if shape.kind() == ShapeKind::Vertex || check_colour(shape.colour, subject.palette, &mut add) {
                    check_shape(shape, subject.limits, &mut add);
                }
            }
            Meaning::Facing(facing) => check_facing(*facing, &words, &mut add),
            Meaning::InvertNext if words.len() > 3 => add(IssueKind::CertifiesClipping, Detail::None),
            Meaning::Constant(constant) => add(IssueKind::Constant, Detail::Text(constant.name.clone())),
            Meaning::Solid(solid) => {
                if let Solid::Compile(name) = &**solid {
                    add(IssueKind::UnfinishedSolid, Detail::Text(name.clone()));
                }
            }
            // Pieces of a picture look like anything.
            Meaning::Textured(inner) if matches!(**inner, Meaning::Faulty(fault) if fault != Fault::NoType) => {
                add(IssueKind::Texture, Detail::None);
            }
            Meaning::Comment => match words[..] {
                [_, "//", text, ..] if text.starts_with("Inlined") => add(IssueKind::InliningTrace, Detail::None),
                [_, "/", ..] => add(IssueKind::CommentStroke, Detail::None),
                [_, "!LPE", "TODO", ref text @ ..] => add(IssueKind::ToDo, Detail::Text(text.join(" "))),
                _ => {}
            },
            _ => {}
        }
        let is_own = matches!(words.get(1), Some(&"!LPE" | &"!DATA")) && words[0] == "0";
        if is_own && !matches!(line.meaning(), Meaning::Constant(_) | Meaning::Faulty(Fault::Unnamed)) {
            add(IssueKind::OwnCommand, Detail::None);
        }
        let numbers = match words.first() {
            Some(&"1") => words.get(2..14),
            Some(&"2" | &"3" | &"4" | &"5") => words.get(2..),
            _ => None,
        };
        let has_exponent = |word: &&str| word.contains(['e', 'E']) && word.parse::<Decimal>().is_ok();
        if numbers.is_some_and(|numbers| numbers.iter().any(has_exponent)) {
            add(IssueKind::Exponent, Detail::None);
        }
        found
    }

    fn check_reference(
        &mut self,
        reference: &Reference,
        subject: &Subject<'_>,
        add: &mut dyn FnMut(IssueKind, Detail),
    ) {
        let (file, definition) = match subject.library.find(&reference.name) {
            Found::Here(file, definition) => (file, definition),
            Found::NotLoaded(_) => return,
            Found::Missing => return add(IssueKind::MissingFile, Detail::None),
        };
        let mut path: Vec<FileKey> = subject.file.cloned().into_iter().collect();
        if path.contains(&file) {
            return add(IssueKind::Circular, Detail::None);
        }
        let facts = self.files.facts(&file, &definition, subject.library, &mut path);
        if facts.circular {
            return add(IssueKind::Circular, Detail::None);
        }
        if facts.moved {
            add(IssueKind::Moved, Detail::None);
        }
        if facts.flat == [true; 3] {
            return add(IssueKind::EmptyFile, Detail::None);
        }
        for (axis, column) in reference.placement.matrix.columns().into_iter().enumerate() {
            if facts.flat[axis] && (column.real().length() - 1.0).abs() > STRETCHED {
                add(IssueKind::StretchedFlat, Detail::Axis(axis));
            }
        }
    }
}

/// The axis along which a file that is to be turned inside out has no size.
fn flat_axis(files: &mut KnownFiles, reference: &Reference, subject: &Subject<'_>) -> Option<usize> {
    let Found::Here(file, definition) = subject.library.find(&reference.name) else { return None };
    let mut path = subject.file.cloned().into_iter().collect();
    files.facts(&file, &definition, subject.library, &mut path).flat.iter().position(|flat| *flat)
}

fn issue(kind: IssueKind, line: LineId, detail: Detail) -> Issue {
    Issue { kind, line: Some(line), detail }
}

/// Whether what a line says depends on the lines around it.
fn depends_on_neighbours(meaning: &Meaning) -> bool {
    match meaning {
        Meaning::InvertNext
        | Meaning::Texture(_)
        | Meaning::PictureData(_)
        | Meaning::Backdrop(_)
        | Meaning::Solid(_) => true,
        Meaning::Textured(inner) => Drawn::of(inner).is_some(),
        _ => false,
    }
}

/// What a line draws, in the same words for all lines that draw the same. The colour makes no difference.
fn content(line: &Line, inverted: bool) -> Option<Content> {
    match line.meaning() {
        Meaning::Shape(shape) => {
            let keys: Vec<VertexKey> = shape.points().iter().map(|point| VertexKey::new(*point)).collect();
            // Where it starts makes no difference; for surfaces, the direction does.
            let same = |turned: Vec<VertexKey>| {
                let mut all = [None; 4];
                turned.into_iter().zip(&mut all).for_each(|(key, place)| *place = Some(key));
                all
            };
            let keys = match shape.kind() {
                ShapeKind::Line | ShapeKind::Conditional => same(vec![keys[0].min(keys[1]), keys[0].max(keys[1])]),
                ShapeKind::Triangle | ShapeKind::Quad => {
                    let least = (0..keys.len()).min_by_key(|at| keys[*at])?;
                    same((0..keys.len()).map(|step| keys[(least + step) % keys.len()]).collect())
                }
                ShapeKind::Vertex | ShapeKind::Distance | ShapeKind::Protractor => return None,
            };
            Some(Content::Shape(shape.kind(), keys))
        }
        Meaning::Reference(reference) => {
            let [x, y, z] = reference.placement.matrix.0;
            let numbers: Vec<Decimal> = [reference.placement.offset, x, y, z].iter().flat_map(|row| row.0).collect();
            let name = reference.name.to_lowercase();
            Some(Content::Reference(Box::new((inverted, name, std::array::from_fn(|at| tidy(numbers[at]).stripped())))))
        }
        _ => None,
    }
}

fn add_fault(fault: Fault, add: &mut dyn FnMut(IssueKind, Detail)) {
    let (kind, detail) = match fault {
        Fault::NoType => (IssueKind::NoLineType, Detail::None),
        Fault::UnknownType(kind) => (IssueKind::UnknownLineType, Detail::Text(kind.to_string())),
        Fault::WordCount { found, needed } => (IssueKind::WordCount, Detail::Text(format!("{found} of {needed}"))),
        Fault::Colour => (IssueKind::Colour, Detail::None),
        Fault::Number => (IssueKind::Number, Detail::None),
        Fault::SameEnds => (IssueKind::SamePoints, Detail::None),
        Fault::Flattened => (IssueKind::Flattened, Detail::None),
        Fault::Slash => (IssueKind::Slash, Detail::None),
        Fault::Texture => (IssueKind::Texture, Detail::None),
        Fault::Unnamed => (IssueKind::UnnamedPicture, Detail::None),
    };
    add(kind, detail);
}

fn check_name(name: &str, words: usize, add: &mut dyn FnMut(IssueKind, Detail)) {
    if words > 15 {
        add(IssueKind::NameWithSpace, Detail::None);
    }
    if name.chars().any(char::is_uppercase) {
        add(IssueKind::UpperCase, Detail::None);
    }
}

/// Whether the colour exists.
fn check_colour(colour: Colour, palette: &Palette, add: &mut dyn FnMut(IssueKind, Detail)) -> bool {
    if !palette.knows(colour) {
        add(IssueKind::Colour, Detail::None);
        return false;
    }
    if matches!(colour, Colour::Code(code) if palette.mixed(code).is_some()) {
        add(IssueKind::MixedColour, Detail::None);
    }
    true
}

fn check_facing(facing: Facing, words: &[&str], add: &mut dyn FnMut(IssueKind, Detail)) {
    if words.contains(&"CERTIFY") && (words.contains(&"CLIP") || words.contains(&"NOCLIP")) {
        add(IssueKind::CertifiesClipping, Detail::None);
    }
    if facing.clockwise == Some(true) {
        add(IssueKind::Clockwise, Detail::None);
    }
}

fn check_shape(shape: &Shape, limits: Limits, add: &mut dyn FnMut(IssueKind, Detail)) {
    let points: Vec<Vector> = shape.points().iter().map(|point| point.real()).collect();
    let is_edge = shape.colour == Colour::EDGE;
    let is_same = |a: usize, b: usize| (points[a] - points[b]).length() < SAME;
    match shape.kind() {
        ShapeKind::Vertex => {
            let [x, y, z] = shape.points()[0].0;
            add(IssueKind::OwnPoint, Detail::Text(format!("{x} {y} {z}")));
        }
        ShapeKind::Line if !is_edge => add(IssueKind::EdgeColour, Detail::None),
        ShapeKind::Triangle => {
            if corner_angles(&points).iter().any(|angle| !STRAIGHT.contains(angle)) {
                add(IssueKind::CornersInLine, Detail::None);
            }
            if is_same(0, 1) || is_same(1, 2) || is_same(2, 0) {
                add(IssueKind::SamePoints, Detail::None);
            }
            if is_edge {
                add(IssueKind::FaceColour, Detail::None);
            }
        }
        ShapeKind::Quad => {
            if (0..4).any(|at| is_same(at, (at + 1) % 4)) {
                add(IssueKind::SameCorners, Detail::None);
            } else if let Some((kind, detail)) = Quad::new(&points).fault(limits) {
                add(kind, detail);
            }
            if is_edge {
                add(IssueKind::FaceColour, Detail::None);
            }
        }
        ShapeKind::Conditional => {
            if is_same(2, 3) {
                add(IssueKind::SameControls, Detail::None);
            } else if is_never_seen(&points) {
                add(IssueKind::NeverSeen, Detail::None);
            }
            if !is_edge {
                add(IssueKind::EdgeColour, Detail::None);
            }
        }
        ShapeKind::Line | ShapeKind::Distance | ShapeKind::Protractor => {}
    }
}

/// The angles at the corners of a surface.
pub(crate) fn corner_angles(points: &[Vector]) -> Vec<f64> {
    let count = points.len();
    let angle =
        |at: usize| (points[(at + 1) % count] - points[at]).angle(points[(at + count - 1) % count] - points[at]);
    let mut angles: Vec<f64> = (0..count - 1).map(angle).collect();
    // Like in the original, the last one is what is missing, which finds corners that point inwards.
    angles.push(180.0 * (count as f64 - 2.0) - angles.iter().sum::<f64>());
    angles
}

/// Whether the control points of a conditional line are always on opposite sides.
pub(crate) fn is_never_seen(points: &[Vector]) -> bool {
    let Some(along) = (points[1] - points[0]).unit() else { return false };
    let away = |point: Vector| {
        let way = point - points[0];
        way - along * way.dot(along)
    };
    away(points[2]).angle(away(points[3])) > *STRAIGHT.end()
}

/// The shape of a surface with four corners.
pub(crate) struct Quad {
    /// Where the front points to at each corner. The first belongs to the second corner.
    normals: [Vector; 4],
    angles: Vec<f64>,
}

impl Quad {
    pub fn new(points: &[Vector]) -> Self {
        let edge = |at: usize| points[(at + 1) % 4] - points[at % 4];
        Self { normals: std::array::from_fn(|at| edge(at).cross(edge(at + 1))), angles: corner_angles(points) }
    }

    /// The corners that point the other way than the second one, by their place in `normals`.
    fn opposed(&self) -> Vec<usize> {
        (1..4).filter(|at| self.normals[0].dot(self.normals[*at]) < 0.0).collect()
    }

    /// The corner that points inwards, if one does.
    pub fn inward_corner(&self) -> Option<usize> {
        match self.opposed()[..] {
            [at] => Some((at + 1) % 4),
            [_, _, _] => Some(1),
            _ => None,
        }
    }

    /// Corners that lie on the line between their neighbours.
    pub fn straight_corners(&self) -> Vec<usize> {
        (0..4).filter(|at| !STRAIGHT.contains(&self.angles[*at])).collect()
    }

    /// How much it is bent along the line from the first to the third corner.
    pub fn bend(&self) -> f64 {
        self.normals[0].angle(self.normals[2])
    }

    fn fault(&self, limits: Limits) -> Option<Found1> {
        match self.opposed()[..] {
            [first, _] => return Some((IssueKind::Crossed, Detail::Swap(if first == 1 { 0 } else { 1 }))),
            [_] | [_, _, _] => return Some((IssueKind::Concave, Detail::None)),
            _ => {}
        }
        let bend = self.bend().max(self.normals[1].angle(self.normals[3]));
        let bent = Detail::Text(format!("{bend:.1}"));
        if bend > limits.error {
            Some((IssueKind::Bent, bent))
        } else if !self.straight_corners().is_empty() {
            Some((IssueKind::FlatCorner, Detail::None))
        } else {
            (bend > limits.warning).then_some((IssueKind::SlightlyBent, bent))
        }
    }
}

/// The corners of a shape as exact points, for repairs.
pub(crate) fn corners(shape: &Shape) -> [Point; 4] {
    std::array::from_fn(|at| shape.points().get(at).copied().unwrap_or(Point::ZERO))
}
