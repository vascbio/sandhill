//! The cell map's dots, drawn by the Mac's graphics card
//! (`docs/design/done/cell-map-plan.md`, 2 and 5.10).
//!
//! Every line of Sandhill that names nsh's GpuView or wgpu is in this file,
//! so a change in nsh touches one place, and a web page drawing with WebGL
//! could take its place.
//!
//! - [`Scene`] holds what the dots are: their positions and palette keys in
//!   drawing order, and the palette. The tab and every renderer made for
//!   its view share it: nsh makes a renderer again each time the view comes
//!   back, and millions of numbers can't go through a prop.
//! - [`CellDots`] draws every cell as one round dot, all in one instanced
//!   draw, on nsh's GPU view thread. Pointing at a legend value or hiding
//!   one changes only the palette, a few hundred bytes.
//! - [`surface`] is the view, with the props that say where the map looks.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use nsh_gpu::{GpuContext, GpuFrame, GpuRenderer, GpuViewExt, wgpu};
use serde_json::{Value, json};

use super::cells::{DIMMED, MapView};
use super::colour::{Colour, UNPICKED};

/// What the dots are, shared by the tab and its renderers.
#[derive(Default)]
pub struct Scene {
    data: Mutex<SceneData>,
    /// A renderer opened the graphics device ([`GpuRenderer::prepare`]).
    prepared: AtomicBool,
    frames: AtomicU64,
    /// When the last frames were drawn, for the check aid's frame rates.
    log: Mutex<VecDeque<Instant>>,
}

#[derive(Default)]
struct SceneData {
    xy: Arc<Vec<[f32; 2]>>,
    keys: Arc<Vec<u32>>,
    palette: Arc<Vec<Colour>>,
    dots: u64,
    colours: u64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Scene {
    pub fn new() -> Arc<Self> {
        Arc::new(Scene::default())
    }

    /// The dots a renderer draws from now on, in words: how many, how many
    /// of them past a scale's low end, how many without a value, and, with
    /// cells picked, how many are dimmed, all before the others.
    #[cfg(test)]
    pub fn given(&self) -> String {
        let d = lock(&self.data);
        let missing = d.palette.len().saturating_sub(1) as u32;
        let dimmed = d.keys.iter().filter(|k| **k & DIMMED != 0).count();
        let first = d.keys.iter().take_while(|k| **k & DIMMED != 0).count();
        assert_eq!(dimmed, first, "a dimmed dot over a picked one");
        let keys: Vec<u32> = d.keys.iter().map(|k| k & !DIMMED).collect();
        let of = |key: &dyn Fn(u32) -> bool| keys.iter().filter(|k| key(**k)).count();
        assert_eq!(d.xy.len(), d.keys.len());
        assert!(keys.iter().all(|k| *k <= missing), "a key past the palette");
        format!(
            "given {} dots, {} past the low end, {} missing{}",
            d.xy.len(),
            of(&|k| k > 0 && k < missing),
            of(&|k| k == missing && missing > 0),
            if dimmed > 0 {
                format!(", {dimmed} dimmed")
            } else {
                String::new()
            }
        )
    }

    /// The dots that show, in their order, for the check aid: where each
    /// is, its colour, and whether it is dimmed.
    pub fn dots(&self) -> Vec<([f32; 2], Colour, bool)> {
        let d = lock(&self.data);
        let of = |key: u32| (d.palette[(key & !DIMMED) as usize], key & DIMMED != 0);
        (d.xy.iter().zip(d.keys.iter()))
            .map(|(at, key)| (*at, of(*key).0, of(*key).1))
            .filter(|(_, colour, _)| colour[3] > 0.0)
            .collect()
    }

    /// The same dots in another order, or dimmed otherwise ([`DIMMED`]).
    pub fn arrange(&self, xy: Vec<[f32; 2]>, keys: Vec<u32>) {
        let mut d = lock(&self.data);
        d.xy = Arc::new(xy);
        d.keys = Arc::new(keys);
        d.dots += 1;
    }

    /// The dots to draw, positions and palette keys in drawing order, and
    /// the palette the keys are for: in one step, so that no frame has new
    /// keys in an old palette.
    pub fn set_dots(&self, xy: Vec<[f32; 2]>, keys: Vec<u32>, palette: Vec<Colour>) {
        let mut d = lock(&self.data);
        d.xy = Arc::new(xy);
        d.keys = Arc::new(keys);
        d.palette = Arc::new(palette);
        d.dots += 1;
        d.colours += 1;
    }

    /// The palette the keys point into (`[r, g, b, a]`, sRGB; a see-through
    /// entry hides its dots).
    pub fn set_palette(&self, palette: Vec<Colour>) {
        let mut d = lock(&self.data);
        d.palette = Arc::new(palette);
        d.colours += 1;
    }

    /// Whether a renderer opened the graphics device.
    pub fn answered(&self) -> bool {
        self.prepared.load(Ordering::Acquire)
    }

    /// How many frames were drawn.
    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Acquire)
    }

    fn drew(&self, at: Instant) {
        self.frames.fetch_add(1, Ordering::AcqRel);
        let mut log = lock(&self.log);
        if log.len() >= 20_000 {
            log.pop_front();
        }
        log.push_back(at);
    }

    /// When the frames since `since` were drawn.
    pub fn drawn_since(&self, since: Instant) -> Vec<Instant> {
        lock(&self.log)
            .iter()
            .copied()
            .filter(|at| *at >= since)
            .collect()
    }
}

