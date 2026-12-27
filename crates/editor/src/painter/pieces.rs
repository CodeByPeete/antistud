use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ldraw::{
    Audience, Colour, DEEPEST, DataLimit, Definition, Drawn, FileKey, Found, Item, Library, LineId, Palette, Reference,
};
use mesh::{Matrix, Placement, Vector};
use viewport::{Face, Ink, Instance, Layer, Mark, Model, Occasion, Stroke, Tag};

use super::Needs;
use super::brush::{Brush, Manner, UNKNOWN, border, finish, line, turned};
use super::folds::{Fold, Folds};
use super::images::{Images, Print};

/// What a file draws by itself, and the files it uses.
pub struct Piece {
    models: Vec<Surfaced>,
    children: Vec<Child>,
    /// How many shapes there are with all files inside, in the order of [`ldraw::flatten`].
    pub count: u64,
    /// Files that have to be loaded for the rest.
    pub missing: BTreeSet<FileKey>,
}

impl Piece {
    /// Whether there is nothing to see in it, although all of its files are there.
    pub fn is_empty(&self) -> bool {
        self.missing.is_empty()
            && self.models.iter().all(|surfaced| surfaced.model.is_empty())
            && self.children.iter().all(|child| child.piece.is_empty())
    }
}

/// Shapes that are seen by the same programs and have the same picture.
struct Surfaced {
    model: Arc<Model>,
    audience: Audience,
    print: Option<Arc<Print>>,
}

struct Child {
    piece: Arc<Piece>,
    reference: Reference,
    item: Item,
    print: Option<Arc<Print>>,
    /// How many shapes come before it.
    first: u64,
}

/// Where a file is used.
#[derive(Clone)]
pub struct Use {
    pub placement: Placement,
    pub main: Colour,
    pub inverted: bool,
    pub clipped: bool,
    pub mark: Mark,
    pub line: LineId,
    pub first: u64,
    pub audience: Audience,
    /// The picture on it, and where that is, seen from the file.
    pub print: Option<Arc<Print>>,
}

impl Use {
    /// The use of a file inside of this one.
    pub fn below(
        &self,
        reference: &Reference,
        inverted: bool,
        clipped: bool,
        audience: Audience,
        print: Option<&Arc<Print>>,
    ) -> Option<Self> {
        let placement: Placement = reference.placement.to();
        let mirrored = reference.placement.matrix.determinant().is_negative();
        // The picture that is nearest to a surface wins.
        let print = print
            .cloned()
            .or_else(|| self.print.clone())
            .map(|print| Arc::new(Print { decal: Arc::clone(&print.decal), placement: print.placement * placement }));
        Some(Self {
            placement: self.placement * placement,
            main: if reference.colour == Colour::MAIN { self.main } else { reference.colour },
            inverted: self.inverted ^ inverted ^ mirrored,
            clipped: self.clipped && clipped,
            audience: common(self.audience, audience)?,
            print,
            ..self.clone()
        })
    }
}

/// The programs that both are for.
fn common(a: Audience, b: Audience) -> Option<Audience> {
    match (a, b) {
        (Audience::Everyone, other) | (other, Audience::Everyone) => Some(other),
        _ => (a == b).then_some(a),
    }
}

pub const fn occasion(audience: Audience) -> Occasion {
    match audience {
        Audience::Everyone => Occasion::Always,
        Audience::WithTextures => Occasion::Real,
        Audience::WithoutTextures => Occasion::Working,
    }
}

/// Whether a line is drawn at all. Shapes for programs with pictures are nothing without a picture.
pub fn is_drawn(item: &Item) -> bool {
    item.audience != Audience::WithTextures || item.texture.is_some()
}

/// The surface and the edge colour of parts with this main colour.
pub fn colours(palette: &Palette, main: Colour) -> [[u8; 4]; 2] {
    let [red, green, blue] = palette.edge(main);
    [palette.surface(main).unwrap_or(UNKNOWN), [red, green, blue, 255]]
}

