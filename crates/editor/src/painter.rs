mod brush;
mod bulges;
mod folds;
mod images;
mod pieces;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ldraw::{
    Audience, Backdrop, Colour, DataLimit, Document, Drawn, FileKey, Library, Line, LineId, Meaning, Outline, Palette,
    Shape, flatten,
};
use mesh::{Matrix, Placement, Vector, VertexKey};
use tools::Selection;
use viewport::{Decal, Face, Ink, Instance, Layer, Mark, Model, Occasion, Projection, Scene, Side, Tag};

use brush::{Manner, Tones, UNKNOWN, border, dot, line, turned};
use bulges::bulges;
use folds::{Fold, Folds};
use images::{Images, Print};
use pieces::{Brushes, Maker, Pieces, Singles, Use, is_drawn, mark_edges, occasion};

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
    /// Surfaces that belong to a line without being written there, as those of solid bodies.
    pub bodies: &'a BTreeMap<LineId, Arc<[Shape]>>,
    /// How large pictures inside of files may be.
    pub limit: DataLimit,
    /// Whether what comes from other files is dark and can be seen through.
    pub dims: bool,
    /// What some view shows.
    pub needs: Needs,
}

/// What costs time and is only made if some view shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    /// The borders of all surfaces.
    pub borders: bool,
    /// The letters on studs.
    pub logos: bool,
    /// How much surfaces bulge.
    pub bulges: bool,
}

/// Turns parts into scenes. It remembers the pieces, so that a change costs as much as what changed.
///
/// The part itself is cut into chunks of some hundred lines. Every file it uses is one piece, however often it
/// appears.
#[derive(Default)]
pub struct Painter {
    base: Option<Base>,
    images: Images,
    pieces: Pieces,
    chunks: HashMap<LineId, Chunk>,
    folds: Folds,
}

/// What all pieces depend on.
#[derive(Clone)]
struct Base {
    library: Arc<Library>,
    palette: Arc<Palette>,
    main: Colour,
    limit: DataLimit,
    dims: bool,
    borders: bool,
    logos: bool,
}

impl Base {
    fn is_same(&self, subject: &Subject<'_>) -> bool {
        Arc::ptr_eq(&self.library, subject.library)
            && Arc::ptr_eq(&self.palette, subject.palette)
            && (self.main, self.limit, self.dims) == (subject.main, subject.limit, subject.dims)
            && (self.borders, self.logos) == (subject.needs.borders, subject.needs.logos)
    }
}

/// Lines of the part that are drawn together.
struct Chunk {
    entries: Vec<Entry>,
    /// The points of its shapes.
    points: HashSet<VertexKey>,
    scene: Scene,
    range: Option<[Vector; 2]>,
    /// Files that have to be loaded for the rest.
    missing: BTreeSet<FileKey>,
}

/// A line with everything that decides how it looks.
#[derive(PartialEq)]
struct Entry {
    line: LineOf,
    manner: Manner,
    inverted: bool,
    audience: Audience,
    print: Option<Arc<Print>>,
    /// Shapes of its file that differ from the others.
    singles: Singles,
    /// Surfaces that belong to it.
    body: Option<Shapes>,
}

/// Something that is shared and never changes, so that equal means the same one.
struct Same<T: ?Sized>(Arc<T>);
type LineOf = Same<Line>;
type Shapes = Same<[Shape]>;

impl<T: ?Sized> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What a scene consists of, and what is missing.
#[derive(Clone, Debug, Default)]
pub struct Painting {
    /// What can be drawn.
    pub scene: Scene,
    /// The lowest and the highest place of the part, unless it is empty.
    pub range: Option<[Vector; 2]>,
    /// Files that have to be loaded for the rest.
    pub not_loaded: BTreeSet<FileKey>,
}

