use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use ldraw::{
    Audience, Colour, DEEPEST, Definition, Document, Drawn, FileKey, Found, Item, Library, Line, LineId, Outline,
    Palette, Reference, Shape, ShapeKind,
};
use mesh::{Placement, Vector, VertexKey};
use tools::Selection;
use viewport::{Face, Ink, Instance, Layer, Mark, Model, Scene, Side, Stroke, Tag};

/// Stands for colours that don't exist.
const UNKNOWN: [u8; 4] = [255, 0, 255, 255];

/// What is to be drawn of a part.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    /// The part.
    pub document: &'a Document,
    /// Where it is in the library, so that it doesn't draw itself.
    pub file: Option<&'a FileKey>,
    /// The files it uses.
    pub library: &'a Arc<Library>,
    /// The colours.
    pub palette: &'a Arc<Palette>,
    /// What the main colour looks like.
    pub main: Colour,
    /// What is selected.
    pub selection: &'a Selection,
    /// What is not shown.
    pub hidden: &'a Selection,
    /// Lines that a tool would add or change.
    pub preview: &'a BTreeSet<LineId>,
    /// Whether the borders of all surfaces are needed.
    pub borders: bool,
    /// Whether what comes from other files is dark and can be seen through.
    pub dims: bool,
}

/// Turns parts into scenes. It remembers the pieces, so that a change costs as much as what changed.
///
/// The part itself is cut into pieces of some hundred lines. Every file it uses is one piece, however often it
/// appears.
#[derive(Default)]
pub struct Painter {
    base: Option<Base>,
    files: HashMap<FileKey, Arc<Piece>>,
    chunks: HashMap<LineId, Chunk>,
}

/// What all pieces depend on.
#[derive(Clone)]
struct Base {
    library: Arc<Library>,
    palette: Arc<Palette>,
    main: Colour,
    borders: bool,
    dims: bool,
}

impl Base {
    fn is_same(&self, subject: &Subject<'_>) -> bool {
        Arc::ptr_eq(&self.library, subject.library)
            && Arc::ptr_eq(&self.palette, subject.palette)
            && self.main == subject.main
            && self.borders == subject.borders
            && self.dims == subject.dims
    }

    /// A colour of something that comes from another file.
    fn dimmed(&self, [red, green, blue, opacity]: [u8; 4]) -> [u8; 4] {
        if self.dims { [red / 3, green / 3, blue / 3, (opacity / 3).max(64)] } else { [red, green, blue, opacity] }
    }
}

/// What a file draws by itself, and the files it uses.
struct Piece {
    /// The tag of everything in it is its place among all shapes that come with the file.
    model: Arc<Model>,
    /// The files it uses, with how many shapes come before each.
    children: Vec<(Reference, Item, u32)>,
    /// How many shapes come with the file.
    count: u32,
}

/// Lines of the part that are drawn together.
struct Chunk {
    lines: Vec<(Arc<Line>, State)>,
    instances: Vec<Instance>,
}

/// Everything besides its text that decides how a line looks.
#[derive(Clone, PartialEq, Eq)]
struct State {
    clockwise: Option<bool>,
    clipped: bool,
    inverted: bool,
    mark: Mark,
    /// Shapes behind a reference that differ from the others.
    singles: Singles,
}

/// What a scene consists of, and what is missing.
#[derive(Clone, Debug, Default)]
pub struct Painting {
    /// What can be drawn.
    pub scene: Scene,
    /// Files that have to be loaded for the rest.
    pub not_loaded: BTreeSet<FileKey>,
}

