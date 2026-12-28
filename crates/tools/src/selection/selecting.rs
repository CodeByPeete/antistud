use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

use ldraw::{
    Audience, Colour, Document, Drawn, FileKey, Library, LineId, Outline, Placed, Point, ShapeKind, Solid, flatten,
};
use mesh::{Vector, VertexKey};

use super::{Growth, Kinds, Selection, keyed};
use crate::welding::Welding;

/// Finds what belongs together in a part, starting from what is selected.
///
/// Every answer is a new selection. A subpart is in it as a whole if all of its shapes are, else its single shapes.
pub struct Selecting<'a> {
    selection: &'a Selection,
    shapes: Vec<Item>,
    files: Vec<File>,
}

/// A shape and what is known about it.
struct Item {
    placed: Placed,
    is_held: bool,
    is_hidden: bool,
}

/// A line that puts something somewhere as a whole: a file, with the shapes that come with it, or a solid body.
struct File {
    line: LineId,
    colour: Colour,
    shapes: Range<usize>,
    /// Whether it is a moved copy of a body. It goes along with that one, so that it would move twice if both did.
    follows: bool,
    is_held: bool,
    is_hidden: bool,
}

/// How far a selection spreads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// To everything that is like it, wherever it is.
    Alike,
    /// To what touches it.
    Touching,
    /// To what touches it, what touches that, and so on.
    Connected,
}

/// What an answer holds, before it is known which files are in it as a whole.
struct Taken {
    /// Which shapes.
    shapes: Vec<bool>,
    /// Which files may be taken as a whole.
    files: Vec<bool>,
    points: Vec<Point>,
}

/// Edges of a surface whose direction is almost the same as another one, for lying in one plane.
const PARALLEL: f64 = 0.999;
/// How far corners may be from a plane they lie in.
const FLAT: f64 = 0.01;

impl<'a> Selecting<'a> {
    /// Looks at a part. `file` is where the part itself is in the library.
    pub fn new(
        document: &Document,
        file: Option<&FileKey>,
        library: &Library,
        selection: &'a Selection,
        hidden: &Selection,
    ) -> Self {
        let item = |placed: Placed| {
            let is_point = placed.shape.kind() == ShapeKind::Vertex;
            let is_held = selection.holds(&placed)
                || is_point && selection.points.contains_key(&VertexKey::new(placed.shape.points()[0]));
            Item { is_held, is_hidden: hidden.holds(&placed), placed }
        };
        let shapes: Vec<Item> = flatten(document, file, library).shapes.into_iter().map(item).collect();
        let mut files = Vec::new();
        let mut at = 0;
        for drawn in Outline::new(document).items.iter().filter(|item| item.audience != Audience::WithTextures) {
            let start = at;
            at += shapes[at..].iter().take_while(|item| item.placed.line == drawn.line).count();
            let line = document.line_at(drawn.position);
            if let Some(own @ (Drawn::Reference(_) | Drawn::Solid { .. })) =
                line.and_then(|line| Drawn::of(line.meaning()))
            {
                files.push(File {
                    line: drawn.line,
                    colour: own.colour(),
                    shapes: start..at,
                    follows: matches!(own, Drawn::Solid { solid: Solid::Copy { .. }, .. }),
                    is_held: selection.lines.contains(&drawn.line),
                    is_hidden: hidden.lines.contains(&drawn.line),
                });
            }
        }
        Self { selection, shapes, files }
    }

    /// Everything of these kinds. Subparts are only taken as a whole if all kinds are.
    pub fn all(&self, kinds: Kinds, with_hidden: bool) -> Selection {
        let sees = |is_hidden: bool| with_hidden || !is_hidden;
        let shapes = self.which(|item| kinds.has(item.placed.shape.kind()) && sees(item.is_hidden));
        let files = self.which_files(|file| kinds == Kinds::ALL && !file.follows && sees(file.is_hidden));
        let points = if kinds.points { self.points(|item| sees(item.is_hidden)) } else { Vec::new() };
        self.selected(Taken { shapes, files, points })
    }

    /// Everything of these kinds that is shown and not selected.
    pub fn inverse(&self, kinds: Kinds) -> Selection {
        let shapes = self.which(|item| kinds.has(item.placed.shape.kind()) && !item.is_hidden && !item.is_held);
        let files = self.which_files(|file| kinds == Kinds::ALL && !file.follows && !file.is_hidden && !file.is_held);
        let mut points = if kinds.points { self.points(|item| !item.is_hidden) } else { Vec::new() };
        let held = self.held_points();
        points.retain(|point| !held.contains(&VertexKey::new(*point)));
        self.selected(Taken { shapes, files, points })
    }