impl Painter {
    /// The picture of a part.
    pub fn paint(&mut self, subject: &Subject<'_>) -> Painting {
        if !self.base.as_ref().is_some_and(|base| base.is_same(subject)) {
            *self = Self {
                base: Some(Base {
                    library: Arc::clone(subject.library),
                    palette: Arc::clone(subject.palette),
                    main: subject.main,
                    limit: subject.limit,
                    dims: subject.dims,
                    borders: subject.needs.borders,
                    logos: subject.needs.logos,
                }),
                images: std::mem::take(&mut self.images),
                ..Self::default()
            };
        }
        let mut painting = Painting::default();
        let outline = Outline::new(subject.document);
        let prints = self.images.prints(&outline, subject.library, subject.limit, &mut painting.not_loaded);
        let chunks: Vec<_> = chunks(entries(subject, &outline, &prints)).collect();

        // A chunk can stay if its lines and the folds around its points are the same.
        let mut old = std::mem::take(&mut self.chunks);
        let mut stays: HashSet<LineId> = HashSet::new();
        for (id, entries) in &chunks {
            if old.get(id).is_some_and(|chunk| chunk.entries == *entries) {
                stays.insert(*id);
            }
        }
        let gone = old.iter().filter(|(id, _)| !stays.contains(id)).flat_map(|(_, chunk)| folds_of(&chunk.entries));
        let come = chunks.iter().filter(|(id, _)| !stays.contains(id)).flat_map(|(_, entries)| folds_of(entries));
        let touched = self.folds.exchange(&gone.collect::<Vec<_>>(), &come.collect::<Vec<_>>());
        let mut maker = Maker {
            library: subject.library,
            tones: Tones { palette: subject.palette, is_dim: subject.dims },
            needs: subject.needs,
            limit: subject.limit,
            images: &mut self.images,
            pieces: &mut self.pieces,
        };
        for (id, entries) in chunks {
            let stays =
                |chunk: &Chunk| stays.contains(&id) && !touched.iter().any(|point| chunk.points.contains(point));
            let chunk =
                old.remove(&id).filter(stays).unwrap_or_else(|| chunk(&mut maker, subject, &self.folds, entries));
            painting.scene.instances.extend(chunk.scene.instances.iter().cloned());
            painting.range = joined(painting.range, chunk.range);
            painting.not_loaded.extend(chunk.missing.iter().cloned());
            self.chunks.insert(id, chunk);
        }
        if subject.needs.bulges {
            show_bulges(subject, &mut painting.scene);
        }
        for line in subject.document.lines().filter(|line| !subject.hidden.lines.contains(&line.id())) {
            if let Meaning::Backdrop(backdrop) = line.meaning() {
                let picture = self.images.find(subject.library, &backdrop.path, &mut painting.not_loaded);
                let shown = picture.map(|picture| {
                    let [width, height] = picture.size().map(f64::from);
                    let decal = Decal { picture, gloss: None, projection: Projection::Planar, is_material: false };
                    backdrop_of(backdrop, decal, width / height, line.id(), mark(subject, line.id()))
                });
                painting.scene.instances.extend(shown);
            }
        }
        painting.scene.instances.extend(held_points(subject));
        self.images.clean();
        painting
    }
}

fn joined(a: Option<[Vector; 2]>, b: Option<[Vector; 2]>) -> Option<[Vector; 2]> {
    let (Some([low, high]), Some([lower, higher])) = (a, b) else { return a.or(b) };
    Some([low.zip(lower, f64::min), high.zip(higher, f64::max)])
}

fn folds_of(entries: &[Entry]) -> impl Iterator<Item = Fold> {
    entries.iter().filter_map(|entry| match Drawn::of(entry.line.0.meaning())? {
        Drawn::Shape(shape) => Fold::of(shape),
        Drawn::Reference(_) => None,
    })
}

fn mark(subject: &Subject<'_>, line: LineId) -> Mark {
    // What a tool would change is selected most of the time. What becomes of it matters more.
    if subject.preview.contains(&line) {
        Mark::Preview
    } else if subject.selection.lines.contains(&line) {
        Mark::Held
    } else {
        Mark::None
    }
}

/// Everything that is visible, line by line, and then what belongs to lines that draw nothing themselves.
fn entries<'a>(
    subject: &'a Subject<'_>,
    outline: &'a Outline,
    prints: &'a [Option<Arc<Print>>],
) -> impl Iterator<Item = Entry> + 'a {
    let items = outline.items.iter().filter(|item| is_drawn(item) && !subject.hidden.lines.contains(&item.line));
    let lines = items.filter_map(move |item| {
        Some(Entry {
            line: Same(Arc::clone(subject.document.line_at(item.position)?)),
            manner: Manner { clockwise: item.clockwise, clipped: item.clipped, mark: mark(subject, item.line) },
            inverted: item.inverted,
            audience: item.audience,
            print: item.texture.and_then(|at| prints[at].clone()),
            singles: Singles::of(item.line, subject.selection, subject.hidden),
            body: None,
        })
    });
    let bodies = subject.bodies.iter().filter(|(line, _)| !subject.hidden.lines.contains(line));
    lines.chain(bodies.filter_map(|(id, shapes)| {
        Some(Entry {
            line: Same(Arc::clone(subject.document.line(*id)?)),
            manner: Manner { clockwise: Some(false), clipped: true, mark: mark(subject, *id) },
            inverted: false,
            audience: Audience::Everyone,
            print: None,
            singles: Singles::default(),
            body: Some(Same(Arc::clone(shapes))),
        })
    }))
}