impl Painter {
    /// The picture of a part.
    pub fn paint(&mut self, subject: &Subject<'_>) -> Painting {
        if !self.base.as_ref().is_some_and(|base| base.is_same(subject)) {
            self.files.clear();
            self.chunks.clear();
        }
        let base = self.base.insert(Base {
            library: Arc::clone(subject.library),
            palette: Arc::clone(subject.palette),
            main: subject.main,
            borders: subject.borders,
            dims: subject.dims,
        });
        let outline = Outline::new(subject.document);
        let mut painting = Painting::default();
        let mut old = std::mem::take(&mut self.chunks);
        for (first, lines) in chunks(subject, &outline) {
            let mut not_loaded = BTreeSet::new();
            let chunk = old.remove(&first).filter(|chunk| is_same(chunk, &lines)).unwrap_or_else(|| {
                let mut painter = PiecePainter { base, files: &mut self.files, not_loaded: &mut not_loaded };
                let instances = painter.chunk(subject.file, &lines);
                Chunk { lines, instances }
            });
            painting.scene.instances.extend(chunk.instances.iter().cloned());
            if not_loaded.is_empty() {
                self.chunks.insert(first, chunk);
            } else {
                // What misses a file is painted again next time.
                painting.not_loaded.append(&mut not_loaded);
            }
        }
        painting.scene.instances.extend(held_points(subject));
        painting
    }
}

fn is_same(chunk: &Chunk, lines: &[(Arc<Line>, State)]) -> bool {
    chunk.lines.len() == lines.len()
        && chunk.lines.iter().zip(lines).all(|(old, new)| Arc::ptr_eq(&old.0, &new.0) && old.1 == new.1)
}

/// The visible lines in groups. Where a group begins depends only on the lines themselves, so that a new line changes
/// only the group it is in.
fn chunks<'a>(
    subject: &'a Subject<'_>,
    outline: &'a Outline,
) -> impl Iterator<Item = (LineId, Vec<(Arc<Line>, State)>)> + 'a {
    let visible = outline
        .items
        .iter()
        .filter(|item| item.audience != Audience::WithTextures && !subject.hidden.lines.contains(&item.line));
    let mut lines = visible.filter_map(|item| {
        let mark = if subject.selection.lines.contains(&item.line) {
            Mark::Held
        } else if subject.preview.contains(&item.line) {
            Mark::Preview
        } else {
            Mark::None
        };
        let state = State {
            clockwise: item.clockwise,
            clipped: item.clipped,
            inverted: item.inverted,
            mark,
            singles: Singles::of(subject, item.line),
        };
        Some((subject.document.line_at(item.position)?.clone(), state))
    });
    let mut next = lines.next();
    std::iter::from_fn(move || {
        let first = next.take()?;
        let id = first.0.id();
        let mut group = vec![first];
        for line in lines.by_ref() {
            // About every 500th line, spread evenly over all possible names.
            if line.0.id().number().wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55 == 0 {
                next = Some(line);
                break;
            }
            group.push(line);
        }
        Some((id, group))
    })
}

/// Which shapes behind a reference are selected or hidden by themselves.
#[derive(Clone, Default, PartialEq, Eq)]
struct Singles {
    held: BTreeSet<u32>,
    hidden: BTreeSet<u32>,
}

impl Singles {
    fn of(subject: &Subject<'_>, line: LineId) -> Self {
        let of = |selection: &Selection| {
            selection.inside.range((line, 0)..=(line, u32::MAX)).map(|(_, place)| *place).collect()
        };
        Self { held: of(subject.selection), hidden: of(subject.hidden) }
    }