    /// Everything of these kinds in a colour that is selected.
    pub fn same_colours(&self, kinds: Kinds, with_hidden: bool) -> Selection {
        let colours = self.held_colours();
        let sees = |is_hidden: bool| with_hidden || !is_hidden;
        let files = self.which_files(|file| {
            kinds == Kinds::ALL && !file.follows && colours.contains(&file.colour) && sees(file.is_hidden)
        });
        let mut shapes = self.which(|item| {
            let is_point = item.placed.shape.kind() == ShapeKind::Vertex;
            !is_point && kinds.has(item.placed.shape.kind()) && colours.contains(&item.placed.shape.colour)
        });
        for (file, _) in self.files.iter().zip(&files).filter(|(_, is_taken)| **is_taken) {
            shapes[file.shapes.clone()].fill(true);
        }
        shapes.iter_mut().zip(&self.shapes).for_each(|(taken, item)| *taken &= sees(item.is_hidden));
        self.selected(Taken { shapes, files, points: Vec::new() })
    }

    /// What is like the selection or around it, as `growth` says.
    pub fn grown(&self, reach: Reach, kinds: Kinds, growth: &Growth) -> Selection {
        let filter = Filter::new(self, kinds, growth);
        let mut taken = match reach {
            Reach::Alike => self.alike(&filter),
            _ => self.spread(&filter, reach == Reach::Connected),
        };
        let has = |item: &Item| filter.kinds.has(item.placed.shape.kind());
        taken.shapes.iter_mut().zip(&self.shapes).for_each(|(taken, item)| *taken &= has(item));
        if growth.whole_subparts && !growth.without_subparts {
            for (file, whole) in self.files.iter().zip(&mut taken.files) {
                if taken.shapes[file.shapes.clone()].contains(&true) {
                    *whole = true;
                    taken.shapes[file.shapes.clone()].fill(true);
                }
            }
        }
        self.selected(taken)
    }

    fn alike(&self, filter: &Filter<'_>) -> Taken {
        let normals: Vec<Vector> = filter.starts().filter_map(|item| normal(&item.placed)).collect();
        let is_parallel = |item: &Item| {
            let faces = |normal: Vector| normals.iter().any(|other| folded(normal.angle(*other)) <= filter.angle());
            normal(&item.placed).is_some_and(faces)
        };
        let directed = filter.growth.same_direction;
        let shapes = self.which(|item| filter.fits(item) && (!directed || is_parallel(item)));
        let files = self.which_files(|file| !directed && filter.fits_file(file));
        Taken { shapes, files, points: Vec::new() }
    }

    /// Goes from shape to shape over shared points.
    fn spread(&self, filter: &Filter<'_>, is_endless: bool) -> Taken {
        let growth = filter.growth;
        let net = Net::new(&self.shapes, if growth.joins { growth.distance.to_f64() } else { 0.0 });
        let is_face = |at: usize| self.shapes[at].placed.shape.kind().is_face();
        let starts = |at: &usize| {
            let item = &self.shapes[*at];
            item.is_held && filter.fits(item) && (!growth.stops_at_edges || is_face(*at))
        };
        let mut last: Vec<usize> = (0..self.shapes.len()).filter(starts).collect();
        let mut taken = vec![false; self.shapes.len()];
        let mut reached = vec![false; net.users.len()];
        let mut is_first = true;
        loop {
            for &at in &last {
                taken[at] = true;
                net.ends(at).iter().for_each(|number| reached[*number] = true);
            }
            if last.is_empty() || (!is_first && !is_endless) {
                break;
            }
            is_first = false;
            let mut next = BTreeSet::new();
            for &from in &last {
                let near = net.ends(from).iter().flat_map(|number| &net.users[*number]).copied();
                next.extend(near.filter(|&to| {
                    !taken[to]
                        && filter.fits(&self.shapes[to])
                        && if growth.stops_at_edges {
                            is_face(to) && net.share_open_edge(from, to)
                        } else {
                            !growth.by_edges || net.share_edge(from, to)
                        }
                }));
            }
            if growth.same_direction {
                next.retain(|&to| !is_face(to) || self.continues(to, &net, &taken, filter));
            }
            last = next.into_iter().collect();
        }
        if growth.stops_at_edges {
            for at in (0..taken.len()).filter(|at| !is_face(*at)) {
                let item = &self.shapes[at];
                let ends = net.ends(at);
                taken[at] = item.placed.shape.kind() != ShapeKind::Vertex
                    && filter.fits(item)
                    && ends.iter().all(|number| reached[*number])
                    && (!growth.by_edges || net.neighbours(at).any(|other| taken[other] && is_face(other)));
            }
        }
        let points = if filter.kinds.points {
            let corners = self.shapes.iter().enumerate().flat_map(|(at, item)| {
                item.placed.shape.points().iter().zip(&net.corners[at]).map(|(point, number)| (*point, *number))
            });
            corners.filter(|(_, number)| reached[*number]).map(|(point, _)| point).collect()
        } else {
            Vec::new()
        };
        let files = self.which_files(|file| file.is_held && !growth.stops_at_edges && filter.fits_file(file));
        Taken { shapes: taken, files, points }
    }

