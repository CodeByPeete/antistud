//! Finding what is under the pointer or in a rectangle, and selecting it.

use std::collections::{BTreeSet, HashMap};

use ldraw::{Drawn, LineId, Meaning, Placed, Point, Shape, ShapeKind, flatten_lines};
use mesh::Vector;
use tools::{Kinds, Selecting, Selection, keyed};
use viewport::{Covering, Hit, HitKind, Layer, Scene, View};

use crate::history::{Moment, Step};
use crate::{Aim, Editor, Part, Problem, Stage, Viewing};

/// A place in a view, in pixels from its corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    /// One spot, for a press.
    At(f64, f64),
    /// A rectangle with these two corners.
    Within([[f64; 2]; 2]),
}

impl Zone {
    /// A rectangle that is as small as a spot is one.
    fn settled(self) -> Self {
        match self {
            Self::Within([[x, y], [right, down]]) if (right - x).hypot(down - y) < SAME => Self::At(x, y),
            _ => self,
        }
    }
}

/// What becomes of the selection when something is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// Only what was picked is selected then.
    Replace,
    /// It is added, but subparts that were selected already are let go.
    Add,
    /// It is added or let go, depending on whether it was selected.
    Toggle,
}

/// How near the pointer has to be to a point or an edge, in pixels.
const REACH: f64 = 8.0;
/// How near it has to be to mean everything that meets in a point.
const ON: f64 = 3.0;
/// Things this near to each other are at the same place, in pixels. A smaller rectangle is a spot.
const SAME: f64 = 1.0;

impl Stage {
    /// What a place of a view holds, as the pointer looks for it. Nothing if none of its kinds can be selected, so that
    /// the selection stays as it is. `eye` is the place of the view in [`Viewing::eyes`].
    pub fn pick(&self, editor: &Editor, viewing: &Viewing, eye: usize, view: &View, zone: Zone) -> Option<Selection> {
        let kinds = viewing.kinds;
        let search =
            Search { scene: self.scene(), part: editor.part()?, editor, view, covering: covering(viewing, eye), kinds };
        let zone = zone.settled();
        match viewing.aim {
            Aim::Points => kinds.points.then(|| search.points(zone, viewing.eyes[eye].display.control_points)),
            Aim::Edges => (kinds.lines || kinds.conditionals).then(|| search.shapes(zone, false)),
            Aim::Faces => (kinds.triangles || kinds.quads).then(|| search.shapes(zone, true)),
            Aim::Subparts => Some(search.subparts(zone)),
        }
    }

    /// Where a solid body is under the pointer, if it is in front of everything else. No line has its surfaces.
    pub(crate) fn body_at(&self, part: &Part, view: &View, [x, y]: [f64; 2]) -> Option<Vector> {
        let hit = self.scene().face_at(view, x, y, Covering::Every)?;
        let (line, place) = of(&hit);
        (place.is_none() && !matches!(meaning(part, &line)?, Meaning::Shape(_))).then_some(hit.at)
    }

    /// The points in a place of a view, whatever the pointer looks for.
    pub fn points(&self, editor: &Editor, viewing: &Viewing, eye: usize, view: &View, zone: Zone) -> Vec<Point> {
        let Some(part) = editor.part() else { return Vec::new() };
        let search =
            Search { scene: self.scene(), part, editor, view, covering: covering(viewing, eye), kinds: Kinds::ALL };
        let found = search.points(zone.settled(), viewing.eyes[eye].display.control_points);
        found.points.into_values().collect()
    }
}

/// Which surfaces hide what is behind them.
fn covering(viewing: &Viewing, eye: usize) -> Covering {
    match (viewing.eyes[eye].display.covered_points, viewing.sees_through) {
        (true, _) => Covering::Nothing,
        (false, true) => Covering::Opaque,
        (false, false) => Covering::Every,
    }
}

/// Looks for something in a view.
struct Search<'a> {
    scene: &'a Scene,
    part: &'a Part,
    editor: &'a Editor,
    view: &'a View,
    covering: Covering,
    kinds: Kinds,
}

const POINT: HitKind = HitKind::Stroke(Layer::Point);
const EDGE: HitKind = HitKind::Stroke(Layer::Edge);
const CONDITIONAL: HitKind = HitKind::Stroke(Layer::Conditional);
const DISTANCE: HitKind = HitKind::Stroke(Layer::Distance);
const ANGLE: HitKind = HitKind::Stroke(Layer::Angle);