/// Collects shapes in one model for each picture and audience.
pub struct Brushes<'a> {
    palette: &'a Palette,
    folds: &'a Folds,
    borders: Option<Layer>,
    all: Vec<(Audience, Option<Arc<Print>>, Brush<'a>)>,
}

impl<'a> Brushes<'a> {
    pub const fn new(palette: &'a Palette, folds: &'a Folds, borders: Option<Layer>) -> Self {
        Self { palette, folds, borders, all: Vec::new() }
    }

    pub fn pick(&mut self, audience: Audience, print: Option<&Arc<Print>>) -> &mut Brush<'a> {
        let known = self.all.iter().rposition(|(for_whom, on, _)| *for_whom == audience && on.as_ref() == print);
        let at = known.unwrap_or_else(|| {
            self.all.push((audience, print.cloned(), Brush::new(self.palette, self.folds, self.borders)));
            self.all.len() - 1
        });
        &mut self.all[at].2
    }

    /// Everything that was drawn.
    pub fn done(self) -> impl Iterator<Item = (Audience, Option<Arc<Print>>, Brush<'a>)> {
        self.all.into_iter()
    }
}

/// The files that a part uses, as pieces that never change.
#[derive(Default)]
pub struct Pieces(HashMap<FileKey, Arc<Piece>>);

/// What a file depends on besides its text.
pub struct Maker<'a> {
    pub library: &'a Library,
    pub palette: &'a Palette,
    pub needs: Needs,
    pub limit: DataLimit,
    pub images: &'a mut Images,
    pub pieces: &'a mut Pieces,
}