    /// Whether a surface goes on in the direction of all surfaces it shares an edge with, and there is one.
    fn continues(&self, at: usize, net: &Net, taken: &[bool], filter: &Filter<'_>) -> bool {
        let face = &self.shapes[at].placed;
        let mut beside = net.neighbours(at).filter(|other| taken[*other]).map(|other| &self.shapes[other].placed);
        let mut beside = beside.by_ref().filter(|other| other.shape.kind().is_face()).peekable();
        beside.peek().is_some()
            && beside.all(|other| {
                let (Some(a), Some(b)) = (normal(face), normal(other)) else { return false };
                let knows_front = face.clockwise.and(other.clockwise).is_some() && !filter.growth.angle.is_negative();
                let angle = a.angle(b);
                (if knows_front { angle } else { folded(angle) }) <= filter.growth.angle.abs().to_f64()
            })
    }

    /// What is selected and all shown surfaces of these kinds in the planes of selected ones.
    pub fn same_plane(&self, kinds: Kinds) -> Selection {
        let plane = |item: &Item| {
            let normal = normal(&item.placed)?;
            Some((normal, normal.dot(item.placed.shape.points()[0].real())))
        };
        // A large flat area has many surfaces, but only one plane.
        let mut planes: Vec<(Vector, f64)> = Vec::new();
        for (normal, way) in self.shapes.iter().filter(|item| item.is_held).filter_map(plane) {
            let is_same =
                |(other, there): &(Vector, f64)| normal.dot(*other) > 1.0 - 1e-9 && (way - there).abs() < FLAT / 10.0;
            if !planes.iter().any(is_same) {
                planes.push((normal, way));
            }
        }
        let lies_in = |item: &Item, (plane, way): &(Vector, f64)| {
            normal(&item.placed).is_some_and(|normal| normal.dot(*plane).abs() > PARALLEL)
                && item.placed.shape.points().iter().all(|point| (plane.dot(point.real()) - way).abs() < FLAT)
        };
        let shapes = self.which(|item| {
            item.is_held
                || !item.is_hidden
                    && kinds.has(item.placed.shape.kind())
                    && planes.iter().any(|plane| lies_in(item, plane))
        });
        let points = self.selection.points.values().copied().collect();
        self.selected(Taken { shapes, files: self.which_files(|file| file.is_held), points })
    }

    /// Points that no shape uses.
    pub fn isolated(&self) -> Selection {
        let is_point = |item: &Item| item.placed.shape.kind() == ShapeKind::Vertex;
        let used: HashSet<VertexKey> = keys(self.shapes.iter().filter(|item| !is_point(item))).collect();
        let shapes = self.which(|item| is_point(item) && keys([item]).all(|key| !used.contains(&key)));
        let alone = self.shapes.iter().zip(&shapes).filter(|(_, is_taken)| **is_taken);
        let points = alone.map(|(item, _)| item.placed.shape.points()[0]).collect();
        self.selected(Taken { shapes, files: vec![false; self.files.len()], points })
    }

    /// What is selected, and every shown shape that has all its points selected.
    pub fn completed(&self) -> Selection {
        let has_all = |item: &Item| keys([item]).all(|key| self.selection.points.contains_key(&key));
        let shapes = self.which(|item| item.is_held || !item.is_hidden && has_all(item));
        let points = self.selection.points.values().copied().collect();
        self.selected(Taken { shapes, files: self.which_files(|file| file.is_held), points })
    }

