use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, Mutex, Weak};

use bytemuck::{Pod, Zeroable};
use futures_channel::oneshot;
use mesh::{Placement, Vector};
use wgpu::{
    BindGroup, BindGroupLayout, BufferUsages, CompareFunction, CurrentSurfaceTexture, IndexFormat, TextureFormat,
    TextureUsages,
};

use crate::gpu::{Chip, FaceVertex, InstanceVertex, StrokeVertex, Uploaded, corner_indices};
use crate::scene::{Instance, Layer, Look, Model, StrokeRule, StrokeStyle};
use crate::{Frame, Scene, View};

/// How many points each pixel is made of, for soft borders.
const SAMPLES: u32 = 4;
const DEPTH: TextureFormat = TextureFormat::Depth24Plus;
/// How uniform values must be spaced on every graphics chip.
const SPACING: usize = 256;
/// The nearest and farthest depth of the scene, with room for strokes that are pulled forward.
const DEPTH_RANGE: [f64; 2] = [0.02, 0.98];

/// Why no graphics are available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    /// The browser or machine offers no graphics chip that can be used.
    NoAdapter(String),
    /// There is one, but it refused to work.
    NoDevice(String),
    /// It can't draw into this place of the screen.
    NoSurface(String),
}

impl fmt::Display for SetupError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(out, "no graphics chip can be used: {why}"),
            Self::NoDevice(why) => write!(out, "the graphics chip refused to work: {why}"),
            Self::NoSurface(why) => write!(out, "can't draw into this place of the screen: {why}"),
        }
    }
}

impl std::error::Error for SetupError {}

/// A place on the screen to draw into.
pub struct Screen {
    surface: wgpu::Surface<'static>,
    settings: wgpu::SurfaceConfiguration,
    is_ready: bool,
}

/// A finished picture: rows from the top, four bytes per pixel, colours multiplied with their opacity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Red, green, blue and opacity of all pixels.
    pub pixels: Vec<u8>,
}

impl Picture {
    /// The pixels with colours that are independent of their opacity, as picture files have them.
    pub fn straight(&self) -> impl Iterator<Item = u8> {
        self.pixels.as_chunks::<4>().0.iter().flat_map(|[colours @ .., opacity]| {
            let straight = |colour: u8| (u32::from(colour) * 255 / u32::from(*opacity).max(1)).min(255) as u8;
            let [red, green, blue] = colours.map(straight);
            [red, green, blue, *opacity]
        })
    }
}

/// Answers once the graphics chip has gone away, so that a new [`Renderer`] is needed.
pub type Lost = oneshot::Receiver<()>;

/// Draws scenes. It keeps every [`Model`] on the graphics chip as long as somebody holds it.
pub struct Renderer {
    chip: Chip,
    format: TextureFormat,
    solid_faces: wgpu::RenderPipeline,
    clear_faces: wgpu::RenderPipeline,
    strokes: wgpu::RenderPipeline,
    frames: Uniforms<FrameValues>,
    styles: Uniforms<StyleValues>,
    corners: wgpu::Buffer,
    corner_room: u32,
    /// By address, which the Weak keeps taken.
    models: HashMap<usize, (Weak<Model>, Uploaded)>,
    canvas: Option<Canvas>,
}

/// The pictures that are drawn into before the result is put together.
struct Canvas {
    size: [u32; 2],
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// Neighbouring instances of the same model.
struct Batch {
    /// Its address.
    model: usize,
    instances: Range<u32>,
    is_main_clear: bool,
}

impl Renderer {
    /// Gets a graphics chip ready to make pictures that are not shown on the screen.
    pub async fn new() -> Result<Self, SetupError> {
        Self::on(&adapter(&instance().await, None).await?, TextureFormat::Rgba8Unorm)
            .await
            .map(|(renderer, _)| renderer)
    }