/// Where the map looks, as the renderer takes it: the view, the dots' size
/// in points and their opacity, and, for Fit's short move, the view it
/// moves from (`from`) and a number that changes with each move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub view: MapView,
    pub dot: f64,
    pub alpha: f64,
    pub from: Option<(MapView, f64)>,
    pub motion: u64,
}

/// How long Fit's move takes.
pub const MOTION: Duration = Duration::from_millis(200);

impl Look {
    pub fn json(&self) -> Value {
        let v = |m: &MapView| json!({"cx": m.cx, "cy": m.cy, "scale": m.scale});
        json!({
            "view": v(&self.view),
            "dot": self.dot,
            "alpha": self.alpha,
            "from": self.from.map(|(m, dot)| json!({"view": v(&m), "dot": dot})),
            "motion": self.motion,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let view = |v: &Value| -> Option<MapView> {
            let n = |k: &str| v.get(k).and_then(Value::as_f64);
            Some(MapView {
                cx: n("cx")?,
                cy: n("cy")?,
                scale: n("scale")?,
            })
        };
        let n = |k: &str| value.get(k).and_then(Value::as_f64);
        Some(Look {
            view: view(value.get("view")?)?,
            dot: n("dot")?,
            alpha: n("alpha")?,
            from: value
                .get("from")
                .and_then(|f| Some((view(f.get("view")?)?, f.get("dot")?.as_f64()?))),
            motion: value.get("motion").and_then(Value::as_u64).unwrap_or(0),
        })
    }
}

/// A move under way: from where, and since which frame time.
struct Motion {
    from: (MapView, f64),
    started: Option<Duration>,
}

/// Draws a map's cells as round dots, in one draw.
///
/// Its props: `look` ([`Look`] as JSON), `background` (`[r, g, b, a]`) and
/// `generation` (a number that changes with the scene).
pub struct CellDots {
    scene: Arc<Scene>,
    look: Option<Look>,
    motion: Option<Motion>,
    background: wgpu::Color,
    gpu: Option<Gpu>,
}

/// What the renderer keeps on the graphics card.
struct Gpu {
    xy: wgpu::Buffer,
    keys: wgpu::Buffer,
    count: u32,
    palette: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    group_layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipeline: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// The scene's dots and colours last copied over.
    dots: u64,
    colours: u64,
}

/// A square of two triangles a cell, made round in the fragment step; its
/// colour the palette's entry for its key. An entry with no opacity hides
/// its cells (a value hidden in the legend). A key's highest bit
/// ([`DIMMED`]) leaves `UNPICKED` of its colour, the rest is `behind` it.
const SHADER: &str = r"
struct Map {
    centre: vec2f,
    scale: vec2f,
    radius: vec2f,
    feather: f32,
    alpha: f32,
    behind: vec4f,
};
@group(0) @binding(0) var<uniform> map: Map;
@group(0) @binding(1) var<storage, read> palette: array<vec4f>;

struct Dot {
    @builtin(position) position: vec4f,
    @location(0) corner: vec2f,
    @location(1) colour: vec4f,
};

@vertex
fn dot_vertex(
    @builtin(vertex_index) corner_index: u32,
    @location(0) xy: vec2f,
    @location(1) key: u32,
) -> Dot {
    let corner = vec2f(f32(corner_index & 1u) * 2.0 - 1.0, f32(corner_index >> 1u) * 2.0 - 1.0);
    let colour = palette[min(key & 0x7fffffffu, arrayLength(&palette) - 1u)];
    var dot: Dot;
    dot.corner = corner;
    let share = select(1.0, UNPICKED, (key >> 31u) == 1u);
    dot.colour = vec4f(mix(map.behind.rgb, colour.rgb, share), colour.a);
    if (colour.a <= 0.0) {
        // Hidden: every corner at one point outside the frame, so nothing
        // is drawn.
        dot.position = vec4f(2.0, 2.0, 0.0, 1.0);
    } else {
        dot.position = vec4f((xy - map.centre) * map.scale + corner * map.radius, 0.0, 1.0);
    }
    return dot;
}

@fragment
fn dot_fragment(dot: Dot) -> @location(0) vec4f {
    let coverage = clamp((1.0 - length(dot.corner)) / map.feather, 0.0, 1.0);
    let a = coverage * map.alpha * dot.colour.a;
    return vec4f(dot.colour.rgb * a, a);
}
";

/// The uniforms: twelve numbers.
const UNIFORM_BYTES: u64 = 12 * 4;

impl CellDots {
    pub fn new(scene: Arc<Scene>) -> Self {
        CellDots {
            scene,
            look: None,
            motion: None,
            background: wgpu::Color::WHITE,
            gpu: None,
        }
    }

    /// The view and dot size of a frame drawn at `time`: the look set, part
    /// of the way there while Fit moves.
    fn look_at(&mut self, time: Duration) -> Option<(MapView, f64, f64)> {
        let look = self.look?;
        let Some(motion) = self.motion.as_mut() else {
            return Some((look.view, look.dot, look.alpha));
        };
        let started = *motion.started.get_or_insert(time);
        let t = time.saturating_sub(started).as_secs_f64() / MOTION.as_secs_f64();
        if t >= 1.0 {
            self.motion = None;
            return Some((look.view, look.dot, look.alpha));
        }
        // Eased out, no bounce.
        let eased = 1.0 - (1.0 - t).powi(3);
        let (from, dot) = motion.from;
        Some((
            from.toward(look.view, eased),
            dot + (look.dot - dot) * eased,
            look.alpha,
        ))
    }

    /// The uniforms for `view` in a frame `size` points big at `scale`
    /// pixels a point, over the colour `behind`.
    fn uniforms(
        (view, dot, alpha): (MapView, f64, f64),
        size: (f64, f64),
        scale: f64,
        behind: wgpu::Color,
    ) -> Vec<u8> {
        let (w, h) = (size.0.max(1.0), size.1.max(1.0));
        let radius_pixels = (dot * 0.5 * scale).max(0.5);
        let numbers = [
            view.cx,
            view.cy,
            2.0 * view.scale / w,
            2.0 * view.scale / h,
            dot / w,
            dot / h,
            (1.0 / radius_pixels).clamp(0.05, 1.0),
            alpha,
            behind.r,
            behind.g,
            behind.b,
            behind.a,
        ];
        numbers
            .into_iter()
            .flat_map(|n| (n as f32).to_ne_bytes())
            .collect()
    }

    /// The scene's dots and palette copied to the graphics card when they
    /// changed since the last frame.
    fn copy_scene(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let Some(gpu) = self.gpu.as_mut() else { return };
        // Taken under the lock, copied after it is let go.
        let (dots, colours) = {
            let d = lock(&self.scene.data);
            (
                (d.dots != gpu.dots).then(|| (d.xy.clone(), d.keys.clone(), d.dots)),
                (d.colours != gpu.colours).then(|| (d.palette.clone(), d.colours)),
            )
        };
        if let Some((xy, keys, generation)) = dots {
            let n = xy.len().min(keys.len());
            if gpu.xy.size() < (n * 8) as u64 || gpu.keys.size() < (n * 4) as u64 {
                gpu.xy = vertex_buffer(device, "cell positions", n * 8);
                gpu.keys = vertex_buffer(device, "cell keys", n * 4);
            }
            upload(queue, &gpu.xy, &xy[..n], |[x, y]| {
                let mut b = [0; 8];
                b[..4].copy_from_slice(&x.to_ne_bytes());
                b[4..].copy_from_slice(&y.to_ne_bytes());
                b
            });
            upload(queue, &gpu.keys, &keys[..n], u32::to_ne_bytes);
            gpu.count = n as u32;
            gpu.dots = generation;
        }
        if let Some((palette, generation)) = colours {
            let mut bytes: Vec<u8> = palette
                .iter()
                .flat_map(|c| c.iter().flat_map(|v| v.to_ne_bytes()))
                .collect();
            if bytes.is_empty() {
                bytes = vec![0; 16];
            }
            if gpu.palette.size() < bytes.len() as u64 {
                gpu.palette = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cell map palette"),
                    size: (bytes.len() as u64).next_multiple_of(256),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.group = bind_group(device, &gpu.group_layout, &gpu.uniforms, &gpu.palette);
            }
            // The shader clamps a key to the buffer's last entry, so the
            // room past the palette repeats its last colour.
            let last = bytes[bytes.len() - 16..].to_vec();
            while (bytes.len() as u64) < gpu.palette.size() {
                bytes.extend_from_slice(&last);
            }
            queue.write_buffer(&gpu.palette, 0, &bytes);
            gpu.colours = generation;
        }
    }
}

/// `items` written into `buffer`, a megabyte at a time.
fn upload<T: Copy, const K: usize>(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    items: &[T],
    bytes: impl Fn(T) -> [u8; K],
) {
    let per = (1 << 20) / K;
    let mut scratch = Vec::with_capacity(per * K);
    for (i, part) in items.chunks(per).enumerate() {
        scratch.clear();
        for &item in part {
            scratch.extend_from_slice(&bytes(item));
        }
        queue.write_buffer(buffer, (i * per * K) as u64, &scratch);
    }
}

fn vertex_buffer(device: &wgpu::Device, label: &str, bytes: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (bytes.max(16) as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    palette: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cell map view"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: palette.as_entire_binding(),
            },
        ],
    })
}