    /// The model of a file with these differences, where its shapes are the ones in a range.
    fn applied(&self, model: &Arc<Model>, places: Range<u32>) -> Arc<Model> {
        if self.held.range(places.clone()).chain(self.hidden.range(places.clone())).next().is_none() {
            return Arc::clone(model);
        }
        let has = |set: &BTreeSet<u32>, tag: Tag| set.contains(&(places.start + tag.0 as u32));
        let mut changed = Model::clone(model);
        changed.faces.retain(|face| !has(&self.hidden, face.tag));
        changed.strokes.iter_mut().for_each(|strokes| strokes.retain(|stroke| !has(&self.hidden, stroke.tag)));
        for face in changed.faces.iter_mut().filter(|face| has(&self.held, face.tag)) {
            face.mark = Mark::Held;
        }
        for face in model.faces.iter().filter(|face| has(&self.held, face.tag)) {
            let [a, b, c, d] = face.corners;
            for ends in [[a, b], [b, c], [c, d], [d, a]] {
                changed.draw(Layer::HeldBorder, Stroke { ends, controls: None, ink: Ink::Edge, tag: face.tag });
            }
        }
        let edges = [Layer::Edge, Layer::Conditional].into_iter().flat_map(|layer| model.layer(layer));
        edges.filter(|stroke| has(&self.held, stroke.tag)).for_each(|stroke| changed.draw(Layer::Held, *stroke));
        // A point belongs to the first shape that has it, which may be hidden while others are not.
        let shown = changed.faces.iter().flat_map(|face| face.corners);
        let edges = [Layer::Edge, Layer::Conditional].into_iter().flat_map(|layer| changed.layer(layer));
        let shown: BTreeSet<_> =
            shown.chain(edges.flat_map(|stroke| stroke.ends)).map(VertexKey::from_floats).collect();
        let gone = model.layer(Layer::Point).iter().filter(|dot| has(&self.hidden, dot.tag));
        let back: Vec<_> = gone.filter(|dot| shown.contains(&VertexKey::from_floats(dot.ends[0]))).collect();
        back.into_iter().for_each(|dot| changed.draw(Layer::Point, *dot));
        Arc::new(changed)
    }
}

struct PiecePainter<'a> {
    base: &'a Base,
    files: &'a mut HashMap<FileKey, Arc<Piece>>,
    not_loaded: &'a mut BTreeSet<FileKey>,
}

/// Where a file is used.
#[derive(Clone, Copy)]
struct Use<'a> {
    placement: Placement,
    main: Colour,
    inverted: bool,
    clipped: bool,
    mark: Mark,
    line: LineId,
    /// How many shapes the reference in the part brings before this file.
    first: u32,
    singles: &'a Singles,
}

