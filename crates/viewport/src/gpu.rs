//! How models lie in the memory of the graphics chip.

use bytemuck::{Pod, Zeroable};
use mesh::Vector;
use wgpu::{BufferUsages, VertexAttribute, VertexBufferLayout, VertexStepMode, vertex_attr_array};

use crate::scene::{Face, Ink, Instance, Layer, Mark, Model, Side, Stroke};

const EDGE_INK: u32 = 1 << 0;
const MAIN_INK: u32 = 1 << 1;
const KNOWN: u32 = 1 << 2;
const CLIPPED: u32 = 1 << 3;
const MARKED: u32 = 1 << 4;
const INVERTED: u32 = 1 << 5;
const FAR_END: u32 = 1 << 6;
const OTHER_SIDE: u32 = 1 << 7;
const CONDITIONAL: u32 = 1 << 8;
const PREVIEW: u32 = 1 << 9;

/// One corner of a surface.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FaceVertex {
    position: [f32; 3],
    normal: [f32; 3],
    colour: [u8; 4],
    flags: u32,
}

impl FaceVertex {
    const ATTRIBUTES: [VertexAttribute; 4] =
        vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
    pub const LAYOUT: VertexBufferLayout<'static> = layout::<Self>(VertexStepMode::Vertex, &Self::ATTRIBUTES);

    fn of(face: &Face) -> [Self; 4] {
        let (colour, ink) = split(face.ink);
        let side = match face.side {
            Side::Unknown => 0,
            Side::Known { clipped: false } => KNOWN,
            Side::Known { clipped: true } => KNOWN | CLIPPED,
        };
        let flags = ink | side | marked(face.mark);
        let normals = face.normals.unwrap_or([face.normal(); 4]);
        std::array::from_fn(|at| Self { position: face.corners[at].0, normal: normals[at].0, colour, flags })
    }
}

/// One corner of a stroke, which is a rectangle on the screen.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct StrokeVertex {
    ends: [[f32; 3]; 2],
    controls: [[f32; 3]; 2],
    colour: [u8; 4],
    flags: u32,
}

impl StrokeVertex {
    const ATTRIBUTES: [VertexAttribute; 6] = vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3, 4 => Unorm8x4, 5 => Uint32
    ];
    pub const LAYOUT: VertexBufferLayout<'static> = layout::<Self>(VertexStepMode::Vertex, &Self::ATTRIBUTES);

    fn of(stroke: &Stroke) -> [Self; 4] {
        let (colour, ink) = split(stroke.ink);
        let conditional = if stroke.controls.is_some() { CONDITIONAL } else { 0 };
        let controls = stroke.controls.unwrap_or(stroke.ends).map(|point: Vector<f32>| point.0);
        let ends = stroke.ends.map(|point| point.0);
        [0, OTHER_SIDE, FAR_END | OTHER_SIDE, FAR_END].map(|corner| Self {
            ends,
            controls,
            colour,
            flags: ink | conditional | corner,
        })
    }
}

/// One use of a model.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct InstanceVertex {
    rows: [[f32; 4]; 3],
    main: [u8; 4],
    edge: [u8; 4],
    flags: u32,
}

impl InstanceVertex {
    const ATTRIBUTES: [VertexAttribute; 6] = vertex_attr_array![
        8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Unorm8x4, 12 => Unorm8x4, 13 => Uint32
    ];
    pub const LAYOUT: VertexBufferLayout<'static> = layout::<Self>(VertexStepMode::Instance, &Self::ATTRIBUTES);
}

impl From<&Instance> for InstanceVertex {
    fn from(instance: &Instance) -> Self {
        let row = |at: usize| {
            let [x, y, z] = instance.placement.matrix[at].0;
            [x, y, z, instance.placement.offset[at]]
        };
        let inverted = if instance.inverted { INVERTED } else { 0 };
        let clipped = if instance.clipped { CLIPPED } else { 0 };
        let flags = inverted | clipped | marked(instance.mark);
        Self { rows: [row(0), row(1), row(2)], main: instance.main, edge: instance.edge, flags }
    }
}

