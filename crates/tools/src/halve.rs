use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Colour, Drawn, Fault, Line, Meaning, Place, Point, Reference, Shape, TextureLine};
use mesh::crossing::sides;
use mesh::{Vector, VertexKey};

use crate::cut_crossing::Knives;
use crate::grip::ends;
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Count, Hidden, Input, Operation, Output, Refusal, Section};

/// Farther out than anything in a part.
const FAR: Decimal = Decimal::new(100_000_000, 0);

choice! {
    /// The direction from the plane to its front.
    pub enum Front {
        /// Along Z.
        Z = "z", "Z";
        /// Along Y.
        Y = "y", "Y";
        /// Along X.
        X = "x", "X";
        /// Against Z.
        MinusZ = "-z", "−Z";
        /// Against Y.
        MinusY = "-y", "−Y";
        /// Against X.
        MinusX = "-x", "−X";
    }
}

impl Front {
    /// The axis, and whether the front is toward its larger numbers.
    const fn axis(self) -> (usize, bool) {
        (2 - self as usize % 3, (self as usize) < 3)
    }
}

choice! {
    /// Where something is, and so what is shown afterwards.
    pub enum Half {
        /// Everywhere.
        All = "all", "Everything";
        /// Across the plane or in it.
        Between = "between", "What is between";
        /// In front of it.
        Front = "front", "What is in front";
        /// Behind it.
        Behind = "behind", "What is behind";
    }
}

settings! {
    /// Sorts the whole part into what is in front of a plane, across it and behind it, so that one half can be made
    /// from the other. Each of the three gets a comment.
    pub struct Halve {
        /// Which side is the front.
        front: Front = Front::Z, "Front", Front::KIND, "";
        /// Where the plane is.
        at: Decimal = Decimal::ZERO, "Plane at", Kind::Number { least: Decimal::new(-100_000_000, 0), most: FAR, unit: Unit::Length }, "";
        /// Which points are moved onto the plane.
        snap: Decimal = Decimal::ZERO, "Snap points closer than",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(1000, 0), unit: Unit::Length },
            "They are moved onto the plane. The check allows this difference too.";
        /// Whether shapes across the plane are cut.
        cut: bool = false, "Cut what is across", Kind::Switch, "Subfiles stay whole.";
        /// Whether the parts get colours.
        colours: bool = false, "Colour the halves", Kind::Switch,
            "In front: 9, lines and subfiles 1. Between: 14, lines 4.";
        /// Whether shapes across the plane are checked.
        check: bool = false, "Check what is between", Kind::Switch,
            "What isn't symmetric gets colour 5, lines 10. The rest gets 14 and 4.";
        /// What is shown afterwards.
        show: Half = Half::All, "Show", Half::KIND, "";
    }
}

/// The three parts, and what they are called.
const PARTS: [(Half, &str); 3] = [(Half::Front, "in front"), (Half::Between, "between"), (Half::Behind, "behind")];

/// Studs belong to both halves.
fn is_stud(reference: &Reference) -> bool {
    ["stug", "stud.dat", "stud2.dat"].iter().any(|name| reference.name.to_lowercase().contains(name))
}

/// Whether a line only says something about the next one.
fn is_for_next(line: &Line) -> bool {
    match line.meaning() {
        Meaning::InvertNext => true,
        Meaning::Texture(command) => matches!(**command, TextureLine::Next(_)),
        _ => false,
    }
}

/// Whether a line belongs to the head of a file, before anything it draws.
fn is_head(line: &Line) -> bool {
    match line.meaning() {
        Meaning::Blank | Meaning::Comment | Meaning::Step | Meaning::Backdrop(_) | Meaning::Constant(_) => true,
        Meaning::Facing(facing) => facing.certified.is_some(),
        _ => false,
    }
}

impl Halve {
    /// How far in front of the plane a point is.
    fn height(&self, point: Point) -> Decimal {
        let (axis, is_ahead) = self.front.axis();
        let height = point[axis] - self.at;
        if is_ahead { height } else { -height }
    }

    /// Whether any of these points is in front of the plane, and whether any is behind it.
    fn reaches(&self, points: &[Point]) -> (bool, bool) {
        let heights = || points.iter().map(|point| self.height(*point));
        (heights().any(|height| height > Decimal::ZERO), heights().any(|height| height < Decimal::ZERO))
    }

    /// Where something with these points is. What only touches the plane is on its own side.
    fn side(&self, points: &[Point]) -> Half {
        match self.reaches(points) {
            (true, false) => Half::Front,
            (false, true) => Half::Behind,
            _ => Half::Between,
        }
    }

    fn snapped(&self, mut point: Point) -> Point {
        if self.height(point).abs() < self.snap {
            point[self.front.axis().0] = self.at;
        }
        point
    }

    /// Whether the two halves of a shape are mirrored, as far as the heights of its points show it.
    fn is_symmetric(&self, points: &[Point]) -> bool {
        sides(points).all(|ends| {
            let [a, b] = ends.map(|end| self.height(end));
            (a.is_zero(), a.is_negative()) == (b.is_zero(), b.is_negative()) || (a.abs() - b.abs()).abs() <= self.snap
        })
    }

