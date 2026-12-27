//! How a picture is put together, from the front to the back.
//!
//! 1. A *sheet* is made: which surface is nearest at each pixel, with its exact depth and its tilt.
//! 2. Strokes that no surface of the sheet hides are drawn. They ask for their own axis and not for each of their
//!    pixels, so that a surface never cuts a stroke that lies on it.
//! 3. If the sheet has transparent surfaces, their colours come below that, and it begins again with what is behind
//!    them. So every order is right, also of surfaces that go through each other.
//! 4. Solid surfaces and patterns come last.
//!
//! Everything is put below what is there already, which gives the same colours as the other way around.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use mesh::{Matrix, Placement, Vector};
use wgpu::{
    BindGroup, BindingResource, BufferUsages, CommandEncoder, IndexFormat, LoadOp, Operations, RenderPass, StoreOp,
    TextureFormat, TextureUsages, TextureView,
};

use crate::gpu::{Chip, InstanceVertex, Stock, Uploaded, address, corner_indices};
use crate::pipelines::{DEPTH, Pipelines, SAMPLES, SHEET, group, pictures};
use crate::scene::{FaceMode, Instance, Layer, Model, StrokeStyle, View};
use crate::surface::Image;
use crate::values::{DecalValues, FrameValues, SheetValues, StyleValues, Uniforms};
use crate::{Camera, Shot};

/// How much of what is behind transparent surfaces may be missing.
const REST: f32 = 1.0 / 64.0;
/// The most transparent surfaces behind each other. The others are too far away to be seen through these.
const MOST_CLEAR: usize = 12;
/// How much of the picture strokes may cover. If there are more, they get thinner.
const CROWDED: f64 = 0.33;
/// The angle between the two eyes, in degrees.
const EYES_APART: f64 = 2.5;

/// Whatever is needed for every picture.
pub struct Drawing {
    pipelines: Pipelines,
    format: TextureFormat,
    corners: wgpu::Buffer,
    corner_room: u32,
    models: Stock<Model, Uploaded>,
    images: Stock<Image, TextureView>,
    sampler: wgpu::Sampler,
    /// Has no colour.
    blank: TextureView,
    /// The sheet of nothing, right before the eye.
    eye: TextureView,
    canvas: Option<Canvas>,
}

/// The pictures that are drawn into before the result is put together.
struct Canvas {
    size: [u32; 2],
    colour: TextureView,
    depth: TextureView,
    sheet_depth: TextureView,
    /// Solid surfaces, and all that is put together so far.
    solid: Part,
    result: Part,
    /// The last two sheets, by turns.
    sheets: [TextureView; 2],
    /// Transparent surfaces, if there were any so far.
    clear: Option<Part>,
}

/// A picture that is needed for the result.
struct Part {
    view: TextureView,
    read: BindGroup,
}

/// Neighbouring instances that can be drawn at once.
struct Batch<'a> {
    first: &'a Instance,
    /// The address of the model.
    model: usize,
    instances: Range<u32>,
    decal: Decal,
    /// The lowest opacity that any of the surfaces has.
    opacity: u8,
}

/// Which picture is on something: the place of its values, and what it reads.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Decal {
    values: usize,
    images: [usize; 2],
}

/// Instances that are seen together.
struct Crowd<'a> {
    batches: Vec<Batch<'a>>,
    /// The corners of the boxes around all instances.
    corners: Vec<Vector<f64>>,
    /// How long the strokes of each layer are together, and how many dots it has.
    lengths: [(f64, f64); Layer::COUNT],
}

/// A view on its way into the picture.
struct Seen<'a> {
    view: &'a View,
    /// The places of its scene and of its own instances in the list of crowds.
    crowds: [usize; 2],
    /// Its place among all frames, one of which may be for the other eye.
    frame: usize,
    /// The place of its first style.
    styles: usize,
    /// The places of its patterns, and whether they are before everything.
    patterns: Vec<(usize, bool)>,
    /// Left side, top, width and height in whole pixels.
    area: [u32; 4],
}