const fn layout<T>(step_mode: VertexStepMode, attributes: &[VertexAttribute]) -> VertexBufferLayout<'_> {
    VertexBufferLayout { array_stride: size_of::<T>() as u64, step_mode, attributes }
}

fn split(ink: Ink) -> ([u8; 4], u32) {
    match ink {
        Ink::Main => ([0; 4], MAIN_INK),
        Ink::Edge => ([0; 4], EDGE_INK),
        Ink::Fixed(colour) => (colour, 0),
    }
}

fn marked(mark: Mark) -> u32 {
    match mark {
        Mark::None => 0,
        Mark::Held => MARKED,
        Mark::Preview => MARKED | PREVIEW,
    }
}

/// Rectangles in the memory of the graphics chip: four corners each, in the order of [`corner_indices`].
pub struct Rectangles {
    pub buffer: wgpu::Buffer,
    pub count: u32,
}

impl Rectangles {
    fn new<V: Pod>(chip: &Chip, corners: &[[V; 4]]) -> Option<Self> {
        if corners.is_empty() {
            return None;
        }
        let bytes = bytemuck::cast_slice(corners.as_flattened());
        Some(Self { buffer: chip.filled(bytes, BufferUsages::VERTEX), count: corners.len() as u32 })
    }
}

/// A model in the memory of the graphics chip.
pub struct Uploaded {
    pub faces: Option<Rectangles>,
    pub strokes: [Option<Rectangles>; Layer::COUNT],
    /// The lowest and highest corner of the box around everything, unless it is empty.
    pub bounds: Option<[Vector<f32>; 2]>,
    /// Whether some surface is transparent by itself.
    pub has_clear: bool,
    /// Whether some surface has the main colour, which may be transparent.
    pub has_main: bool,
}

impl Uploaded {
    pub fn new(chip: &Chip, model: &Model) -> Self {
        let faces: Vec<_> = model.faces.iter().map(FaceVertex::of).collect();
        let strokes = model.strokes.each_ref().map(|strokes| {
            let corners: Vec<_> = strokes.iter().map(StrokeVertex::of).collect();
            Rectangles::new(chip, &corners)
        });
        Self {
            faces: Rectangles::new(chip, &faces),
            strokes,
            bounds: bounds(model),
            has_clear: model.faces.iter().any(|face| matches!(face.ink, Ink::Fixed([.., alpha]) if alpha < 255)),
            has_main: model.faces.iter().any(|face| face.ink == Ink::Main),
        }
    }

    /// The number of rectangles in the largest group.
    pub fn largest(&self) -> u32 {
        let strokes = self.strokes.iter().flatten().map(|group| group.count);
        strokes.chain(self.faces.as_ref().map(|group| group.count)).max().unwrap_or(0)
    }
}

fn bounds(model: &Model) -> Option<[Vector<f32>; 2]> {
    let corners = model.faces.iter().flat_map(|face| face.corners);
    let ends = model.strokes.iter().flatten().flat_map(|stroke| stroke.ends);
    corners.chain(ends).fold(None, |bounds, point| {
        let [low, high] = bounds.unwrap_or([point; 2]);
        let pick = |choose: fn(f32, f32) -> f32, with: Vector<f32>| {
            Vector(std::array::from_fn(|axis| choose(with[axis], point[axis])))
        };
        Some([pick(f32::min, low), pick(f32::max, high)])
    })
}

/// Two triangles for each of this many rectangles.
pub fn corner_indices(count: u32) -> Vec<u32> {
    (0..count).flat_map(|at| [0, 1, 2, 0, 2, 3].map(|corner| at * 4 + corner)).collect()
}

/// The graphics chip and the way to give it work.
pub struct Chip {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Chip {
    /// A new buffer with this content. It goes through the queue, as mapping memory fails if the chip is lost.
    pub fn filled(&self, bytes: &[u8], usage: BufferUsages) -> wgpu::Buffer {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes.len() as u64,
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }
}