/// Cuts lines into groups. Where a group begins depends only on the lines themselves, so that a new line changes only
/// the group it is in.
fn chunks(mut entries: impl Iterator<Item = Entry>) -> impl Iterator<Item = (LineId, Vec<Entry>)> {
    let mut next = entries.next();
    std::iter::from_fn(move || {
        let first = next.take()?;
        let id = first.line.0.id();
        let mut group = vec![first];
        for entry in entries.by_ref() {
            // About every 500th line, spread evenly over all possible names.
            if entry.line.0.id().number().wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55 == 0 {
                next = Some(entry);
                break;
            }
            group.push(entry);
        }
        Some((id, group))
    })
}

fn chunk(maker: &mut Maker<'_>, subject: &Subject<'_>, folds: &Folds, entries: Vec<Entry>) -> Chunk {
    let whole = |line, mark| Use {
        placement: Placement::IDENTITY,
        main: subject.main,
        inverted: false,
        clipped: true,
        mark,
        line,
        first: 0,
        audience: Audience::Everyone,
        print: None,
    };
    let tones = Tones { is_dim: false, ..maker.tones };
    let mut brushes = Brushes::new(tones, folds, maker.needs.borders.then_some(Layer::Border));
    let (mut instances, mut missing) = (Vec::new(), BTreeSet::new());
    for Entry { line, manner, inverted, audience, print, singles, body } in &entries {
        let id = line.0.id();
        if let Some(body) = body {
            let brush = brushes.pick(*audience, None);
            body.0.iter().for_each(|shape| brush.shape(shape, *manner, Tag(id.number())));
            continue;
        }
        let reference = match Drawn::of(line.0.meaning()) {
            Some(Drawn::Shape(shape)) => {
                brushes.pick(*audience, print.as_ref()).shape(shape, *manner, Tag(id.number()));
                continue;
            }
            Some(Drawn::Reference(reference)) => reference,
            None => continue,
        };
        let piece = match maker.named(&reference.name, &mut subject.file.cloned().into_iter().collect()) {
            Ok((piece, _)) => piece,
            Err(file) => {
                if file.is_none() {
                    // A file that can't be found still has a place where it can be taken.
                    instances.push(empty_box(reference.placement.to(), &whole(id, manner.mark)));
                }
                missing.extend(file);
                continue;
            }
        };
        missing.extend(piece.missing.iter().cloned());
        let whole = whole(id, manner.mark);
        let mut placed = Vec::new();
        if let Some(place) = whole.below(reference, *inverted, manner.clipped, *audience, print.as_ref()) {
            maker.place(&piece, &place, &mut placed);
        }
        if piece.is_empty() {
            placed.push(empty_box(reference.placement.to(), &whole));
        }
        placed.iter_mut().for_each(|instance| singles.apply(instance));
        mark_edges(&mut placed);
        instances.append(&mut placed);
    }
    let [main, edge] = tones.of(subject.main);
    let mut points = HashSet::new();
    for (audience, print, brush) in brushes.done() {
        let (model, mut own) = brush.done();
        if points.is_empty() {
            points = own;
        } else {
            points.extend(own.drain());
        }
        instances.push(Instance {
            finish: tones.finish(subject.main),
            decal: print.map(|print| (Arc::clone(&print.decal), print.placement.to())),
            occasion: occasion(audience),
            ..Instance::plain(Arc::new(model), main, edge)
        });
    }
    let scene = Scene { instances };
    let range = scene.points().fold(None, |range, point| joined(range, Some([point; 2])));
    Chunk { entries, points, scene, range, missing }
}