impl Search<'_> {
    /// Where the zone is a rectangle, everything that is all inside; else what is nearest, with all that is right there.
    fn hits(&self, zone: Zone, reach: f64, kinds: &[HitKind]) -> Vec<Hit> {
        let is_drawn = |kind: &HitKind| match kind {
            HitKind::Stroke(layer @ (Layer::Edge | Layer::Conditional | Layer::Distance | Layer::Angle)) => {
                self.view.look.strokes.iter().any(|style| style.layer == *layer)
            }
            _ => true,
        };
        let kinds: Vec<_> = kinds.iter().copied().filter(is_drawn).collect();
        let [x, y] = match zone {
            Zone::Within(corners) => return self.scene.within(self.view, corners, &kinds, self.covering),
            Zone::At(x, y) => [x, y],
        };
        let mut hits = self.scene.strokes_at(self.view, [x, y], reach, &kinds, self.covering);
        if let Some(first) = hits.first().map(|hit| self.place(hit)) {
            hits.retain(|hit| (self.place(hit) - first).length() <= SAME);
        }
        hits
    }

    /// Where something is on the screen.
    fn place(&self, hit: &Hit) -> Vector {
        let [x, y, _] = self.view.frame.project(hit.at).0;
        Vector([x, y, 0.0])
    }

    fn points(&self, zone: Zone, with_controls: bool) -> Selection {
        let kinds = [POINT, HitKind::Control];
        let hits = self.hits(zone, REACH, if with_controls { &kinds } else { &kinds[..1] });
        let shapes = self.exact(&hits);
        let points = hits.iter().filter_map(|hit| {
            // The picture only knows rounded coordinates.
            let distance = |point: &&Point| (point.real() - hit.at).length();
            shapes.get(&of(hit))?.points().iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))
        });
        Selection { points: keyed(points.copied()), ..Selection::default() }
    }

    /// Edges or surfaces.
    fn shapes(&self, zone: Zone, are_faces: bool) -> Selection {
        let meeting = self.hits(zone, ON, &[POINT]);
        let is_one = meeting.windows(2).all(|pair| (pair[0].at - pair[1].at).length() < 0.001);
        let hits = match (&meeting[..], zone) {
            ([first, ..], _) if is_one => {
                let edges = [EDGE, CONDITIONAL, HitKind::Control, DISTANCE];
                self.scene.at_point(self.view, first.at, if are_faces { &[HitKind::Face, ANGLE] } else { &edges })
            }
            ([], Zone::Within(_)) => Vec::new(),
            _ if !are_faces => self.hits(zone, REACH, &[EDGE, CONDITIONAL, DISTANCE]),
            (_, Zone::Within(_)) => self.hits(zone, REACH, &[HitKind::Face, ANGLE]),
            (_, Zone::At(x, y)) => {
                let face = self.scene.face_at(self.view, x, y, self.covering);
                face.map_or_else(|| self.hits(zone, REACH, &[ANGLE]), |face| vec![face])
            }
        };
        let shapes = self.exact(&hits);
        let mut found = Selection::default();
        for hit in &hits {
            let Some(kind) = shapes.get(&of(hit)).map(|shape| shape.kind()) else { continue };
            let is_face = kind.is_face() || kind == ShapeKind::Protractor;
            if is_face == are_faces && self.kinds.has(kind) {
                match of(hit) {
                    (line, None) => found.lines.insert(line),
                    (line, Some(place)) => found.inside.insert((line, place)),
                };
            }
        }
        found
    }

    /// A rectangle takes files of which it holds a whole shape, or their points if they have nothing else.
    fn subparts(&self, zone: Zone) -> Selection {
        let kinds = [HitKind::Face, EDGE, CONDITIONAL, POINT];
        let files = |hits: Vec<Hit>| -> BTreeSet<LineId> {
            hits.iter().map(|hit| of(hit).0).filter(|line| is_whole(self.part, line)).collect()
        };
        let lines = match zone {
            Zone::At(x, y) => {
                let face = self.scene.face_at(self.view, x, y, self.covering);
                let hits: Vec<_> = self.hits(zone, ON, &kinds[1..]).into_iter().chain(face).collect();
                files(if hits.is_empty() { self.hits(zone, REACH, &kinds[1..]) } else { hits })
            }
            Zone::Within(_) => {
                let mut lines = files(self.hits(zone, REACH, &kinds[..3]));
                let mut others = files(self.hits(zone, REACH, &kinds[3..]));
                others.retain(|line| !lines.contains(line));
                for placed in self.behind(&others).iter().filter(|placed| placed.shape.kind() != ShapeKind::Vertex) {
                    others.remove(&placed.line);
                }
                lines.append(&mut others);
                lines
            }
        };
        Selection { lines, ..Selection::default() }
    }

    /// All shapes that come with some lines.
    fn behind(&self, lines: &BTreeSet<LineId>) -> Vec<Placed> {
        if lines.is_empty() {
            return Vec::new();
        }
        flatten_lines(self.part.document(), self.part.file(), self.editor.library(), &|line| lines.contains(&line))
            .shapes
    }

    /// The shapes that were hit, with exact coordinates. What a tool only shows isn't there.
    fn exact(&self, hits: &[Hit]) -> HashMap<(LineId, Option<u32>), Shape> {
        let hits: BTreeSet<_> = hits.iter().map(of).collect();
        let own =
            hits.iter().filter(|(_, place)| place.is_none()).filter_map(|key| match meaning(self.part, &key.0)? {
                Meaning::Shape(shape) => Some((*key, Shape::clone(shape))),
                _ => None,
            });
        let files: BTreeSet<_> = hits.iter().filter(|(_, place)| place.is_some()).map(|(line, _)| *line).collect();
        let shapes = self.behind(&files).into_iter().map(|placed| ((placed.line, placed.inside), placed.shape));
        own.chain(shapes.filter(|(key, _)| hits.contains(key))).collect()
    }
}