    /// What is selected without all shapes of these kinds. Subparts that are selected as a whole stay so if
    /// `keeps_files`, else only their other shapes stay.
    pub fn without(&self, kinds: Kinds, keeps_files: bool) -> Selection {
        let is_kept = |item: &Item| item.is_held && !kinds.has(item.placed.shape.kind());
        let mut shapes = self.which(is_kept);
        let files = self.which_files(|file| file.is_held && keeps_files);
        for (file, _) in self.files.iter().zip(&files).filter(|(_, is_kept)| **is_kept) {
            shapes[file.shapes.clone()].fill(true);
        }
        let points = if kinds.points { Vec::new() } else { self.selection.points.values().copied().collect() };
        self.selected(Taken { shapes, files, points })
    }

    fn which(&self, wanted: impl Fn(&Item) -> bool) -> Vec<bool> {
        self.shapes.iter().map(wanted).collect()
    }

    fn which_files(&self, wanted: impl Fn(&File) -> bool) -> Vec<bool> {
        self.files.iter().map(wanted).collect()
    }

    fn points(&self, wanted: impl Fn(&Item) -> bool) -> Vec<Point> {
        let items = self.shapes.iter().filter(|item| wanted(item));
        items.flat_map(|item| item.placed.shape.points().iter().copied()).collect()
    }

    /// Selected points, with those of files that are selected as a whole.
    fn held_points(&self) -> HashSet<VertexKey> {
        let whole = self.files.iter().filter(|file| file.is_held).flat_map(|file| &self.shapes[file.shapes.clone()]);
        self.selection.points.keys().copied().chain(keys(whole)).collect()
    }

    fn held_colours(&self) -> HashSet<Colour> {
        let shapes = self.shapes.iter().filter(|item| item.is_held && item.placed.shape.kind() != ShapeKind::Vertex);
        let files = self.files.iter().filter(|file| file.is_held).map(|file| file.colour);
        shapes.map(|item| item.placed.shape.colour).chain(files).collect()
    }

    fn selected(&self, taken: Taken) -> Selection {
        // Points inside a file are in the answer as points.
        let is_shape = |at: &usize| self.shapes[*at].placed.shape.kind() != ShapeKind::Vertex;
        let mut lines = BTreeSet::new();
        for (file, _) in self.files.iter().zip(&taken.files).filter(|(_, may_be_whole)| **may_be_whole) {
            if file.shapes.clone().filter(is_shape).all(|at| taken.shapes[at]) {
                lines.insert(file.line);
            }
        }
        let mut inside = BTreeSet::new();
        for at in (0..self.shapes.len()).filter(|at| taken.shapes[*at]) {
            let placed = &self.shapes[at].placed;
            match placed.inside {
                None => {
                    lines.insert(placed.line);
                }
                Some(place) if is_shape(&at) && !lines.contains(&placed.line) => {
                    inside.insert((placed.line, place));
                }
                Some(_) => {}
            }
        }
        Selection { lines, inside, points: keyed(taken.points) }
    }
}

/// Which shapes a growing selection takes.
struct Filter<'a> {
    shapes: &'a [Item],
    growth: &'a Growth,
    kinds: Kinds,
    colours: HashSet<Colour>,
}

impl<'a> Filter<'a> {
    fn new(part: &'a Selecting<'_>, kinds: Kinds, growth: &'a Growth) -> Self {
        let kinds = if growth.same_kind {
            let held: HashSet<ShapeKind> =
                part.shapes.iter().filter(|item| item.is_held).map(|item| item.placed.shape.kind()).collect();
            let any = |kinds: &[ShapeKind]| kinds.iter().any(|kind| held.contains(kind));
            Kinds {
                points: !part.held_points().is_empty(),
                lines: any(&[ShapeKind::Line, ShapeKind::Distance]),
                triangles: any(&[ShapeKind::Triangle, ShapeKind::Protractor]),
                quads: any(&[ShapeKind::Quad]),
                conditionals: any(&[ShapeKind::Conditional]),
            }
        } else {
            kinds
        };
        Self { shapes: &part.shapes, growth, kinds, colours: part.held_colours() }
    }

    /// Whether a shape can be taken or lead to others. Kinds that aren't wanted lead to others as well, unless the
    /// selection is to stay among its like.
    fn fits(&self, item: &Item) -> bool {
        let shape = &item.placed.shape;
        let growth = self.growth;
        shape.kind() != ShapeKind::Vertex
            && item.is_hidden == growth.hidden
            && !(growth.without_subparts && item.placed.inside.is_some())
            && (!growth.same_colour || self.colours.contains(&shape.colour))
            && (!(growth.same_colour || growth.same_kind) || self.kinds.has(shape.kind()))
    }