impl Maker<'_> {
    /// The piece for the file with this name, or what is missing for it.
    pub fn named(&mut self, name: &str, path: &mut Vec<FileKey>) -> Result<(Arc<Piece>, bool), Option<FileKey>> {
        match self.library.find(name) {
            Found::Here(file, _) if path.contains(&file) || path.len() >= DEEPEST => Err(None),
            Found::Here(file, definition) => {
                if let Some(piece) = self.pieces.0.get(&file) {
                    return Ok((Arc::clone(piece), true));
                }
                path.push(file);
                let (piece, is_whole) = self.make(&definition, path);
                let piece = Arc::new(piece);
                if let Some(file) = path.pop().filter(|_| is_whole) {
                    self.pieces.0.insert(file, Arc::clone(&piece));
                }
                Ok((piece, is_whole))
            }
            Found::NotLoaded(file) => Err(Some(file)),
            Found::Missing => Err(None),
        }
    }

    /// Makes a piece. It is not whole if some file inside of it was left out because of the way to it, and that may
    /// be different elsewhere.
    fn make(&mut self, definition: &Definition, path: &mut Vec<FileKey>) -> (Piece, bool) {
        let (document, outline) = (definition.document(), definition.outline());
        let mut piece = Piece { models: Vec::new(), children: Vec::new(), count: 0, missing: BTreeSet::new() };
        let mut is_whole = true;
        let prints = self.images.prints(outline, self.library, self.limit, &mut piece.missing);
        let drawn = |item: &Item| Drawn::of(document.line_at(item.position)?.meaning());
        let mut folds = Folds::default();
        folds.extend(outline.items.iter().filter_map(|item| match drawn(item)? {
            Drawn::Shape(shape) => Fold::of(shape),
            Drawn::Reference(_) => None,
        }));
        let mut brushes = Brushes::new(self.palette, &folds, self.needs.borders.then_some(Layer::InnerBorder));
        for item in outline.items.iter().filter(|item| is_drawn(item)) {
            let print = item.texture.and_then(|at| prints[at].as_ref());
            match drawn(item) {
                // Measuring lines only show in the file they are in.
                Some(Drawn::Shape(shape)) if !is_measure(shape.kind()) => {
                    let manner = Manner { clockwise: item.clockwise, clipped: item.clipped, mark: Mark::None };
                    brushes.pick(item.audience, print).shape(shape, manner, Tag(piece.count));
                    piece.count += u64::from(item.audience != Audience::WithTextures);
                }
                Some(Drawn::Reference(reference)) => match self.named(&reference.name, path) {
                    Ok((child, child_is_whole)) => {
                        is_whole &= child_is_whole;
                        piece.missing.extend(child.missing.iter().cloned());
                        let first = piece.count;
                        piece.count += if item.audience == Audience::WithTextures { 0 } else { child.count };
                        let (reference, print) = (reference.clone(), print.cloned());
                        piece.children.push(Child { piece: child, reference, item: *item, print, first });
                    }
                    Err(missing) => {
                        is_whole &= missing.is_some() || matches!(self.library.find(&reference.name), Found::Missing);
                        piece.missing.extend(missing);
                    }
                },
                _ => {}
            }
        }
        piece.models = brushes
            .done()
            .map(|(audience, print, brush)| Surfaced { model: Arc::new(brush.done().0), audience, print })
            .collect();
        if self.needs.logos {
            self.logo(path, &mut piece);
        }
        (piece, is_whole)
    }

    /// Puts the letters on a stud.
    fn logo(&self, path: &[FileKey], piece: &mut Piece) {
        let Some(file) = path.last() else { return };
        let (height, size) = match file.path.rsplit('/').next() {
            Some("stud.dat") => (-4.04, 1.0),
            Some("stud2.dat") => (-0.04, 0.62),
            _ => return,
        };
        match self.library.find("logo.dat") {
            Found::Here(_, definition) => {
                let mut model = Model::default();
                for fold in definition.document().lines().filter_map(|line| match Drawn::of(line.meaning())? {
                    Drawn::Shape(shape) => Fold::of(shape),
                    Drawn::Reference(_) => None,
                }) {
                    let ends = fold.ends.map(|end| end * size + Vector([0.0, height, 0.0]));
                    model.draw(Layer::Logo, line(ends, Tag::default()));
                }
                let model = Arc::new(model);
                piece.models.push(Surfaced { model, audience: Audience::Everyone, print: None });
            }
            Found::NotLoaded(file) => piece.missing.extend([file]),
            Found::Missing => {}
        }
    }

    /// Adds everything that a use of a file draws.
    pub fn place(&self, piece: &Piece, place: &Use, instances: &mut Vec<Instance>) {
        let [main, edge] = colours(self.palette, place.main);
        for Surfaced { model, audience, print } in &piece.models {
            let Some(audience) = common(place.audience, *audience) else { continue };
            if model.is_empty() {
                continue;
            }
            instances.push(Instance {
                placement: place.placement.to(),
                inverted: place.inverted,
                clipped: place.clipped,
                mark: place.mark,
                tag: Some(Tag(place.line.number())),
                first: place.first,
                finish: finish(self.palette, place.main),
                decal: print.as_ref().or(place.print.as_ref()).map(|on| (Arc::clone(&on.decal), on.placement.to())),
                occasion: occasion(audience),
                ..Instance::plain(Arc::clone(model), main, edge)
            });
        }
        for Child { piece, reference, item, print, first } in &piece.children {
            let Item { inverted, clipped, audience, .. } = *item;
            if let Some(below) = place.below(reference, inverted, clipped, audience, print.as_ref()) {
                self.place(piece, &Use { first: place.first + first, ..below }, instances);
            }
        }
    }
}

pub const fn is_measure(kind: ldraw::ShapeKind) -> bool {
    matches!(kind, ldraw::ShapeKind::Distance | ldraw::ShapeKind::Protractor)
}