/// Stands for a file in which there is nothing to see.
fn empty_box(placement: Placement<f32>, place: &Use) -> Instance {
    let mut model = Model::default();
    // There is a place where it can be taken, even if boxes aren't shown.
    model.draw(Layer::Point, dot(Vector::ZERO, Tag::default()));
    let corner = |at: usize| Vector([0, 1, 2].map(|axis| if at >> axis & 1 == 0 { -1.0 } else { 1.0 }));
    let layer = match place.mark {
        Mark::None => Layer::Empty,
        Mark::Held => Layer::Held,
        Mark::Preview => Layer::Preview,
    };
    for at in 0..8 {
        for other in [1, 2, 4].map(|axis| at | axis).into_iter().filter(|other| *other != at) {
            model.draw(layer, line([corner(at), corner(other)], Tag::default()));
        }
    }
    let plain = Instance::plain(Arc::new(model), UNKNOWN, UNKNOWN);
    Instance { placement, tag: Some(Tag(place.line.number())), occasion: Occasion::Working, ..plain }
}

/// Bulges depend on the neighbours in other files, so that uses of a file only share a model if theirs are the same.
fn show_bulges(subject: &Subject<'_>, scene: &mut Scene) {
    let shapes = flatten(subject.document, subject.file, subject.library).shapes;
    let faces = shapes.iter().zip(bulges(&shapes)).filter(|(placed, _)| placed.shape.kind().is_face());
    let values: HashMap<_, _> = faces
        .map(|(placed, bulges)| {
            ((placed.line.number(), placed.inside.map(u64::from)), (placed.clockwise == Some(true), bulges))
        })
        .collect();
    let mut models: HashMap<(*const Model, Vec<[u32; 4]>), Arc<Model>> = HashMap::new();
    for instance in scene.instances.iter_mut().filter(|instance| !instance.model.faces.is_empty()) {
        let bulges = instance.model.faces.iter().map(|face| {
            let place = |tag: Tag| (tag.0, Some(instance.first + face.tag.0));
            let Some((is_clockwise, values)) = values.get(&instance.tag.map_or((face.tag.0, None), place)) else {
                return [0.0; 4];
            };
            // The corners of the model go around the front that its own file says.
            let order = if face.corners[2] == face.corners[3] { [0, 1, 2, 2] } else { [0, 1, 2, 3] };
            let is_known = face.side != Side::Unknown;
            let order = if is_known && *is_clockwise != instance.inverted { turned(order) } else { order };
            order.map(|at: usize| values[at])
        });
        let bulges: Vec<_> = bulges.collect();
        let bits = bulges.iter().map(|values| values.map(f32::to_bits)).collect();
        let model = models.entry((Arc::as_ptr(&instance.model), bits)).or_insert_with(|| {
            let mut model = Model::clone(&instance.model);
            model.faces.iter_mut().zip(bulges).for_each(|(face, bulges)| face.bulges = bulges);
            Arc::new(model)
        });
        instance.model = Arc::clone(model);
    }
}

/// A picture behind the part. It is only seen by who looks straight at it, unless it is selected.
fn backdrop_of(backdrop: &Backdrop, decal: Decal, aspect: f64, line_id: LineId, mark: Mark) -> Instance {
    let tag = Tag(line_id.number());
    let corners = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]].map(|[x, y]| Vector([x, y, 0.0]));
    let face = Face {
        corners,
        normals: None,
        bulges: [0.0; 4],
        ink: Ink::Main,
        finish: viewport::Finish::Plain,
        side: Side::Unknown,
        mark,
        tag,
    };
    let mut model = Model { faces: vec![face], ..Model::default() };
    if mark != Mark::None {
        border(&mut model, Layer::Held, &face);
    }
    let place = backdrop.placement();
    let [width, height] = backdrop.scale.map(|scale| scale.to_f64());
    let size = Matrix::scale(Vector([width * aspect, height, 1.0]));
    // The coordinates of a picture begin at its corner.
    let picture = Placement { matrix: Matrix::scale(Vector([0.5, 0.5, 0.0])), offset: Vector([0.5, 0.5, 0.0]) };
    let [_, _, away] = place.matrix.columns();
    Instance {
        placement: Placement { matrix: place.matrix * size, ..place }.to(),
        tag: Some(tag),
        decal: Some((Arc::new(decal), picture)),
        occasion: Occasion::Backdrop((mark == Mark::None).then(|| away.to())),
        // Where the picture is clear, one sees through it.
        ..Instance::plain(Arc::new(model), [0; 4], UNKNOWN)
    }
}

fn held_points(subject: &Subject<'_>) -> Option<Instance> {
    let mut model = Model::default();
    for point in subject.selection.points.values() {
        model.draw(Layer::HeldPoint, dot(point.drawn(), Tag::default()));
    }
    (!model.is_empty()).then(|| Instance::plain(Arc::new(model), UNKNOWN, UNKNOWN))
}