impl PiecePainter<'_> {
    fn chunk(&mut self, file: Option<&FileKey>, lines: &[(Arc<Line>, State)]) -> Vec<Instance> {
        let mut brush = Brush::new(self.base, false);
        let mut instances = Vec::new();
        for (line, state) in lines {
            match Drawn::of(line.meaning()) {
                Some(Drawn::Shape(shape)) => brush.shape(shape, state, Tag(line.id().number())),
                Some(Drawn::Reference(reference)) => {
                    let place = Use {
                        placement: Placement::IDENTITY,
                        main: self.base.main,
                        inverted: false,
                        clipped: true,
                        mark: state.mark,
                        line: line.id(),
                        first: 0,
                        singles: &state.singles,
                    };
                    let mut path = file.cloned().into_iter().collect();
                    let count =
                        self.reference(reference, state.inverted, state.clipped, place, &mut path, &mut instances);
                    if count == Some(0) {
                        // A file that is empty or missing still has a place where it can be taken.
                        brush.point(reference.placement.offset.drawn(), Tag(line.id().number()));
                    }
                }
                None => {}
            }
        }
        if !brush.model.is_empty() {
            let [main, edge] = self.colours(self.base.main);
            instances.push(Instance::plain(Arc::new(brush.model), main, edge));
        }
        instances
    }

    /// Answers how many shapes come with the reference, if its file is loaded or can't be used.
    fn reference(
        &mut self,
        reference: &Reference,
        inverted: bool,
        clipped: bool,
        above: Use<'_>,
        path: &mut Vec<FileKey>,
        instances: &mut Vec<Instance>,
    ) -> Option<u32> {
        let (file, definition) = match self.base.library.find(&reference.name) {
            Found::Here(file, definition) if path.len() < DEEPEST && !path.contains(&file) => (file, definition),
            Found::NotLoaded(file) => {
                self.not_loaded.insert(file);
                return None;
            }
            _ => return Some(0),
        };
        path.push(file);
        let piece = self.piece(&definition, path);
        let mirrored = reference.placement.matrix.determinant().is_negative();
        let place = Use {
            placement: above.placement * reference.placement.to(),
            main: if reference.colour == Colour::MAIN { above.main } else { reference.colour },
            inverted: above.inverted ^ inverted ^ mirrored,
            clipped: above.clipped && clipped,
            ..above
        };
        if !piece.model.is_empty() {
            let [main, edge] = self.colours(place.main).map(|colour| self.base.dimmed(colour));
            instances.push(Instance {
                model: place.singles.applied(&piece.model, place.first..place.first + piece.count),
                placement: place.placement.to(),
                main,
                edge,
                inverted: place.inverted,
                clipped: place.clipped,
                mark: place.mark,
                tag: Some(Tag(place.line.number())),
                first: place.first.into(),
            });
        }
        for (child, item, before) in &piece.children {
            let place = Use { first: place.first + before, ..place };
            self.reference(child, item.inverted, item.clipped, place, path, instances);
        }
        path.pop();
        Some(piece.count)
    }

    /// The surface and the edge colour of parts with this main colour.
    fn colours(&self, main: Colour) -> [[u8; 4]; 2] {
        let [red, green, blue] = self.base.palette.edge(main);
        [self.base.palette.surface(main).unwrap_or(UNKNOWN), [red, green, blue, 255]]
    }

    /// What the last file of a path draws.
    fn piece(&mut self, definition: &Definition, path: &mut Vec<FileKey>) -> Arc<Piece> {
        if let Some(piece) = path.last().and_then(|file| self.files.get(file)) {
            return Arc::clone(piece);
        }
        let mut count = 0;
        let mut brush = Brush::new(self.base, true);
        let mut children = Vec::new();
        for item in definition.outline().items.iter().filter(|item| item.audience != Audience::WithTextures) {
            let Some(line) = definition.document().line_at(item.position) else { continue };
            match Drawn::of(line.meaning()) {
                Some(Drawn::Shape(shape)) => {
                    let state = State {
                        clockwise: item.clockwise,
                        clipped: item.clipped,
                        inverted: false,
                        mark: Mark::None,
                        singles: Singles::default(),
                    };
                    brush.shape(shape, &state, Tag(u64::from(count)));
                    count += u32::from(!matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor));
                }
                Some(Drawn::Reference(reference)) => {
                    children.push((reference.clone(), *item, count));
                    count += self.count(reference, path);
                }
                None => {}
            }
        }
        let piece = Arc::new(Piece { model: Arc::new(brush.model), children, count });
        self.files.extend(path.last().map(|file| (file.clone(), Arc::clone(&piece))));
        piece
    }

    /// How many shapes come with a reference in the last file of a path.
    fn count(&mut self, reference: &Reference, path: &mut Vec<FileKey>) -> u32 {
        match self.base.library.find(&reference.name) {
            Found::Here(file, definition) if path.len() < DEEPEST && !path.contains(&file) => {
                path.push(file);
                let count = self.piece(&definition, path).count;
                path.pop();
                count
            }
            _ => 0,
        }
    }
}

/// Adds shapes to a model.
struct Brush<'a> {
    base: &'a Base,
    /// Whether the shapes belong to a file that the part uses.
    is_inside: bool,
    points: BTreeSet<VertexKey>,
    model: Model,
}

impl<'a> Brush<'a> {
    fn new(base: &'a Base, is_inside: bool) -> Self {
        Self { base, is_inside, points: BTreeSet::new(), model: Model::default() }
    }