    /// Gets a graphics chip ready to draw into a place of the screen, for example a canvas of a page.
    pub async fn for_screen(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
    ) -> Result<(Self, Screen, Lost), SetupError> {
        let instance = instance().await;
        let no_surface = |error: &dyn fmt::Display| SetupError::NoSurface(error.to_string());
        let surface = instance.create_surface(target).map_err(|error| no_surface(&error))?;
        let adapter = adapter(&instance, Some(&surface)).await?;
        let mut settings =
            surface.get_default_config(&adapter, 1, 1).ok_or_else(|| no_surface(&"no picture format fits"))?;
        let abilities = surface.get_capabilities(&adapter);
        // Colours are mixed as they are written in files, as every other part editor does.
        settings.format = settings.format.remove_srgb_suffix();
        if abilities.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            settings.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        }
        let (renderer, lost) = Self::on(&adapter, settings.format).await?;
        Ok((renderer, Screen { surface, settings, is_ready: false }, lost))
    }

    async fn on(adapter: &wgpu::Adapter, format: TextureFormat) -> Result<(Self, Lost), SetupError> {
        let info = adapter.get_info();
        tracing::debug!(name = info.name, backend = %info.backend, ?format, "using graphics chip");
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })
            .await
            .map_err(|error| SetupError::NoDevice(error.to_string()))?;
        let (lose, lost) = oneshot::channel();
        let lose = Mutex::new(Some(lose));
        device.set_device_lost_callback(move |reason, message| {
            tracing::debug!(?reason, message, "lost the graphics chip");
            if let Some(lose) = lose.lock().ok().and_then(|mut lose| lose.take()) {
                // Nobody may be waiting for it.
                let _ = lose.send(());
            }
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let frames = Uniforms::new(&device);
        let styles = Uniforms::new(&device);
        let pipeline = |plan: PipelinePlan<'_>| plan.build(&device, &shader, format, [&frames.layout, &styles.layout]);
        let solid_faces = pipeline(PipelinePlan {
            entries: ["face_vertex", "solid_face"],
            corners: FaceVertex::LAYOUT,
            is_solid: true,
        });
        let clear_faces = pipeline(PipelinePlan {
            entries: ["face_vertex", "clear_face"],
            corners: FaceVertex::LAYOUT,
            is_solid: false,
        });
        let strokes = pipeline(PipelinePlan {
            entries: ["stroke_vertex", "stroke_colour"],
            corners: StrokeVertex::LAYOUT,
            is_solid: false,
        });
        let corner_room = 1024;
        let chip = Chip { device, queue };
        let corners = corner_buffer(&chip, corner_room);
        let renderer = Self {
            chip,
            format,
            solid_faces,
            clear_faces,
            strokes,
            frames,
            styles,
            corners,
            corner_room,
            models: HashMap::new(),
            canvas: None,
        };
        Ok((renderer, lost))
    }

    /// Draws views of a scene into a place of the screen with this size in pixels. Whatever no view covers stays
    /// transparent. Returns whether it is shown; if not, the place was not ready and the next try will do.
    pub fn show(&mut self, screen: &mut Screen, [width, height]: [u32; 2], scene: &Scene, views: &[View]) -> bool {
        let most = self.chip.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.clamp(1, most), height.clamp(1, most));
        if !screen.is_ready || [screen.settings.width, screen.settings.height] != [width, height] {
            (screen.settings.width, screen.settings.height) = (width, height);
            screen.surface.configure(&self.chip.device, &screen.settings);
            screen.is_ready = true;
        }
        let texture = match screen.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => texture,
            CurrentSurfaceTexture::Suboptimal(texture) => {
                screen.is_ready = false;
                texture
            }
            missing => {
                tracing::debug!(?missing, "the screen is not ready");
                screen.is_ready = false;
                return false;
            }
        };
        self.draw(&texture.texture, scene, views);
        self.chip.queue.present(texture);
        true
    }

    /// Makes a picture without showing it. Nothing comes back if the graphics chip went away meanwhile.
    pub async fn picture(&mut self, scene: &Scene, view: &View) -> Option<Picture> {
        let most = self.chip.device.limits().max_texture_dimension_2d;
        let area = view.frame.area;
        let [width, height] = [area.x + area.width, area.y + area.height].map(|size| (size as u32).clamp(1, most));
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let texture = texture(&self.chip.device, [width, height], 1, self.format, usage);
        self.draw(&texture, scene, std::slice::from_ref(view));

        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.chip.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut commands = self.chip.device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        commands.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
            texture.size(),
        );
        self.chip.queue.submit([commands.finish()]);
        let (done, ready) = oneshot::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            // Whoever waited may have left.
            let _ = done.send(result);
        });
        // Browsers do this by themselves.
        self.chip.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        ready.await.ok()?.ok()?;
        let bytes = buffer.get_mapped_range(..).ok()?;
        let mut pixels: Vec<u8> =
            bytes.chunks_exact(row as usize).flat_map(|line| &line[..width as usize * 4]).copied().collect();
        if self.format == TextureFormat::Bgra8Unorm {
            pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        }
        Some(Picture { width, height, pixels })
    }

    fn draw(&mut self, target: &wgpu::Texture, scene: &Scene, views: &[View]) {
        self.upload(scene);
        let (batches, rows) = self.batches(scene);
        let instances = self.chip.filled(bytemuck::cast_slice(&rows), BufferUsages::VERTEX);
        let bounds = self.bounds(scene);
        let frames: Vec<_> = views.iter().map(|view| FrameValues::new(view, &bounds)).collect();
        let styles: Vec<_> = views.iter().flat_map(|view| &view.look.strokes).map(StyleValues::from).collect();
        let frame_values = self.frames.write(&self.chip, &frames);
        let style_values = self.styles.write(&self.chip, &styles);

        let size = [target.width(), target.height()];
        if self.canvas.as_ref().is_none_or(|canvas| canvas.size != size) {
            self.canvas = Some(Canvas::new(&self.chip.device, self.format, size));
        }
        let Some(canvas) = &self.canvas else { return };
        let view = target.create_view(&Default::default());
        let mut commands = self.chip.device.create_command_encoder(&Default::default());
        let mut pass = commands.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.colour,
                depth_slice: None,
                resolve_target: Some(&view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &canvas.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_index_buffer(self.corners.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(1, instances.slice(..));

        let mut style_at = 0;
        for (at, view) in views.iter().enumerate() {
            let styles = style_at..style_at + view.look.strokes.len();
            style_at = styles.end;
            let Some([x, y, width, height]) = visible(view, size) else { continue };
            let area = view.frame.area;
            pass.set_viewport(area.x as f32, area.y as f32, area.width as f32, area.height as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, width, height);
            pass.set_bind_group(0, &frame_values, &[(at * SPACING) as u32]);
            pass.set_bind_group(1, &style_values, &[0]);
            if view.look.faces != crate::FaceMode::Hidden {
                pass.set_pipeline(&self.solid_faces);
                self.draw_faces(&mut pass, &batches, |_, _| true);
                pass.set_pipeline(&self.clear_faces);
                self.draw_faces(&mut pass, &batches, |batch, model| {
                    model.has_clear || (batch.is_main_clear && model.has_main)
                });
            }
            pass.set_pipeline(&self.strokes);
            for (style, at) in view.look.strokes.iter().zip(styles) {
                pass.set_bind_group(1, &style_values, &[(at * SPACING) as u32]);
                self.draw_strokes(&mut pass, &batches, style.layer);
            }
        }
        drop(pass);
        self.chip.queue.submit([commands.finish()]);
    }

    fn draw_faces(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        batches: &[Batch],
        wants: impl Fn(&Batch, &Uploaded) -> bool,
    ) {
        for batch in batches {
            let Some((_, model)) = self.models.get(&batch.model) else { continue };
            let Some(faces) = model.faces.as_ref().filter(|_| wants(batch, model)) else { continue };
            pass.set_vertex_buffer(0, faces.buffer.slice(..));
            pass.draw_indexed(0..faces.count * 6, 0, batch.instances.clone());
        }
    }

    fn draw_strokes(&self, pass: &mut wgpu::RenderPass<'_>, batches: &[Batch], layer: Layer) {
        for batch in batches {
            let Some((_, model)) = self.models.get(&batch.model) else { continue };
            let Some(strokes) = &model.strokes[layer as usize] else { continue };
            pass.set_vertex_buffer(0, strokes.buffer.slice(..));
            pass.draw_indexed(0..strokes.count * 6, 0, batch.instances.clone());
        }
    }

    /// Sends new models to the graphics chip and forgets those that nobody holds anymore.
    fn upload(&mut self, scene: &Scene) {
        self.models.retain(|_, (model, _)| model.strong_count() > 0);
        let mut largest = 0;
        for instance in &scene.instances {
            let (_, uploaded) = self
                .models
                .entry(address(&instance.model))
                .or_insert_with(|| (Arc::downgrade(&instance.model), Uploaded::new(&self.chip, &instance.model)));
            largest = largest.max(uploaded.largest());
        }
        if largest > self.corner_room {
            self.corner_room = largest.next_power_of_two();
            self.corners = corner_buffer(&self.chip, self.corner_room);
        }
    }

    /// All instances, those of the same model next to each other.
    fn batches(&self, scene: &Scene) -> (Vec<Batch>, Vec<InstanceVertex>) {
        let mut order: Vec<&Instance> = scene.instances.iter().collect();
        order.sort_by_key(|instance| address(&instance.model));
        let mut at = 0;
        let batches = order
            .chunk_by(|a, b| Arc::ptr_eq(&a.model, &b.model))
            .map(|same| {
                let start = at;
                at += same.len() as u32;
                Batch {
                    model: address(&same[0].model),
                    instances: start..at,
                    is_main_clear: same.iter().any(|instance| instance.main[3] < 255),
                }
            })
            .collect();
        (batches, order.into_iter().map(InstanceVertex::from).collect())
    }

    /// The corners of the boxes around all instances.
    fn bounds(&self, scene: &Scene) -> Vec<Vector<f64>> {
        let boxes = scene.instances.iter().filter_map(|instance| {
            let (_, model) = self.models.get(&address(&instance.model))?;
            Some((instance.placement.to(), model.bounds?.map(|corner| corner.real())))
        });
        let corners = boxes.flat_map(|(placement, limits): (Placement, _)| {
            (0..8).map(move |at: usize| placement * Vector(std::array::from_fn(|axis| limits[at >> axis & 1][axis])))
        });
        corners.collect()
    }
}

fn address(model: &Arc<Model>) -> usize {
    Arc::as_ptr(model).addr()
}

async fn instance() -> wgpu::Instance {
    wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor::new_without_display_handle()).await
}