    /// The new colour of something, if it gets one.
    fn colour(&self, side: Half, is_face: bool, is_symmetric: bool) -> Option<Colour> {
        let [of_face, of_line] = match side {
            Half::Front if self.colours => [9, 1],
            Half::Between if self.check && !is_symmetric => [5, 10],
            Half::Between if self.check || self.colours => [14, 4],
            _ => return None,
        };
        Some(Colour::Code(if is_face { of_face } else { of_line }))
    }

    /// The plane as a surface that cuts.
    fn knife(&self) -> Knives {
        let corners = [(FAR, FAR), (FAR, -FAR), (-FAR, -FAR), (-FAR, FAR)].map(|(a, b)| {
            let mut corner = Vector([a, b, self.at]);
            corner.0.swap(self.front.axis().0, 2);
            corner
        });
        Knives::new(vec![corners.to_vec()])
    }

    /// What a shape becomes. Shapes that are only a point are left out.
    fn pieces(&self, shape: &Shape, knife: &Knives) -> Vec<Shape> {
        let is_across = self.reaches(ends(shape)) == (true, true);
        let pieces = if self.cut && is_across { knife.cut(shape) } else { None };
        let mut pieces = pieces.unwrap_or_else(|| vec![shape.clone()]);
        pieces.iter_mut().flat_map(Shape::points_mut).for_each(|point| *point = self.snapped(*point));
        pieces.retain(|piece| {
            let keys: BTreeSet<_> = ends(piece).iter().map(|end| VertexKey::new(*end)).collect();
            keys.len() == ends(piece).len()
        });
        pieces
    }

    /// The lines that a line becomes, each with its side.
    fn sort(&self, line: &Line, knife: &Knives) -> Vec<(Half, String)> {
        let start = if matches!(line.meaning(), Meaning::Textured(_)) { "0 !: " } else { "" };
        match Drawn::of(line.meaning()) {
            Some(Drawn::Shape(shape)) if shape.kind().is_face() || ends(shape).len() == 2 => {
                let pieces = self.pieces(shape, knife).into_iter().map(|mut piece| {
                    let side = self.side(ends(&piece));
                    let colour = self.colour(side, piece.kind().is_face(), self.is_symmetric(ends(&piece)));
                    piece.colour = colour.unwrap_or(piece.colour);
                    (side, if piece == *shape { line.text().to_owned() } else { format!("{start}{piece}") })
                });
                pieces.collect()
            }
            Some(Drawn::Reference(reference)) => {
                let side = if is_stud(reference) { Half::Between } else { self.side(&[reference.placement.offset]) };
                let coloured = self.colour(side, side == Half::Between, true).map(|colour| {
                    let reference = Reference { colour, ..reference.clone() };
                    format!("{start}{reference}")
                });
                vec![(side, coloured.unwrap_or_else(|| line.text().to_owned()))]
            }
            _ if matches!(line.meaning(), Meaning::Faulty(Fault::SameEnds)) => vec![],
            _ => vec![(Half::All, line.text().to_owned())],
        }
    }
}

impl Operation for Halve {
    const ID: &'static str = "halve";
    const TITLE: &'static str = "Halve and mirror";
    const SECTION: Section = Section::Cut;
    const FORMERLY: &'static [&'static str] = &["SymSplitter"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let head = input.document.lines().take_while(|line| is_head(line)).count();
        let body: Vec<_> = input.document.lines().skip(head).collect();
        if body.is_empty() {
            return Err(Refusal::Impossible("The part draws nothing".into()));
        }
        let knife = self.knife();
        // Everything with its side, together with the lines before it that only count for the next one.
        let mut sorted: Vec<(Half, Vec<String>)> = Vec::new();
        let mut before = Vec::new();
        for (at, line) in body.iter().enumerate() {
            (input.progress)(at as f32 / body.len() as f32);
            if is_for_next(line) {
                before.push(line.text().to_owned());
                continue;
            }
            for (side, text) in self.sort(line, &knife) {
                let before = if side == Half::All { &[] } else { &before[..] };
                sorted.push((side, [before, &[text]].concat()));
            }
            if !matches!(line.meaning(), Meaning::Blank) {
                before.clear();
            }
        }
        let (mut texts, mut added, mut counts) = (Vec::new(), BTreeSet::new(), Vec::new());
        for (part, words) in PARTS {
            let comment = if part == Half::Front { "in front of" } else { words };
            texts.push(format!("0 !LPE TODO SymSplitter: Section {comment} the plane."));
            for (side, own) in sorted.iter().filter(|(side, _)| [Half::All, part].contains(side)) {
                if *side == part && ![Half::All, part].contains(&self.show) {
                    added.extend(texts.len()..texts.len() + own.len());
                }
                texts.extend_from_slice(own);
            }
            counts.push(Count::new(sorted.iter().filter(|(side, _)| *side == part).count(), words, words));
        }
        let place = head.checked_sub(1).and_then(|last| input.document.line_at(last));
        let place = place.map_or(Place::Start, |line| Place::After(line.id()));
        let hide = Some(Hidden { added, ..Hidden::default() });
        Ok(Output { hide, counts, ..Output::replacing(body.iter().map(|line| line.id()), place, texts) })
    }
}