/// The line that something belongs to, and which of the shapes behind that line it is.
fn of(hit: &Hit) -> (LineId, Option<u32>) {
    (LineId::from_number(hit.tag.0), hit.inside.and_then(|tag| u32::try_from(tag.0).ok()))
}

fn meaning<'a>(part: &'a Part, line: &LineId) -> Option<&'a Meaning> {
    part.document().line(*line).map(|line| line.meaning())
}

/// Whether a line puts something somewhere as a whole: a file or a solid body.
pub(crate) fn is_whole(part: &Part, line: &LineId) -> bool {
    let drawn = meaning(part, line).and_then(Drawn::of);
    drawn.is_some_and(|drawn| drawn.placement().is_some())
}

impl Editor {
    /// Selects what was picked in a view. That is a step for undo, unless something was undone that would be lost.
    pub fn select_by_hand(&mut self, picked: Selection, combine: Combine) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let mut before = if combine == Combine::Replace { Selection::default() } else { part.selection().clone() };
        // A picture behind the part is only worked on until something else is done.
        before.lines.retain(|line| !matches!(meaning(part, line), Some(Meaning::Backdrop(_))));
        if combine != Combine::Add {
            self.divide(&mut before, &picked);
        }
        let mut gone = if combine == Combine::Replace { Selection::default() } else { before.common(&picked) };
        if combine == Combine::Add {
            gone.lines.retain(|line| is_whole(part, line));
            gone = Selection { lines: gone.lines, ..Selection::default() };
        }
        let has_points = !picked.points.is_empty();
        before.add(picked);
        before.remove(&gone);
        if self.moves_neighbours && has_points {
            let selecting = Selecting::new(part.document(), part.file(), self.library(), &before, part.hidden());
            before = selecting.completed();
        }
        self.select_as_step(before)
    }

    /// Lets subparts that are selected as a whole be selected shape by shape, if one of their shapes was picked.
    fn divide(&self, selection: &mut Selection, picked: &Selection) {
        let Some(part) = self.part() else { return };
        let lines: BTreeSet<_> = picked.inside.iter().map(|(line, _)| *line).collect();
        let lines: BTreeSet<_> = lines.intersection(&selection.lines).copied().collect();
        if !lines.is_empty() {
            let shapes =
                flatten_lines(part.document(), part.file(), self.library(), &|line| lines.contains(&line)).shapes;
            let shapes = shapes.iter().filter(|placed| placed.shape.kind() != ShapeKind::Vertex);
            selection.lines.retain(|line| !lines.contains(line));
            selection.inside.extend(shapes.filter_map(|placed| Some((placed.line, placed.inside?))));
        }
    }

    /// Selects something else as a step for undo, unless something was undone that would be lost.
    pub(crate) fn select_as_step(&mut self, selection: Selection) -> Result<(), Problem> {
        let part = self.part_mut()?;
        if part.history.can_redo() {
            return self.select(selection);
        }
        if *part.selection() != selection {
            part.change(Moment { selection, ..part.history.now().clone() }, Step::New);
        }
        Ok(())
    }
}