async fn adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'static>>,
) -> Result<wgpu::Adapter, SetupError> {
    let wishes = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface,
        ..Default::default()
    };
    instance.request_adapter(&wishes).await.map_err(|error| SetupError::NoAdapter(error.to_string()))
}

fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    sample_count: u32,
    format: TextureFormat,
    usage: TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn corner_buffer(chip: &Chip, count: u32) -> wgpu::Buffer {
    chip.filled(bytemuck::cast_slice(&corner_indices(count)), BufferUsages::INDEX)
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
    fn new(device: &wgpu::Device, colour: TextureFormat, size: [u32; 2]) -> Self {
        let layer = |format| {
            texture(device, size, SAMPLES, format, TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default())
        };
        Self { size, colour: layer(colour), depth: layer(DEPTH) }
    }
}

/// What sets the ways of drawing apart.
struct PipelinePlan<'a> {
    /// The functions of the shader for corners and for pixels.
    entries: [&'a str; 2],
    corners: wgpu::VertexBufferLayout<'static>,
    /// Whether it covers everything behind it.
    is_solid: bool,
}

impl PipelinePlan<'_> {
    fn build(
        self,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        format: TextureFormat,
        [frame, style]: [&BindGroupLayout; 2],
    ) -> wgpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(frame), Some(style)],
            ..Default::default()
        });
        let blend = (!self.is_solid).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.entries[1]),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(self.entries[0]),
                compilation_options: Default::default(),
                buffers: &[Some(self.corners), Some(InstanceVertex::LAYOUT)],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(self.is_solid),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(self.entries[1]),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// Values of one kind for the shader, one of which is chosen for each draw.