impl GpuRenderer for CellDots {
    fn prepare(&mut self, cx: &GpuContext<'_>) {
        let device = cx.device();
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cell map view"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cell map palette"),
            size: 256,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cell map view"),
            entries: &[
                buffer(0, wgpu::BufferBindingType::Uniform),
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::VERTEX,
                    ..buffer(1, wgpu::BufferBindingType::Storage { read_only: true })
                },
            ],
        });
        let group = bind_group(device, &group_layout, &uniforms, &palette);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cell dots"),
            bind_group_layouts: &[Some(&group_layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cell dots"),
            source: wgpu::ShaderSource::Wgsl(
                SHADER.replace("UNPICKED", &UNPICKED.to_string()).into(),
            ),
        });
        self.gpu = Some(Gpu {
            xy: vertex_buffer(device, "cell positions", 16),
            keys: vertex_buffer(device, "cell keys", 16),
            count: 0,
            palette,
            uniforms,
            group_layout,
            group,
            module,
            layout,
            pipeline: None,
            dots: u64::MAX,
            colours: u64::MAX,
        });
        self.scene.prepared.store(true, Ordering::Release);
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        match name {
            "look" => {
                let look = value.and_then(Look::from_json);
                // A new move starts only with a new number: the same look
                // sent again (another prop changed) doesn't move it again.
                if let Some(new) = look
                    && self.look.is_none_or(|old| old.motion != new.motion)
                {
                    self.motion = new.from.map(|from| Motion {
                        from,
                        started: None,
                    });
                }
                self.look = look;
            }
            "background" => {
                let c = value
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<_>>());
                if let Some([r, g, b, a]) = c.as_deref().and_then(|c| <[f64; 4]>::try_from(c).ok())
                {
                    self.background = wgpu::Color {
                        r: r * a,
                        g: g * a,
                        b: b * a,
                        a,
                    };
                }
            }
            // `generation`: only asks for a frame; the scene says what changed.
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.motion.is_some()
    }

    fn render(&mut self, frame: &mut GpuFrame<'_>) {
        let size = frame.size();
        let size = (f64::from(size.width.0), f64::from(size.height.0));
        let look = self.look_at(frame.time());
        let device = frame.device().clone();
        let queue = frame.queue().clone();
        self.copy_scene(&device, &queue);
        let format = frame.format();
        let target = frame.target().clone();
        let background = self.background;
        if let Some(gpu) = self.gpu.as_mut() {
            if let Some(look) = look {
                let scale = f64::from(frame.scale());
                let uniforms = CellDots::uniforms(look, size, scale, background);
                queue.write_buffer(&gpu.uniforms, 0, &uniforms);
            }
            if gpu.pipeline.as_ref().is_none_or(|(f, _)| *f != format) {
                gpu.pipeline = Some((format, pipeline(&device, &gpu.module, &gpu.layout, format)));
            }
        }
        {
            let mut pass = frame
                .encoder()
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("cell dots"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(background),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            if let Some(gpu) = self.gpu.as_ref()
                && let Some((_, pipeline)) = gpu.pipeline.as_ref()
                && gpu.count > 0
                && look.is_some()
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &gpu.group, &[]);
                pass.set_vertex_buffer(0, gpu.xy.slice(..));
                pass.set_vertex_buffer(1, gpu.keys.slice(..));
                pass.draw(0..4, 0..gpu.count);
            }
        }
        self.scene.drew(Instant::now());
    }
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cell dots"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("dot_vertex"),
            compilation_options: Default::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 0,
                        shader_location: 0,
                    }],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: 4,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Uint32,
                        offset: 0,
                        shader_location: 1,
                    }],
                }),
            ],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("dot_fragment"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The map's view: the scene's dots, drawn where `look` says on
/// `background`; `generation` asks for a frame when the scene changes.
/// Its events and children are the tab's (`ui.rs`).
pub fn surface(
    scene: Arc<Scene>,
    look: impl Fn() -> Option<Look> + 'static,
    background: impl Fn() -> Colour + 'static,
    generation: impl Fn() -> u64 + 'static,
) -> GpuView {
    gpu_view()
        .renderer(move || CellDots::new(scene.clone()))
        .prop("look", move || look().map_or(Value::Null, |l| l.json()))
        .prop("background", move || json!(background()))
        .prop("generation", move || json!(generation()))
}

/// A graphics device of its own, for drawing off screen (the renderer's
/// test): `Err` says why there is none.
#[cfg(test)]
fn open_device() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::METAL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| format!("no graphics card answered ({e})"))?;
    let name = adapter.get_info().name;
    block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("cell map, off screen"),
        ..Default::default()
    }))
    .map_err(|e| format!("the graphics card {name} opened no device ({e})"))
}

