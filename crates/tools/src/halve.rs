use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{
    Change, Colour, Drawn, Edit, Fault, Line, Meaning, Place, Point, Reference, Shape, ShapeKind, TextureLine,
};
use mesh::crossing::sides;
use mesh::{Vector, VertexKey};

use crate::Selection;
use crate::cut_crossing::Knives;
use crate::grip::ends;
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Count, Hidden, Input, Operation, Output, Refusal, Section, Select};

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
        match self {
            Self::Z => (2, true),
            Self::Y => (1, true),
            Self::X => (0, true),
            Self::MinusZ => (2, false),
            Self::MinusY => (1, false),
            Self::MinusX => (0, false),
        }
    }
}

choice! {
    /// What is shown afterwards.
    pub enum Shown {
        /// Everything.
        All = "all", "Everything";
        /// What lies across the plane or in it.
        Between = "between", "What is between";
        /// What is in front of it.
        InFront = "front", "What is in front";
        /// What is behind it.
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
        show: Shown = Shown::All, "Show", Shown::KIND, "";
    }
}

/// Where something is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Front,
    Between,
    Behind,
}

/// The three parts: the comment of each, what has to be shown to see only it, and what to call its number of lines.
const SIDES: [(Side, &str, Shown, &str); 3] = [
    (Side::Front, "0 !LPE TODO SymSplitter: Section in front of the plane.", Shown::InFront, "in front"),
    (Side::Between, "0 !LPE TODO SymSplitter: Section between the plane.", Shown::Between, "between"),
    (Side::Behind, "0 !LPE TODO SymSplitter: Section behind the plane.", Shown::Behind, "behind"),
];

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

fn is_edge(shape: &Shape) -> bool {
    matches!(shape.kind(), ShapeKind::Line | ShapeKind::Conditional)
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
    fn side(&self, points: &[Point]) -> Side {
        match self.reaches(points) {
            (true, false) => Side::Front,
            (false, true) => Side::Behind,
            _ => Side::Between,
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
    fn colour(&self, side: Side, is_face: bool, is_symmetric: bool) -> Option<Colour> {
        let [of_face, of_line] = match side {
            Side::Front if self.colours => [9, 1],
            Side::Between if self.check && !is_symmetric => [5, 10],
            Side::Between if self.check || self.colours => [14, 4],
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

    /// What a shape becomes, each piece with its side. Shapes that are only a point are left out.
    fn sort_shape(&self, shape: &Shape, knife: &Knives) -> Vec<(Side, Shape)> {
        let is_across = self.reaches(ends(shape)) == (true, true);
        let pieces = if self.cut && is_across { knife.cut(shape) } else { None };
        let pieces = pieces.unwrap_or_else(|| vec![shape.clone()]).into_iter();
        let pieces = pieces.map(|piece| piece.map(|point| self.snapped(point)));
        let sorted = pieces.filter_map(|mut piece| {
            let keys: BTreeSet<_> = ends(&piece).iter().map(|end| VertexKey::new(*end)).collect();
            let side = self.side(ends(&piece));
            let colour = self.colour(side, piece.kind().is_face(), self.is_symmetric(ends(&piece)));
            piece.colour = colour.unwrap_or(piece.colour);
            (keys.len() == ends(&piece).len()).then_some((side, piece))
        });
        sorted.collect()
    }

    /// The lines that a line becomes, each with its side. Without a side they belong to all three parts.
    fn sort(&self, line: &Line, knife: &Knives) -> Vec<(Option<Side>, String)> {
        let is_textured = matches!(line.meaning(), Meaning::Textured(_));
        let written = |text: String| if is_textured { format!("0 !: {text}") } else { text };
        let kept = || line.text().to_owned();
        match Drawn::of(line.meaning()) {
            Some(Drawn::Shape(shape)) if shape.kind().is_face() || is_edge(shape) => {
                let pieces = self.sort_shape(shape, knife).into_iter();
                let text = |piece: Shape| if piece == *shape { kept() } else { written(piece.to_string()) };
                pieces.map(|(side, piece)| (Some(side), text(piece))).collect()
            }
            Some(Drawn::Reference(reference)) => {
                let side = if is_stud(reference) { Side::Between } else { self.side(&[reference.placement.offset]) };
                let colour = self.colour(side, side == Side::Between, true);
                let text = colour.map(|colour| written(Reference { colour, ..reference.clone() }.to_string()));
                vec![(Some(side), text.unwrap_or_else(kept))]
            }
            _ if matches!(line.meaning(), Meaning::Faulty(Fault::SameEnds)) => vec![],
            _ => vec![(None, kept())],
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
        let mut sorted = Vec::new();
        // Lines that only count for the next one stay with it.
        let mut before = Vec::new();
        for (at, line) in body.iter().enumerate() {
            (input.progress)(at as f32 / body.len() as f32);
            if is_for_next(line) {
                before.push(line.text().to_owned());
                continue;
            }
            for (side, text) in self.sort(line, &knife) {
                if side.is_some() {
                    sorted.extend(before.iter().map(|text| (side, 0, text.clone())));
                }
                sorted.push((side, 1, text));
            }
            if !matches!(line.meaning(), Meaning::Blank) {
                before.clear();
            }
        }
        let (mut texts, mut hidden, mut counts) = (Vec::new(), BTreeSet::new(), Vec::new());
        for (side, comment, shown, words) in SIDES {
            texts.push(comment.to_owned());
            let own = sorted.iter().filter(|(of, ..)| of.is_none_or(|of| of == side));
            let first = texts.len();
            let mut count = 0;
            for (at, (of, things, text)) in own.enumerate() {
                count += if of.is_some() { *things } else { 0 };
                if of.is_some() && self.show != Shown::All && self.show != shown {
                    hidden.insert(first + at);
                }
                texts.push(text.clone());
            }
            counts.push(Count::new(count, words, words));
        }
        let place = head.checked_sub(1).and_then(|last| input.document.line_at(last));
        let place = place.map_or(Place::Start, |line| Place::After(line.id()));
        let mut changes = vec![Change::Insert(place, texts)];
        changes.extend(body.iter().map(|line| Change::Remove(line.id())));
        let hide = Some(Hidden { added: hidden, ..Hidden::default() });
        Ok(Output {
            edit: Edit { changes },
            select: Select::These(Selection::default()),
            hide,
            counts,
            ..Output::default()
        })
    }
}
