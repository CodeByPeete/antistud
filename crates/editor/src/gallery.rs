use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ldraw::{Colour, Definition, FileKey, Found, Palette};
use mesh::{Matrix, Placement, Vector};
use tools::Selection;
use viewport::{Frame, Ink, Instance, Layer, Model, Scene, Stroke, Tag};

use crate::{Editor, Painter, Subject};

/// Small pictures of many files side by side, all seen from the same direction.
#[derive(Default)]
pub struct Gallery {
    painter: Painter,
    /// What all pictures depend on.
    base: Option<(Arc<Palette>, Colour)>,
    pictures: HashMap<FileKey, Picture>,
    scene: Scene,
}

/// Where a picture goes, measured like the [`Frame`].
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// The name of the file as in a reference.
    pub name: String,
    /// The middle.
    pub middle: [f64; 2],
    /// How wide and high it is.
    pub size: f64,
}

/// A file as it was painted once.
struct Picture {
    definition: Arc<Definition>,
    instances: Vec<Instance>,
    centre: Vector,
    radius: f64,
}

/// How much of its place a picture fills however it is turned.
const FILLED: f64 = 0.92;
/// How long the axes are.
const AXIS: f64 = 20.0;

impl Gallery {
    /// Everything that can be seen.
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Puts pictures into cells. Answers with the files that have to be loaded to show the rest.
    pub fn refresh(&mut self, cells: &[Cell], frame: &Frame, editor: &Editor, main: Colour) -> BTreeSet<FileKey> {
        let base = (Arc::clone(editor.palette()), main);
        if !self.base.as_ref().is_some_and(|(palette, colour)| Arc::ptr_eq(palette, &base.0) && *colour == main) {
            self.pictures.clear();
            self.base = Some(base);
        }
        let mut missing = BTreeSet::new();
        self.scene.instances.clear();
        for cell in cells {
            let (file, definition) = match editor.library().find(&cell.name) {
                Found::Here(file, definition) => (file, definition),
                Found::NotLoaded(file) => {
                    missing.insert(file);
                    continue;
                }
                Found::Missing => continue,
            };
            if !self.pictures.get(&file).is_some_and(|picture| Arc::ptr_eq(&picture.definition, &definition)) {
                match Picture::paint(&mut self.painter, editor, main, &file, definition) {
                    Ok(picture) => drop(self.pictures.insert(file.clone(), picture)),
                    Err(mut others) => {
                        missing.append(&mut others);
                        continue;
                    }
                }
            }
            if let Some(picture) = self.pictures.get(&file) {
                self.scene.instances.extend(picture.placed(cell, frame));
            }
        }
        missing
    }

    /// Shows the three axes around a point of the frame.
    pub fn show_axes(&mut self, frame: &Frame, [x, y]: [f64; 2]) {
        let origin = frame.unproject(x, y);
        let mut model = Model::default();
        for (axis, colour) in [[194, 39, 27, 255], [36, 112, 74, 255], [43, 98, 176, 255]].into_iter().enumerate() {
            let mut end = Vector::ZERO;
            end[axis] = AXIS / frame.camera.scale;
            let ends = [origin, origin + end].map(Vector::to);
            model.draw(Layer::Edge, Stroke { ends, controls: None, ink: Ink::Fixed(colour), tag: Tag::default() });
        }
        self.scene.instances.push(Instance::plain(Arc::new(model), [0; 4], [0; 4]));
    }
}

impl Picture {
    fn paint(
        painter: &mut Painter,
        editor: &Editor,
        main: Colour,
        file: &FileKey,
        definition: Arc<Definition>,
    ) -> Result<Self, BTreeSet<FileKey>> {
        let nothing = BTreeSet::new();
        let painting = painter.paint(&Subject {
            document: definition.document(),
            file: Some(file),
            library: editor.library(),
            palette: editor.palette(),
            main,
            selection: &Selection::default(),
            hidden: &nothing,
            preview: &nothing,
            borders: false,
        });
        if !painting.not_loaded.is_empty() {
            return Err(painting.not_loaded);
        }
        let scene = painting.scene;
        let (mut low, mut high) = (Vector([f64::INFINITY; 3]), Vector([f64::NEG_INFINITY; 3]));
        for point in scene.points() {
            for axis in 0..3 {
                (low[axis], high[axis]) = (low[axis].min(point[axis]), high[axis].max(point[axis]));
            }
        }
        let is_empty = low[0] > high[0];
        let centre = if is_empty { Vector::ZERO } else { (low + high) * 0.5 };
        let radius = scene.points().map(|point| (point - centre).length()).fold(0.0, f64::max).max(1e-6);
        Ok(Self { definition, instances: scene.instances, centre, radius })
    }

    /// The same at the place of a cell.
    fn placed(&self, cell: &Cell, frame: &Frame) -> impl Iterator<Item = Instance> {
        let scale = FILLED * cell.size / (2.0 * self.radius * frame.camera.scale);
        let offset = frame.unproject(cell.middle[0], cell.middle[1]) - self.centre * scale;
        let place = Placement { matrix: Matrix::scale(Vector([scale; 3])), offset }.to::<f32>();
        self.instances.iter().map(move |instance| {
            let mut instance = instance.clone();
            instance.placement = place * instance.placement;
            instance
        })
    }
}