/// Waits for `future` on this thread: wgpu's requests answer at once.
#[cfg(test)]
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A frame of `renderer` drawn off screen at `width` × `height` pixels, one
/// a point, waited for, and its pixels read back (RGBA, row by row).
#[cfg(test)]
fn draw_off_screen(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut CellDots,
    (width, height): (u32, u32),
) -> Vec<u8> {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cell map, off screen"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    let mut events = Vec::new();
    {
        let mut frame = GpuFrame::new(nsh_gpu::GpuFrameParts::new(
            device,
            queue,
            &view,
            wgpu::TextureFormat::Rgba8Unorm,
            (width, height),
            1.0,
            Duration::ZERO,
            &mut encoder,
            &mut events,
        ));
        renderer.render(&mut frame);
    }
    let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cell map pixels"),
        size: u64::from(stride * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .expect("read the cell map's rendered pixels");
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in mapped.chunks(stride as usize).take(height as usize) {
        pixels.extend_from_slice(&row[..(width * 4) as usize]);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few known dots drawn off screen and their pixels read back: each
    /// one's middle has its palette colour, the corners the background, and
    /// a key whose entry is see-through draws nothing. It skips where no
    /// graphics card answers (a check machine without one).
    #[test]
    fn dots_are_drawn_in_their_palette_colours() {
        let (device, queue) = match open_device() {
            Ok(device) => device,
            Err(why) => {
                eprintln!("skipped: the cell map's dots need a graphics card; {why}");
                return;
            }
        };
        let scene = Scene::new();
        scene.set_dots(
            vec![[-1.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.0, 0.0]],
            vec![0, 1, 2, 3],
            vec![
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0, 1.0],
                [0.0, 0.5, 0.0, 1.0],
                // Hidden.
                [0.0, 0.0, 0.0, 0.0],
            ],
        );
        let mut renderer = CellDots::new(scene.clone());
        let look = Look {
            view: MapView {
                cx: 0.0,
                cy: 0.5,
                scale: 20.0,
            },
            dot: 12.0,
            alpha: 1.0,
            from: None,
            motion: 0,
        };
        renderer.set_prop("look", Some(&look.json()));
        renderer.set_prop("background", Some(&json!([1.0, 1.0, 1.0, 1.0])));
        renderer.prepare(&GpuContext::new(&device, &queue));
        assert!(scene.answered());
        let size = (64, 64);
        let pixels = draw_off_screen(&device, &queue, &mut renderer, size);
        let near = |x: u32, y: u32, want: [u8; 4], what: &str| {
            let i = ((y * size.0 + x) * 4) as usize;
            let got = &pixels[i..i + 4];
            assert!(
                got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2),
                "{what} at ({x}, {y}): {got:?}, not {want:?}"
            );
        };
        // The view's middle is the point (0, 0.5), 20 points a unit, y up.
        near(12, 42, [255, 0, 0, 255], "the first dot, red");
        near(52, 42, [0, 0, 255, 255], "the second dot, blue");
        near(32, 22, [0, 128, 0, 255], "the third dot, green");
        near(32, 42, [255, 255, 255, 255], "the hidden dot draws nothing");
        near(1, 1, [255, 255, 255, 255], "the background");
        assert_eq!(scene.frames(), 1);

        // Pointing at a value dims the others: only the palette changes.
        scene.set_palette(vec![
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.5, 0.0, 1.0],
            [0.0, 0.0, 0.0, 0.0],
        ]);
        let pixels = draw_off_screen(&device, &queue, &mut renderer, size);
        let i = ((42 * size.0 + 52) * 4) as usize;
        assert_eq!(
            &pixels[i..i + 4],
            [255, 255, 255, 255],
            "the blue dot hidden"
        );
    }

    /// A pick on the card: however many cells that aren't picked lie on
    /// each other, they stay as faint as one, and a picked one is whole.
    #[test]
    fn cells_that_are_not_picked_stay_faint_however_many_there_are() {
        let (device, queue) = match open_device() {
            Ok(device) => device,
            Err(why) => {
                eprintln!("skipped: the cell map's dots need a graphics card; {why}");
                return;
            }
        };
        let points = super::super::cells::Points::new(
            [vec![[-1.0, 0.0]; 1000], vec![[1.0, 0.0]; 1000]].concat(),
        );
        // One cell among the thousand at the right.
        let picked = sandhill_daemon::cellmap::pick::CellSet::of(2000, |i| i == 1200);
        let (xy, keys) =
            super::super::cells::Dots::new(&points, None).given(&points, Some(&picked));
        let scene = Scene::new();
        scene.set_dots(xy, keys, vec![[1.0, 0.0, 0.0, 1.0]]);
        let mut renderer = CellDots::new(scene);
        let look = Look {
            view: MapView {
                cx: 0.0,
                cy: 0.0,
                scale: 20.0,
            },
            dot: 12.0,
            alpha: 0.4,
            from: None,
            motion: 0,
        };
        renderer.set_prop("look", Some(&look.json()));
        renderer.set_prop("background", Some(&json!([1.0, 1.0, 1.0, 1.0])));
        renderer.prepare(&GpuContext::new(&device, &queue));
        let size = (64, 64);
        let pixels = draw_off_screen(&device, &queue, &mut renderer, size);
        let at = |x: u32| {
            let i = ((32 * size.0 + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let faint = (255.0 * (1.0 - UNPICKED)).round() as u8;
        let [r, g, b] = at(12);
        assert!(r == 255 && g.abs_diff(faint) <= 2 && b == g, "{:?}", at(12));
        // The picked one covers them with its own 40%.
        let [r, g, _] = at(52);
        let over = f64::from(faint) * 0.6;
        assert!(
            r == 255 && (f64::from(g) - over).abs() <= 3.0,
            "{:?}",
            at(52)
        );
    }

    /// A gene's cells, as the map orders and colours them, read back from
    /// the card: each has its value's colour on the scale of the colour
    /// bar, and where two lie on each other the one with more shows.
    #[test]
    fn a_genes_dots_have_the_colours_of_its_bar_with_more_on_top() {
        use super::super::{cells, colour, palette};
        let (device, queue) = match open_device() {
            Ok(device) => device,
            Err(why) => {
                eprintln!("skipped: the cell map's dots need a graphics card; {why}");
                return;
            }
        };
        // Two cells share each place: the one with less comes later in the
        // object, where an unordered map would draw it on top.
        let points = cells::Points::new(vec![
            [-1.0, 0.0],
            [-1.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
        ]);
        let values = cells::Numbers::new(vec![4.0, 0.0, 2.0, f64::NAN, 0.0]);
        let values = cells::Values::Number(values);
        for dark in [false, true] {
            let (xy, keys) = cells::Dots::new(&points, Some(&values)).given(&points, None);
            let scene = Scene::new();
            let hidden = Default::default();
            scene.set_dots(xy, keys, palette(Some(&values), None, &hidden, None, dark));
            let mut renderer = CellDots::new(scene);
            let look = Look {
                view: MapView {
                    cx: 0.0,
                    cy: 0.5,
                    scale: 20.0,
                },
                dot: 12.0,
                alpha: 1.0,
                from: None,
                motion: 0,
            };
            renderer.set_prop("look", Some(&look.json()));
            renderer.set_prop("background", Some(&json!(colour::background(dark))));
            renderer.prepare(&GpuContext::new(&device, &queue));
            let size = (64, 64);
            let pixels = draw_off_screen(&device, &queue, &mut renderer, size);
            let cells::Values::Number(numbers) = &values else {
                unreachable!()
            };
            for (x, y, value) in [(12, 42, 4.0), (52, 42, 2.0), (32, 22, 0.0)] {
                let want = colour::scale_at(numbers.share(value).unwrap(), dark);
                let i = ((y * size.0 + x) * 4) as usize;
                let got = &pixels[i..i + 3];
                assert!(
                    got.iter()
                        .zip(want)
                        .all(|(g, w)| (f32::from(*g) / 255.0 - w).abs() < 0.015),
                    "dark {dark}, the cell with {value}: {got:?}, not {want:?}"
                );
            }
        }
    }

    #[test]
    fn a_look_goes_through_its_prop_and_a_move_starts_once() {
        let scene = Scene::new();
        let mut renderer = CellDots::new(scene);
        let to = MapView {
            cx: 1.0,
            cy: 2.0,
            scale: 30.0,
        };
        let from = MapView {
            cx: 0.0,
            cy: 0.0,
            scale: 10.0,
        };
        let look = Look {
            view: to,
            dot: 4.0,
            alpha: 0.9,
            from: Some((from, 2.0)),
            motion: 1,
        };
        assert_eq!(Look::from_json(&look.json()), Some(look));
        renderer.set_prop("look", Some(&look.json()));
        assert!(renderer.animating());
        let (start, ..) = renderer.look_at(Duration::from_millis(1000)).unwrap();
        assert_eq!(start, from);
        let (mid, ..) = renderer.look_at(Duration::from_millis(1100)).unwrap();
        assert!(mid.scale > from.scale && mid.scale < to.scale);
        let (end, ..) = renderer.look_at(Duration::from_millis(1300)).unwrap();
        assert_eq!(end, to);
        assert!(!renderer.animating());
        // The same look sent again doesn't move it again.
        renderer.set_prop("look", Some(&look.json()));
        assert!(!renderer.animating());
    }
}