    fn fits_file(&self, file: &File) -> bool {
        file.is_hidden == self.growth.hidden
            && !self.growth.without_subparts
            && (!self.growth.same_colour || self.colours.contains(&file.colour))
    }

    /// Selected surfaces that others are compared with.
    fn starts(&self) -> impl Iterator<Item = &'a Item> {
        let own_only = self.growth.without_subparts;
        self.shapes.iter().filter(move |item| item.is_held && !(own_only && item.placed.inside.is_some()))
    }

    /// The largest angle, where front and back make no difference.
    fn angle(&self) -> f64 {
        folded(self.growth.angle.abs().to_f64())
    }
}

/// Which shapes share points.
struct Net {
    /// The numbers of the points of each shape.
    corners: Vec<Vec<usize>>,
    /// How many of them join it to others: a conditional line has two that don't.
    ends: Vec<usize>,
    /// The shapes at each point.
    users: Vec<Vec<usize>>,
    /// Points joined by an edge or a distance.
    lines: HashSet<[usize; 2]>,
}

impl Net {
    fn new(shapes: &[Item], distance: f64) -> Self {
        let welding = Welding::new(shapes.iter().map(|item| &item.placed), distance);
        let mut net = Self {
            corners: Vec::with_capacity(shapes.len()),
            ends: Vec::with_capacity(shapes.len()),
            users: vec![Vec::new(); welding.len()],
            lines: HashSet::new(),
        };
        for (at, item) in shapes.iter().enumerate() {
            let corners = welding.corners(&item.placed);
            corners.iter().for_each(|number| net.users[*number].push(at));
            let kind = item.placed.shape.kind();
            if let (true, [a, b]) = (Kinds { lines: true, ..Kinds::NONE }.has(kind), &corners[..]) {
                net.lines.insert([*a.min(b), *a.max(b)]);
            }
            net.ends.push(if kind == ShapeKind::Conditional { 2 } else { corners.len() });
            net.corners.push(corners);
        }
        net
    }

    fn ends(&self, at: usize) -> &[usize] {
        &self.corners[at][..self.ends[at]]
    }

    /// Whether two shapes have two points in common.
    fn share_edge(&self, a: usize, b: usize) -> bool {
        let common: BTreeSet<_> = self.ends(a).iter().filter(|number| self.ends(b).contains(number)).collect();
        common.len() > 1
    }

    /// Whether a surface has an edge without a line, both ends of which belong to the other one too.
    fn share_open_edge(&self, from: usize, to: usize) -> bool {
        let (corners, other) = (self.ends(from), self.ends(to));
        (0..corners.len()).any(|at| {
            let (a, b) = (corners[at], corners[(at + 1) % corners.len()]);
            a != b && other.contains(&a) && other.contains(&b) && !self.lines.contains(&[a.min(b), a.max(b)])
        })
    }

    /// The shapes that share an edge with one.
    fn neighbours(&self, at: usize) -> impl Iterator<Item = usize> {
        let near = self.ends(at).iter().flat_map(|number| &self.users[*number]).copied();
        let near: BTreeSet<usize> = near.filter(|other| *other != at && self.share_edge(at, *other)).collect();
        near.into_iter()
    }
}

fn keys<'b>(items: impl IntoIterator<Item = &'b Item>) -> impl Iterator<Item = VertexKey> {
    items.into_iter().flat_map(|item| item.placed.shape.points()).map(|point| VertexKey::new(*point))
}

/// The direction of the front of a surface, with length 1.
fn normal(placed: &Placed) -> Option<Vector> {
    if !placed.shape.kind().is_face() {
        return None;
    }
    let points = placed.shape.points();
    let [a, b, c, d] = [0, 1, 2, points.len() - 1].map(|at| points[at].real());
    // The diagonals span the mean plane of a bent surface, and exactly the plane of a triangle.
    let normal = (c - a).cross(d - b) + (b - a).cross(c - a);
    if placed.clockwise == Some(true) { (-normal).unit() } else { normal.unit() }
}

/// An angle between directions of which nobody knows which way they point.
fn folded(angle: f64) -> f64 {
    angle.min(180.0 - angle)
}
