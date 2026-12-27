use std::collections::{BTreeSet, HashMap};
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
    /// Lines that are not shown.
    pub hidden: &'a BTreeSet<LineId>,
    /// Lines that a tool would add or change.
    pub preview: &'a BTreeSet<LineId>,
    /// Whether the borders of all surfaces are needed.
    pub borders: bool,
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
}

impl Base {
    fn is_same(&self, subject: &Subject<'_>) -> bool {
        Arc::ptr_eq(&self.library, subject.library)
            && Arc::ptr_eq(&self.palette, subject.palette)
            && self.main == subject.main
            && self.borders == subject.borders
    }
}

/// What a file draws by itself, and the files it uses.
struct Piece {
    model: Arc<Model>,
    children: Vec<(Reference, Item)>,
}

/// Lines of the part that are drawn together.
struct Chunk {
    lines: Vec<(Arc<Line>, State)>,
    instances: Vec<Instance>,
}

/// Everything besides its text that decides how a line looks.
#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    clockwise: Option<bool>,
    clipped: bool,
    inverted: bool,
    mark: Mark,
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
        .filter(|item| item.audience != Audience::WithTextures && !subject.hidden.contains(&item.line));
    let mut lines = visible.filter_map(|item| {
        let mark = if subject.selection.lines.contains(&item.line) {
            Mark::Held
        } else if subject.preview.contains(&item.line) {
            Mark::Preview
        } else {
            Mark::None
        };
        let state = State { clockwise: item.clockwise, clipped: item.clipped, inverted: item.inverted, mark };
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

struct PiecePainter<'a> {
    base: &'a Base,
    files: &'a mut HashMap<FileKey, Arc<Piece>>,
    not_loaded: &'a mut BTreeSet<FileKey>,
}

/// Where a file is used.
#[derive(Clone, Copy)]
struct Use {
    placement: Placement,
    main: Colour,
    inverted: bool,
    clipped: bool,
    mark: Mark,
    line: LineId,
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
                    };
                    let mut path = file.cloned().into_iter().collect();
                    self.reference(reference, state.inverted, state.clipped, place, &mut path, &mut instances);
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

    fn reference(
        &mut self,
        reference: &Reference,
        inverted: bool,
        clipped: bool,
        above: Use,
        path: &mut Vec<FileKey>,
        instances: &mut Vec<Instance>,
    ) {
        let (file, definition) = match self.base.library.find(&reference.name) {
            Found::Here(file, definition) if path.len() < DEEPEST && !path.contains(&file) => (file, definition),
            Found::NotLoaded(file) => {
                self.not_loaded.insert(file);
                return;
            }
            _ => return,
        };
        let piece = self.piece(&file, &definition);
        let mirrored = reference.placement.matrix.determinant().is_negative();
        let place = Use {
            placement: above.placement * reference.placement.to(),
            main: if reference.colour == Colour::MAIN { above.main } else { reference.colour },
            inverted: above.inverted ^ inverted ^ mirrored,
            clipped: above.clipped && clipped,
            ..above
        };
        if !piece.model.is_empty() {
            let [main, edge] = self.colours(place.main);
            instances.push(Instance {
                model: Arc::clone(&piece.model),
                placement: place.placement.to(),
                main,
                edge,
                inverted: place.inverted,
                clipped: place.clipped,
                mark: place.mark,
                tag: Some(Tag(place.line.number())),
                first: 0,
            });
        }
        path.push(file);
        for (child, item) in &piece.children {
            self.reference(child, item.inverted, item.clipped, place, path, instances);
        }
        path.pop();
    }

    /// The surface and the edge colour of parts with this main colour.
    fn colours(&self, main: Colour) -> [[u8; 4]; 2] {
        let [red, green, blue] = self.base.palette.edge(main);
        [self.base.palette.surface(main).unwrap_or(UNKNOWN), [red, green, blue, 255]]
    }

    fn piece(&mut self, file: &FileKey, definition: &Definition) -> Arc<Piece> {
        if let Some(piece) = self.files.get(file) {
            return Arc::clone(piece);
        }
        let mut brush = Brush::new(self.base, true);
        let mut children = Vec::new();
        for item in definition.outline().items.iter().filter(|item| item.audience != Audience::WithTextures) {
            let Some(line) = definition.document().line_at(item.position) else { continue };
            match Drawn::of(line.meaning()) {
                Some(Drawn::Shape(shape)) => {
                    let state =
                        State { clockwise: item.clockwise, clipped: item.clipped, inverted: false, mark: Mark::None };
                    brush.shape(shape, &state, Tag::default());
                }
                Some(Drawn::Reference(reference)) => children.push((reference.clone(), *item)),
                None => {}
            }
        }
        let piece = Arc::new(Piece { model: Arc::new(brush.model), children });
        self.files.insert(file.clone(), Arc::clone(&piece));
        piece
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
        for point in points.into_iter().take(corners) {
            if self.points.insert(VertexKey::from_floats(point)) {
                self.model.draw(Layer::Point, dot(point, tag));
            }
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
            _ => Ink::Fixed(self.base.palette.surface(colour).unwrap_or(UNKNOWN)),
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