/// Puts everything that a line draws into one model of its own, where single shapes can differ from the other uses of
/// their files: `mark` and `bulges` tell how, by the place of the shape. The shared models are left for looks with
/// pictures.
pub fn baked(instances: &mut Vec<Instance>, mark: impl Fn(u64) -> Option<Mark>, bulges: impl Fn(u64) -> [f32; 4]) {
    let Some(tag) = instances.iter().find_map(|instance| instance.tag) else { return };
    let mut model = Model::default();
    for instance in instances.iter().filter(|instance| instance.occasion != Occasion::Real) {
        let ink = |ink| match ink {
            Ink::Main => Ink::Fixed(instance.main),
            Ink::Edge => Ink::Fixed(instance.edge),
            Ink::Fixed(_) => ink,
        };
        let Placement { matrix, offset } = instance.placement;
        let at = |point: Vector<f32>| matrix * point + offset;
        for face in &instance.model.faces {
            let number = instance.first + face.tag.0;
            let turn = |normal| direction(matrix, normal, instance.inverted);
            let mut face = Face {
                corners: face.corners.map(at),
                normals: face.normals.map(|normals| normals.map(turn)),
                bulges: bulges(number),
                ink: ink(face.ink),
                mark: mark(number).unwrap_or(instance.mark),
                tag: Tag(number),
                ..*face
            };
            if instance.inverted {
                // Which corners are the same follows from the corners alone.
                let is_triangle = face.corners[2] == face.corners[3];
                let order = turned(if is_triangle { [0, 1, 2, 2] } else { [0, 1, 2, 3] });
                face.corners = order.map(|at: usize| face.corners[at]);
                face.normals = face.normals.map(|normals| order.map(|at| normals[at]));
            }
            if !instance.clipped && matches!(face.side, viewport::Side::Known { .. }) {
                face.side = viewport::Side::Known { clipped: false };
            }
            if mark(number).is_some() {
                border(&mut model, Layer::HeldBorder, &face);
            }
            model.faces.push(face);
        }
        for (layer, strokes) in model.strokes.iter_mut().zip(&instance.model.strokes) {
            layer.extend(strokes.iter().map(|stroke| Stroke {
                ends: stroke.ends.map(at),
                controls: stroke.controls.map(|controls| controls.map(at)),
                ink: ink(stroke.ink),
                tag: Tag(instance.first + stroke.tag.0),
            }));
        }
    }
    held_edges(&mut model, |stroke| mark(stroke.tag.0) == Some(Mark::Held), Layer::Held);
    instances.retain(|instance| !matches!(instance.occasion, Occasion::Working));
    instances.iter_mut().for_each(|instance| instance.occasion = Occasion::Real);
    let plain = Instance::plain(Arc::new(model), UNKNOWN, UNKNOWN);
    instances.push(Instance { tag: Some(tag), occasion: Occasion::Working, ..plain });
}

fn direction(matrix: Matrix<f32>, normal: Vector<f32>, inverted: bool) -> Vector<f32> {
    let normal = matrix.turn_normal(normal).unit().unwrap_or(normal);
    if inverted { -normal } else { normal }
}

/// Draws some edges of a model again in another layer.
fn held_edges(model: &mut Model, is_held: impl Fn(&Stroke) -> bool, layer: Layer) {
    let edges = [Layer::Edge, Layer::Conditional].map(|layer| model.layer(layer).to_vec());
    edges.into_iter().flatten().filter(is_held).for_each(|stroke| model.draw(layer, stroke));
}

/// A reference that is marked shows by its surfaces. If it has none, its edges are drawn as marked ones.
pub fn mark_edges(instances: &mut Vec<Instance>) {
    if instances.iter().any(|instance| !instance.model.faces.is_empty()) {
        return;
    }
    let marked = instances.iter().filter_map(|instance| {
        let layer = match instance.mark {
            Mark::None => return None,
            Mark::Held => Layer::Held,
            Mark::Preview => Layer::Preview,
        };
        let mut model = Model::default();
        for edges in [Layer::Edge, Layer::Conditional] {
            instance.model.layer(edges).iter().for_each(|stroke| model.draw(layer, *stroke));
        }
        Some(Instance { model: Arc::new(model), ..instance.clone() })
    });
    let marked: Vec<_> = marked.collect();
    instances.extend(marked);
}