    fn shape(&mut self, shape: &Shape, state: &State, tag: Tag) {
        let points: Vec<Vector<f32>> = shape.points().iter().map(|point| point.drawn()).collect();
        let ink = self.ink(shape.colour);
        let corners = match (shape.kind(), &points[..]) {
            (ShapeKind::Line, [a, b]) => {
                self.edge(Layer::Edge, state, Stroke { ends: [*a, *b], controls: None, ink, tag });
                2
            }
            (ShapeKind::Conditional, [a, b, c, d]) => {
                self.edge(Layer::Conditional, state, Stroke { ends: [*a, *b], controls: Some([*c, *d]), ink, tag });
                2
            }
            (ShapeKind::Triangle, [a, b, c]) => {
                self.face([*a, *b, *c, *c], state, ink, tag);
                3
            }
            (ShapeKind::Quad, [a, b, c, d]) => {
                self.face([*a, *b, *c, *d], state, ink, tag);
                4
            }
            (ShapeKind::Distance | ShapeKind::Protractor, ends) if !self.is_inside => {
                for pair in ends.windows(2) {
                    let ends = [pair[0], pair[1]];
                    self.model.draw(Layer::Measure, Stroke { ends, controls: None, ink, tag });
                }
                ends.len()
            }
            (ShapeKind::Vertex, _) => 1,
            _ => 0,
        };
        points.into_iter().take(corners).for_each(|point| self.point(point, tag));
    }

    fn point(&mut self, point: Vector<f32>, tag: Tag) {
        if self.points.insert(VertexKey::from_floats(point)) {
            self.model.draw(Layer::Point, dot(point, tag));
        }
    }

    fn edge(&mut self, layer: Layer, state: &State, stroke: Stroke) {
        self.model.draw(layer, stroke);
        match state.mark {
            Mark::None => {}
            Mark::Held => self.model.draw(Layer::Held, stroke),
            Mark::Preview => self.model.draw(Layer::Preview, stroke),
        }
    }

    fn face(&mut self, corners: [Vector<f32>; 4], state: &State, ink: Ink, tag: Tag) {
        let [a, b, c, d] = corners;
        let count = if c == d { 3 } else { 4 };
        let (corners, side) = match state.clockwise {
            None => (corners, Side::Unknown),
            Some(false) => (corners, Side::Known { clipped: state.clipped }),
            // The other way around, with the same first corner. A triangle still has its last one twice.
            Some(true) if count == 3 => ([a, c, b, b], Side::Known { clipped: state.clipped }),
            Some(true) => ([a, d, c, b], Side::Known { clipped: state.clipped }),
        };
        self.model.faces.push(Face { corners, normals: None, ink, side, mark: state.mark, tag });
        let mut borders = Vec::new();
        if self.base.borders {
            borders.push(if self.is_inside { Layer::InnerBorder } else { Layer::Border });
        }
        if state.mark == Mark::Held {
            borders.push(Layer::HeldBorder);
        }
        for layer in borders {
            for at in 0..count {
                let ends = [corners[at], corners[(at + 1) % count]];
                self.model.draw(layer, Stroke { ends, controls: None, ink: Ink::Edge, tag });
            }
        }
    }

    fn ink(&self, colour: Colour) -> Ink {
        match colour {
            Colour::MAIN => Ink::Main,
            Colour::EDGE => Ink::Edge,
            _ => {
                let colour = self.base.palette.surface(colour).unwrap_or(UNKNOWN);
                Ink::Fixed(if self.is_inside { self.base.dimmed(colour) } else { colour })
            }
        }
    }
}

fn dot(point: Vector<f32>, tag: Tag) -> Stroke {
    Stroke { ends: [point; 2], controls: None, ink: Ink::Edge, tag }
}

fn held_points(subject: &Subject<'_>) -> Option<Instance> {
    let mut model = Model::default();
    for point in subject.selection.points.values() {
        model.draw(Layer::HeldPoint, dot(point.drawn(), Tag::default()));
    }
    (!model.is_empty()).then(|| Instance::plain(Arc::new(model), UNKNOWN, UNKNOWN))
}