struct Uniforms<V> {
    layout: BindGroupLayout,
    kind: std::marker::PhantomData<V>,
}

impl<V: Pod> Uniforms<V> {
    const SIZE: Option<wgpu::BufferSize> = wgpu::BufferSize::new(size_of::<V>() as u64);

    fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: Self::SIZE,
                },
                count: None,
            }],
        });
        Self { layout, kind: std::marker::PhantomData }
    }

    /// Sends the values, [`SPACING`] bytes apart.
    fn write(&self, chip: &Chip, values: &[V]) -> BindGroup {
        let mut bytes = vec![0; values.len().max(1) * SPACING];
        for (room, value) in bytes.as_chunks_mut::<SPACING>().0.iter_mut().zip(values) {
            room[..size_of::<V>()].copy_from_slice(bytemuck::bytes_of(value));
        }
        let buffer = chip.filled(&bytes, BufferUsages::UNIFORM);
        let resource =
            wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &buffer, offset: 0, size: Self::SIZE });
        let entries = &[wgpu::BindGroupEntry { binding: 0, resource }];
        chip.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout, entries })
    }
}

/// `Frame` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameValues {
    axes: [[f32; 4]; 3],
    half_size: [f32; 2],
    mode: u32,
    lit: u32,
    colours: [[f32; 4]; 4],
}