/// All that has to be sent for a picture, and how to choose from it.
struct Work<'a> {
    crowds: Vec<Crowd<'a>>,
    seen: Vec<Seen<'a>>,
    instances: wgpu::Buffer,
    frames: BindGroup,
    styles: BindGroup,
    patterns: BindGroup,
    decals: HashMap<[usize; 2], BindGroup>,
    /// How often it has to begin again behind transparent surfaces.
    clear: usize,
}

impl Drawing {
    pub fn new(chip: &Chip, format: TextureFormat) -> Self {
        let sampler = chip.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let eye = chip.texture([1, 1], [1, 1], SHEET, usage);
        chip.fill(eye.as_image_copy(), [1, 1], bytemuck::cast_slice(&[f32::MIN_POSITIVE, 0.0]));
        let corner_room = 1024;
        Self {
            pipelines: Pipelines::new(chip, format),
            format,
            corners: corner_buffer(chip, corner_room),
            corner_room,
            models: Stock::default(),
            images: Stock::default(),
            sampler,
            blank: chip.canvas([1, 1], 1, TextureFormat::Rgba8Unorm).create_view(&Default::default()),
            eye: eye.create_view(&Default::default()),
            canvas: None,
        }
    }

    pub fn draw(&mut self, chip: &Chip, target: &wgpu::Texture, shots: &[Shot<'_>]) {
        let size = [target.width(), target.height()];
        let work = self.prepare(chip, shots, size);
        let format = self.format;
        let canvas = match self.canvas.take().filter(|canvas| canvas.size == size) {
            Some(canvas) => self.canvas.insert(canvas),
            None => self.canvas.insert(Canvas::new(chip, &self.pipelines, format, size)),
        };
        if work.clear > 0 && canvas.clear.is_none() {
            canvas.clear = Some(Part::new(chip, &self.pipelines, format, size));
        }
        let Some(canvas) = &self.canvas else { return };
        let target = target.create_view(&Default::default());
        let mut commands = chip.device.create_command_encoder(&Default::default());
        let first = |seen: &Seen<'_>| seen.frame < shots.len();
        self.put_together(chip, &mut commands, canvas, &work, &first);
        self.show(&mut commands, canvas, &target, &work, LoadOp::Clear(wgpu::Color::TRANSPARENT), &|seen| {
            first(seen).then_some(usize::from(seen.view.look.stereo))
        });
        if work.seen.iter().any(|seen| !first(seen)) {
            self.put_together(chip, &mut commands, canvas, &work, &|seen| !first(seen));
            self.show(&mut commands, canvas, &target, &work, LoadOp::Load, &|seen| (!first(seen)).then_some(2));
        }
        chip.queue.submit([commands.finish()]);
    }

    /// Sends everything that is new, and the values for this picture.
    fn prepare<'a>(&mut self, chip: &Chip, shots: &[Shot<'a>], size: [u32; 2]) -> Work<'a> {
        self.models.sweep();
        self.images.sweep();
        let mut decals = vec![DecalValues::default()];
        let mut groups = HashMap::from([([0; 2], [&self.blank; 2].map(TextureView::clone))]);
        let mut rows = Vec::new();
        let mut crowds = Vec::new();
        let mut scenes: Vec<*const crate::Scene> = Vec::new();
        let mut places = Vec::new();
        for shot in shots {
            let scene = scenes.iter().position(|scene| std::ptr::eq(*scene, shot.scene)).unwrap_or(crowds.len());
            for (at, instances) in [(scene, &shot.scene.instances), (usize::MAX, &shot.view.own)] {
                if at >= crowds.len() {
                    crowds.push(self.crowd(chip, instances, &mut rows, &mut decals, &mut groups));
                    scenes.push(if at == usize::MAX { std::ptr::null() } else { shot.scene });
                }
            }
            places.push([scene, crowds.len() - 1]);
        }

        let (mut frames, mut styles, mut patterns, mut seen) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let eyes = shots.iter().zip(&places).map(|(shot, places)| (shot, places, 0.0));
        let others = shots.iter().zip(&places).filter(|(shot, _)| shot.view.look.stereo);
        for (shot, places, is_other) in eyes.chain(others.map(|(shot, places)| (shot, places, 1.0))) {
            let view = shot.view;
            let camera = eye(view, is_other);
            let crowd: &Crowd<'_> = &crowds[places[0]];
            frames.push(FrameValues::new(view, camera, &crowd.corners));
            let Some(area) = visible(view, size) else { continue };
            let first = styles.len();
            let density = view.look.density;
            let style = |style| StyleValues::new(style, density, crowd.widest(style, camera));
            styles.extend(view.look.strokes.iter().map(style));
            let frame = crate::Frame { camera, ..view.frame };
            let own = view.look.sheets.iter().filter_map(|sheet| {
                patterns.push(SheetValues::new(sheet, view.look.density, frame)?);
                Some((patterns.len() - 1, sheet.is_before))
            });
            let patterns = own.collect();
            seen.push(Seen { view, crowds: *places, frame: frames.len() - 1, styles: first, patterns, area });
        }
        let clear = seen.iter().map(|seen| clear_surfaces(seen, &crowds)).max().unwrap_or(0);
        let (frames, styles) = (Uniforms::new(chip, &frames), Uniforms::new(chip, &styles));
        let (patterns, decals) = (Uniforms::new(chip, &patterns), Uniforms::new(chip, &decals));
        let layouts = &self.pipelines;
        let groups = groups.into_iter().map(|(images, [picture, gloss])| {
            let [picture, gloss] = [&picture, &gloss].map(BindingResource::TextureView);
            let resources = vec![decals.resource(), picture, gloss, BindingResource::Sampler(&self.sampler)];
            (images, group(chip, &layouts.decal, resources))
        });
        Work {
            instances: chip.filled(bytemuck::cast_slice(&rows), BufferUsages::VERTEX),
            frames: group(chip, &layouts.frame, vec![frames.resource()]),
            styles: group(chip, &layouts.style, vec![styles.resource()]),
            patterns: group(chip, &layouts.plane, vec![patterns.resource()]),
            decals: groups.collect(),
            crowds,
            seen,
            clear,
        }
    }

    /// Sends the new models and images of some instances and puts those together that can be drawn at once.
    fn crowd<'a>(
        &mut self,
        chip: &Chip,
        instances: &'a [Instance],
        rows: &mut Vec<InstanceVertex>,
        decals: &mut Vec<DecalValues>,
        groups: &mut HashMap<[usize; 2], [TextureView; 2]>,
    ) -> Crowd<'a> {
        let mut lengths = [(0.0, 0.0); Layer::COUNT];
        let mut corners = Vec::new();
        let mut order = Vec::with_capacity(instances.len());
        for instance in instances {
            let model = self.models.of(&instance.model, |model| Uploaded::new(chip, model));
            if model.largest() > self.corner_room {
                self.corner_room = model.largest().next_power_of_two();
                self.corners = corner_buffer(chip, self.corner_room);
            }
            let placement: Placement = instance.placement.to();
            let size = mean_scale(placement.matrix);
            for ((length, dots), (own, own_dots)) in lengths.iter_mut().zip(model.lengths) {
                *length += f64::from(own) * size;
                *dots += f64::from(own_dots);
            }
            if let Some(limits) = model.bounds.map(|bounds| bounds.map(Vector::real)) {
                let corner = |at: usize| Vector(std::array::from_fn(|axis| limits[at >> axis & 1][axis]));
                corners.extend((0..8).map(|at| placement * corner(at)));
            }
            let decal = instance.decal.as_ref().map_or(Decal::default(), |(decal, placement)| {
                decals.push(DecalValues::new(decal, placement));
                let gloss = decal.gloss.as_ref();
                let images = [address(&decal.picture), gloss.map_or(0, address)];
                groups.entry(images).or_insert_with(|| {
                    let mut view = |image: &Arc<Image>| self.images.of(image, |image| chip.image(image)).clone();
                    let picture = view(&decal.picture);
                    [picture, gloss.map_or_else(|| self.blank.clone(), view)]
                });
                Decal { values: decals.len() - 1, images }
            });
            order.push((address(&instance.model), decal, instance));
        }
        order.sort_by_key(|(model, decal, _)| (*model, *decal));
        let start = rows.len() as u32;
        rows.extend(order.iter().map(|(_, _, instance)| InstanceVertex::from(*instance)));
        let mut at = start;
        let same = |a: &(usize, Decal, &Instance), b: &(usize, Decal, &Instance)| {
            (a.0, a.1) == (b.0, b.1) && a.2.occasion == b.2.occasion
        };
        let batches = order.chunk_by(same).map(|together| {
            let (model, decal, first) = together[0];
            let instances = at..at + together.len() as u32;
            at = instances.end;
            let model_values = self.models.get(model);
            let own = model_values.map_or(255, |model| model.opacity);
            let has_main = model_values.is_some_and(|model| model.has_main);
            let mains = together.iter().filter(|_| has_main).map(|(_, _, instance)| instance.main[3]);
            Batch { first, model, instances, decal, opacity: mains.min().unwrap_or(255).min(own) }
        });
        Crowd { batches: batches.collect(), corners, lengths }
    }

    /// Draws some of the views, see the top of this file.
    fn put_together(
        &self,
        chip: &Chip,
        commands: &mut CommandEncoder,
        canvas: &Canvas,
        work: &Work<'_>,
        wanted: &dyn Fn(&Seen<'_>) -> bool,
    ) {
        let ways = &self.pipelines;
        for turn in 0..=work.clear {
            let is_last = turn == work.clear;
            let near = if turn == 0 { &self.eye } else { &canvas.sheets[(turn + 1) % 2] };
            let far = &canvas.sheets[turn % 2];
            let before = pictures(chip, &ways.sheets, [near, &self.eye]);
            let around = pictures(chip, &ways.sheets, [near, far]);

            let clear = [(&ways.solid_sheet, false), (&ways.clear_sheet, true)];
            let ways_here = if is_last { &clear[..1] } else { &clear[..] };
            self.faces(commands, far, None, &canvas.sheet_depth, work, wanted, &before, ways_here);
            if is_last {
                let (part, ways) = (&canvas.solid, [(&ways.solid, false)]);
                self.faces(commands, &canvas.colour, Some(&part.view), &canvas.depth, work, wanted, &before, &ways);
            } else if let Some(part) = &canvas.clear {
                let ways = [(&ways.hiding, false), (&ways.clear, true)];
                self.faces(commands, &canvas.colour, Some(&part.view), &canvas.depth, work, wanted, &before, &ways);
            }

            let load = if turn == 0 { LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { LoadOp::Load };
            let mut pass = begin(commands, &canvas.result.view, None, None, load);
            for seen in work.seen.iter().filter(|seen| wanted(seen)) {
                seen.enter(&mut pass);
                self.patterns(&mut pass, work, seen, turn == 0, true);
                self.strokes(&mut pass, work, seen, &around, turn == 0);
            }
            let part = if is_last { Some(&canvas.solid) } else { canvas.clear.as_ref() };
            if let Some(part) = part {
                enter(&mut pass, [0, 0, canvas.size[0], canvas.size[1]]);
                pass.set_pipeline(&ways.below);
                pass.set_bind_group(0, &part.read, &[]);
                pass.draw(0..3, 0..1);
            }
            for seen in work.seen.iter().filter(|seen| wanted(seen)) {
                seen.enter(&mut pass);
                self.patterns(&mut pass, work, seen, is_last, false);
            }
        }
    }

    /// Draws surfaces in some ways, each for all or only for transparent ones.
    #[allow(clippy::too_many_arguments, reason = "all of it differs between the uses")]
    fn faces(
        &self,
        commands: &mut CommandEncoder,
        target: &TextureView,
        resolved: Option<&TextureView>,
        depth: &TextureView,
        work: &Work<'_>,
        wanted: &dyn Fn(&Seen<'_>) -> bool,
        sheets: &BindGroup,
        ways: &[(&wgpu::RenderPipeline, bool)],
    ) {
        let mut pass = begin(commands, target, resolved, Some(depth), LoadOp::Clear(wgpu::Color::TRANSPARENT));
        pass.set_index_buffer(self.corners.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(1, work.instances.slice(..));
        pass.set_bind_group(2, sheets, &[]);
        for seen in work.seen.iter().filter(|seen| wanted(seen) && seen.view.look.faces != FaceMode::Hidden) {
            seen.enter(&mut pass);
            pass.set_bind_group(0, &work.frames, &[Uniforms::<FrameValues>::offset(seen.frame)]);
            for (way, only_clear) in ways {
                pass.set_pipeline(way);
                for batch in seen.batches(work).filter(|batch| !only_clear || batch.opacity < 255) {
                    let faces = self.models.get(batch.model).and_then(|model| model.faces.as_ref());
                    let (Some(faces), Some(decal)) = (faces, work.decals.get(&batch.decal.images)) else { continue };
                    pass.set_bind_group(1, decal, &[Uniforms::<DecalValues>::offset(batch.decal.values)]);
                    pass.set_vertex_buffer(0, faces.buffer.slice(..));
                    pass.draw_indexed(0..faces.count * 6, 0, batch.instances.clone());
                }
            }
        }
    }

    fn strokes(&self, pass: &mut RenderPass<'_>, work: &Work<'_>, seen: &Seen<'_>, sheets: &BindGroup, is_first: bool) {
        pass.set_pipeline(&self.pipelines.strokes);
        pass.set_index_buffer(self.corners.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(1, work.instances.slice(..));
        pass.set_bind_group(0, &work.frames, &[Uniforms::<FrameValues>::offset(seen.frame)]);
        pass.set_bind_group(2, sheets, &[]);
        // The highest layer is the one in front. What is also seen behind surfaces is always in front of them.
        let styles = seen.view.look.strokes.iter().enumerate().rev();
        for (at, style) in styles.filter(|(_, style)| (is_first || style.covered == 0.0) && style.width > 0.0) {
            pass.set_bind_group(1, &work.styles, &[Uniforms::<StyleValues>::offset(seen.styles + at)]);
            for batch in seen.batches(work) {
                let strokes =
                    self.models.get(batch.model).and_then(|model| model.strokes[style.layer as usize].as_ref());
                let Some(strokes) = strokes else { continue };
                pass.set_vertex_buffer(0, strokes.buffer.slice(..));
                pass.draw_indexed(0..strokes.count * 6, 0, batch.instances.clone());
            }
        }
    }

    fn patterns(&self, pass: &mut RenderPass<'_>, work: &Work<'_>, seen: &Seen<'_>, is_turn: bool, is_before: bool) {
        for (at, _) in seen.patterns.iter().filter(|(_, before)| is_turn && *before == is_before) {
            pass.set_pipeline(&self.pipelines.pattern);
            pass.set_bind_group(0, &work.patterns, &[Uniforms::<SheetValues>::offset(*at)]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Brings the result to where it is wanted. `way` chooses how for each view.
    fn show(
        &self,
        commands: &mut CommandEncoder,
        canvas: &Canvas,
        target: &TextureView,
        work: &Work<'_>,
        load: LoadOp<wgpu::Color>,
        way: &dyn Fn(&Seen<'_>) -> Option<usize>,
    ) {
        let mut pass = begin(commands, target, None, None, load);
        for seen in &work.seen {
            let Some(way) = way(seen) else { continue };
            enter(&mut pass, seen.area);
            pass.set_pipeline(&self.pipelines.shown[way]);
            pass.set_bind_group(0, &canvas.result.read, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl Seen<'_> {
    /// The batches that this view shows.
    fn batches<'a>(&'a self, work: &'a Work<'_>) -> impl Iterator<Item = &'a Batch<'a>> {
        let all = self.crowds.iter().flat_map(|crowd| &work.crowds[*crowd].batches);
        all.filter(|batch| self.view.shows(batch.first))
    }

    fn enter(&self, pass: &mut RenderPass<'_>) {
        let area = self.view.frame.area;
        pass.set_viewport(area.x as f32, area.y as f32, area.width as f32, area.height as f32, 0.0, 1.0);
        let [x, y, width, height] = self.area;
        pass.set_scissor_rect(x, y, width, height);
    }
}

fn enter(pass: &mut RenderPass<'_>, [x, y, width, height]: [u32; 4]) {
    pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0.0, 1.0);
    pass.set_scissor_rect(x, y, width, height);
}

impl Crowd<'_> {
    /// The largest width with which the strokes of a layer leave the surfaces between them to be seen.
    fn widest(&self, style: &StrokeStyle, camera: Camera) -> f32 {
        let range = Vector::<f64>::AXES.map(|axis| {
            let along = self.corners.iter().map(|corner| axis.dot(*corner));
            along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| (low.min(at), high.max(at)))
        });
        let [x, y, z] = range.map(|(low, high)| (high - low).max(0.0));
        let [right, up, away] = camera.orientation.0[2].map(f64::abs).0;
        // The box around everything, as large as it is seen.
        let room = CROWDED * (right * y * z + up * x * z + away * x * y) * camera.scale * camera.scale;
        let (length, dots) = self.lengths[style.layer as usize];
        // Where there is no room at all, there is nothing to be seen but strokes.
        if room <= 0.0 {
            return f32::INFINITY;
        }
        let by_length = room / (length * camera.scale);
        by_length.min((room / dots).sqrt()) as f32
    }
}

/// How often it has to begin again behind transparent surfaces, for this view.
fn clear_surfaces(seen: &Seen<'_>, crowds: &[Crowd<'_>]) -> usize {
    let batches = seen.crowds.iter().flat_map(|crowd| &crowds[*crowd].batches);
    let clear = batches.filter(|batch| batch.opacity < 255 && seen.view.shows(batch.first));
    let (lowest, surfaces) = clear.fold((255, 0), |(lowest, surfaces), batch| {
        let own: usize = batch.first.model.faces.len() * batch.instances.len();
        (batch.opacity.min(lowest), surfaces + own)
    });
    if surfaces == 0 || seen.view.look.faces == FaceMode::Hidden {
        return 0;
    }
    let left = 1.0 - f32::from(lowest).max(1.0) / 255.0;
    ((REST.ln() / left.ln()).ceil() as usize).clamp(1, MOST_CLEAR).min(surfaces)
}

/// How much larger things become on the whole.
fn mean_scale(matrix: Matrix) -> f64 {
    (matrix.0.iter().map(|row| row.dot(*row)).sum::<f64>() / 3.0).sqrt()
}

/// The camera of one of the eyes.
fn eye(view: &View, other: f64) -> Camera {
    let camera = view.frame.camera;
    if view.look.stereo { camera.orbited(EYES_APART * (other - 0.5), 0.0) } else { camera }
}

fn corner_buffer(chip: &Chip, count: u32) -> wgpu::Buffer {
    chip.filled(bytemuck::cast_slice(&corner_indices(count)), BufferUsages::INDEX)
}

fn begin<'a>(
    commands: &'a mut CommandEncoder,
    target: &TextureView,
    resolved: Option<&TextureView>,
    depth: Option<&TextureView>,
    load: LoadOp<wgpu::Color>,
) -> RenderPass<'a> {
    let store = if resolved.is_some() { StoreOp::Discard } else { StoreOp::Store };
    commands.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: resolved,
            ops: Operations { load, store },
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Discard }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// The part of a view that lies inside a picture of this size, in whole pixels.
fn visible(view: &View, size: [u32; 2]) -> Option<[u32; 4]> {
    let area = view.frame.area;
    let clamp = |value: f64, most: u32| (value.round().max(0.0) as u32).min(most);
    let (left, right) = (clamp(area.x, size[0]), clamp(area.x + area.width, size[0]));
    let (top, bottom) = (clamp(area.y, size[1]), clamp(area.y + area.height, size[1]));
    (left < right && top < bottom).then(|| [left, top, right - left, bottom - top])
}

impl Canvas {
    fn new(chip: &Chip, pipelines: &Pipelines, colour: TextureFormat, size: [u32; 2]) -> Self {
        let layer = |samples, format| chip.canvas(size, samples, format).create_view(&Default::default());
        Self {
            size,
            colour: layer(SAMPLES, colour),
            depth: layer(SAMPLES, DEPTH),
            sheet_depth: layer(1, DEPTH),
            solid: Part::new(chip, pipelines, colour, size),
            result: Part::new(chip, pipelines, colour, size),
            sheets: [layer(1, SHEET), layer(1, SHEET)],
            clear: None,
        }
    }
}

impl Part {
    fn new(chip: &Chip, pipelines: &Pipelines, format: TextureFormat, size: [u32; 2]) -> Self {
        let view = chip.canvas(size, 1, format).create_view(&Default::default());
        Self { read: pictures(chip, &pipelines.picture, [&view]), view }
    }
}