impl FrameValues {
    /// `corners` are points of the part that enclose everything that is seen.
    fn new(view: &View, corners: &[Vector<f64>]) -> Self {
        let Frame { camera, area } = view.frame;
        let Look { faces, lit, front, back, unknown, held, .. } = &view.look;
        let [right, up, away] = camera.orientation.0;
        let depths = corners.iter().map(|corner| away.dot(*corner));
        let (near, far) =
            depths.fold((f64::INFINITY, f64::NEG_INFINITY), |(near, far), at| (near.min(at), far.max(at)));
        let (near, depth) = if near < far { (near, far - near) } else { (away.dot(camera.centre) - 1.0, 2.0) };
        let axis = |axis: Vector<f64>, scale: f64, middle: f64| {
            let [x, y, z] = (axis * scale).0;
            [x, y, z, middle].map(|value| value as f32)
        };
        let level = |direction: Vector<f64>, size: f64| {
            let scale = camera.scale * 2.0 / size;
            axis(direction, scale, -direction.dot(camera.centre) * scale)
        };
        let [first, last] = DEPTH_RANGE;
        let depth_scale = (last - first) / depth;
        Self {
            axes: [
                level(right, area.width),
                level(up, area.height),
                axis(away, depth_scale, first - near * depth_scale),
            ],
            half_size: [area.width as f32 / 2.0, area.height as f32 / 2.0],
            mode: *faces as u32,
            lit: u32::from(*lit),
            colours: [front, back, unknown, held].map(|[red, green, blue]| [*red, *green, *blue, 1.0]),
        }
    }
}

/// `Style` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StyleValues {
    colour: [f32; 4],
    width: f32,
    lift: f32,
    fade: f32,
    flags: u32,
}

impl From<&StrokeStyle> for StyleValues {
    fn from(style: &StrokeStyle) -> Self {
        Self {
            colour: style.colour.unwrap_or_default(),
            width: style.width,
            lift: style.lift,
            fade: style.fade.unwrap_or(0.0),
            flags: u32::from(style.colour.is_some()) | u32::from(style.rule == StrokeRule::Controls) << 1,
        }
    }
}
