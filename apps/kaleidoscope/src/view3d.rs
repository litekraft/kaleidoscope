//! The job's 3D view: each cabinet as a box, drawn into the view's own texture, which egui shows as an image (see `docs/decisions.md`, how the MVP 3D view looks and moves).

use std::collections::BTreeMap;
use std::task::{Context, Poll, Waker};

use bytemuck::{Pod, Zeroable};
use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{Color32, Frame, Rect, TextureId, Ui, Vec2, pos2};
use eframe::egui_wgpu::{self, RenderState};
use eframe::wgpu::{self, util::DeviceExt as _};
use glam::{Mat4, Vec3};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::Cabinet;

use crate::theme::SPACE_4;

/// One box, in inches: x along the wall, y up from the floor, z out from the wall.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Instance {
    min: [f32; 3],
    size: [f32; 3],
    face: [f32; 4],
    edge: [f32; 4],
}

/// What the view draws for a job's cabinets in a viewport of `aspect`.
struct Scene {
    view_proj: Mat4,
    boxes: Vec<Instance>,
}

impl Scene {
    /// Cabinets stand along the wall in ID order, which UUIDv7 IDs make their creation order.
    fn new(cabinets: &BTreeMap<EntityId, Cabinet>, aspect: f32) -> Self {
        let mut x = Length::ZERO;
        let boxes: Vec<Instance> = cabinets
            .values()
            .map(|cabinet| {
                let size = cabinet.spec.size;
                let min = [inches(x), 0.0, 0.0];
                x = Length::from_nm(x.nm().saturating_add(size.width.nm()));
                Instance {
                    min,
                    size: [size.width, size.height, size.depth].map(inches),
                    face: BIRCH,
                    edge: shade(BIRCH),
                }
            })
            .collect();
        let corners: Vec<Vec3> = boxes.iter().flat_map(Instance::corners).collect();
        Scene {
            view_proj: home_view(&corners, aspect),
            boxes,
        }
    }
}

impl Instance {
    fn corners(&self) -> [Vec3; 8] {
        let (min, size) = (Vec3::from(self.min), Vec3::from(self.size));
        std::array::from_fn(|i| min + size * unit_corner(i))
    }
}

/// Corner `i` of the unit cube, from 0 at the origin to 7 opposite it.
fn unit_corner(i: usize) -> Vec3 {
    Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32)
}

const LENS: f32 = 30.0_f32.to_radians();
/// The home view, which the view opens on, looks from this far right of straight on and this far up.
const HOME_RIGHT: f32 = 28.0_f32.to_radians();
const HOME_UP: f32 = 16.0_f32.to_radians();
/// How much larger than the cabinets the frame is.
const FRAME_PAD: f32 = 1.08;
/// The least distance from the eye to any point, in inches, so the near plane never reaches zero.
const MIN_DEPTH: f32 = 1.0;

/// Looks at the middle of `points` from the home direction, as close as fits every point in a viewport of `aspect`.
fn home_view(points: &[Vec3], aspect: f32) -> Mat4 {
    let (right_sin, right_cos) = HOME_RIGHT.sin_cos();
    let (up_sin, up_cos) = HOME_UP.sin_cos();
    let back = Vec3::new(up_cos * right_sin, up_sin, up_cos * right_cos);
    let right = Vec3::new(right_cos, 0.0, -right_sin);
    let up = back.cross(right);
    let target = points
        .iter()
        .map(|&p| (p, p))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .map_or(Vec3::ZERO, |(min, max)| (min + max) / 2.0);
    let half_lens = (LENS / 2.0).tan();
    let points = points.iter().map(|&p| p - target);
    // A point `toward` the camera from the target sits that much nearer the eye, so it needs that much more room.
    let distance = points.clone().fold(MIN_DEPTH, |distance, c| {
        let reach = c.dot(up).abs().max(c.dot(right).abs() / aspect);
        let toward = c.dot(back);
        distance.max(toward + (FRAME_PAD * reach / half_lens).max(MIN_DEPTH))
    });
    let (nearest, farthest) = points
        .map(|c| distance - c.dot(back))
        .fold((distance, distance), |(n, f), d| (n.min(d), f.max(d)));
    let eye = target + back * distance;
    glam::camera::rh::proj::directx::perspective(LENS, aspect, nearest / 2.0, farthest * 2.0)
        * glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y)
}

const BIRCH: [f32; 4] = [0.86, 0.76, 0.6, 1.0];
const EDGE_SHADE: f32 = 0.6;

/// The darker shade of `colour` that its box's edges are drawn in.
fn shade([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [r * EDGE_SHADE, g * EDGE_SHADE, b * EDGE_SHADE, a]
}

/// Lengths reach the GPU as single-precision inches; at kitchen scale that is far finer than a pixel.
fn inches(length: Length) -> f32 {
    length.as_inches_f64() as f32
}

/// The view's texture is in the one format egui shows from wgpu. It holds colours as the shader writes them, and the multisample resolve leaves edge pixels with premultiplied alpha, as egui blends them.
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

#[derive(Default)]
pub struct View3d {
    /// Why the view can't draw, once it fails. The view shows it in its place from then on.
    error: Option<String>,
}

impl View3d {
    /// Fills the space left in `ui`, or shows why it can't.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        render_state: Option<&RenderState>,
        cabinets: &BTreeMap<EntityId, Cabinet>,
    ) {
        // On whole pixels, so each pixel of the texture lands on one pixel of the screen.
        let rect = ui
            .available_rect_before_wrap()
            .round_to_pixels(ui.pixels_per_point());
        if self.error.is_none() && rect.width() >= 1.0 && rect.height() >= 1.0 {
            let scene = Scene::new(cabinets, rect.aspect_ratio());
            let pixels = (rect.size() * ui.pixels_per_point())
                .round()
                .max(Vec2::splat(1.0));
            let drawn = render_state
                .ok_or_else(|| "the window has no wgpu renderer".to_owned())
                .and_then(|render_state| {
                    draw(render_state, &scene, [pixels.x as u32, pixels.y as u32])
                });
            match drawn {
                Ok(texture) => {
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(texture, rect, uv, Color32::WHITE);
                }
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(error) = &self.error {
            Frame::NONE.inner_margin(SPACE_4).show(ui, |ui| {
                let message = format!("The 3D view could not draw: {error}");
                ui.colored_label(ui.visuals().error_fg_color, message);
            });
        }
    }
}

/// Draws `scene` into the view's texture at `size` physical pixels and returns the texture for egui to show.
fn draw(render_state: &RenderState, scene: &Scene, size: [u32; 2]) -> Result<TextureId, String> {
    let device = &render_state.device;
    let mut renderer = render_state.renderer.write();
    // One `Gpu` per window, kept in egui's callback resources so every job view shares it. It leaves the map while it draws, since drawing also registers its texture with the renderer.
    let mut gpu = match renderer.callback_resources.remove::<Gpu>() {
        Some(gpu) => gpu,
        None => captured(device, || Gpu::new(device))?,
    };
    let drawn = captured(device, || {
        gpu.draw(device, &render_state.queue, &mut renderer, scene, size)
    });
    renderer.callback_resources.insert(gpu);
    drawn
}

/// Runs `f`, returning every GPU error it causes instead of handing them to wgpu, which panics on errors nobody captures.
fn captured<T>(device: &wgpu::Device, f: impl FnOnce() -> T) -> Result<T, String> {
    let scopes = [
        wgpu::ErrorFilter::Validation,
        wgpu::ErrorFilter::OutOfMemory,
        wgpu::ErrorFilter::Internal,
    ]
    .map(|filter| device.push_error_scope(filter));
    let value = f();
    // Native wgpu settles a scope as it pops, so one poll answers without an async runtime. Scopes pop in reverse.
    let errors: Vec<String> = scopes
        .into_iter()
        .rev()
        .filter_map(|scope| {
            let mut popped = std::pin::pin!(scope.pop());
            match popped
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Ready(error) => error.map(|e| e.to_string()),
                Poll::Pending => Some("the GPU did not answer".to_owned()),
            }
        })
        .collect();
    if errors.is_empty() {
        Ok(value)
    } else {
        Err(errors.join("\n"))
    }
}

/// Matches `Uniforms` in the shader, padded to its 16-byte alignment.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [f32; 16],
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FaceVertex {
    position: [f32; 3],
    normal: [f32; 3],
}

/// A corner of the quad that draws the unit cube's edge from `a` to `b`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EdgeVertex {
    a: [f32; 3],
    b: [f32; 3],
    along: f32,
    side: f32,
}

/// The unit cube's faces, each wound counter-clockwise seen from outside.
fn cube_faces() -> (Vec<FaceVertex>, Vec<u16>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for normal in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let centre = Vec3::splat(0.5) + normal * 0.5;
        let first = vertices.len() as u16;
        for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            vertices.push(FaceVertex {
                position: (centre + u * a + v * b).into(),
                normal: normal.into(),
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    (vertices, indices)
}

/// Two triangles for each of the unit cube's 12 edges, widened to a pixel by the shader.
fn cube_edges() -> Vec<EdgeVertex> {
    let mut vertices = Vec::new();
    for a in 0..8 {
        for axis in [1, 2, 4] {
            if a & axis != 0 {
                continue;
            }
            for (along, side) in [
                (0.0, -1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (0.0, -1.0),
                (1.0, 1.0),
                (0.0, 1.0),
            ] {
                vertices.push(EdgeVertex {
                    a: unit_corner(a).into(),
                    b: unit_corner(a | axis).into(),
                    along,
                    side,
                });
            }
        }
    }
    vertices
}

/// The view's pipelines, buffers and texture.
struct Gpu {
    faces: wgpu::RenderPipeline,
    edges: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
    face_vertices: wgpu::Buffer,
    face_indices: wgpu::Buffer,
    face_index_count: u32,
    edge_vertices: wgpu::Buffer,
    edge_vertex_count: u32,
    instances: wgpu::Buffer,
    /// Made at the view's size on first draw, and again whenever the size changes.
    target: Option<Target>,
}

/// What the view draws into, `size` physical pixels: multisampled colour and depth, resolved into the texture egui shows.
struct Target {
    size: [u32; 2],
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::TextureView,
    texture: TextureId,
}

impl Target {
    /// Registers the resolved texture with egui as `texture`, or as a new texture when `None`.
    fn new(
        device: &wgpu::Device,
        renderer: &mut egui_wgpu::Renderer,
        size: [u32; 2],
        texture: Option<TextureId>,
    ) -> Self {
        let view = |label, format, sample_count, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let resolved = view(
            "view3d",
            COLOUR,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let filter = wgpu::FilterMode::Linear;
        let texture = match texture {
            Some(id) => {
                renderer.update_egui_texture_from_wgpu_texture(device, &resolved, filter, id);
                id
            }
            None => renderer.register_native_texture(device, &resolved, filter),
        };
        Target {
            size,
            colour: view(
                "view3d samples",
                COLOUR,
                SAMPLES,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
            depth: view(
                "view3d depth",
                DEPTH,
                SAMPLES,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
            resolved,
            texture,
        }
    }
}

impl Gpu {
    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view3d"),
            source: wgpu::ShaderSource::Wgsl(include_str!("view3d.wgsl").into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view3d uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view3d"),
            layout: &bind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let instance_attributes = wgpu::vertex_attr_array![
            2 => Float32x3, 3 => Float32x3, 4 => Float32x4, 5 => Float32x4
        ];
        let face_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let edge_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 6 => Float32, 7 => Float32
        ];
        let pipeline = |label: &str,
                        entry: (&str, &str),
                        vertex: wgpu::VertexBufferLayout,
                        cull_mode: Option<wgpu::Face>,
                        bias: wgpu::DepthBiasState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(entry.0),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[
                        Some(vertex),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Instance>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &instance_attributes,
                        }),
                    ],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry.1),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(COLOUR.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // Faces sit a little deeper than their edges, so every edge wins the depth test against its own faces. Depth bias works only on triangles, and a zero clamp keeps it working on GLES.
        let faces = pipeline(
            "view3d faces",
            ("vs_face", "fs_face"),
            wgpu::VertexBufferLayout {
                array_stride: size_of::<FaceVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &face_attributes,
            },
            Some(wgpu::Face::Back),
            wgpu::DepthBiasState {
                constant: 4,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        );
        let edges = pipeline(
            "view3d edges",
            ("vs_edge", "fs_edge"),
            wgpu::VertexBufferLayout {
                array_stride: size_of::<EdgeVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &edge_attributes,
            },
            None,
            wgpu::DepthBiasState::default(),
        );
        let (face_vertices, face_indices) = cube_faces();
        let edge_vertices = cube_edges();
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Gpu {
            faces,
            edges,
            uniforms,
            bind,
            face_vertices: buffer(
                "view3d face vertices",
                bytemuck::cast_slice(&face_vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            face_indices: buffer(
                "view3d face indices",
                bytemuck::cast_slice(&face_indices),
                wgpu::BufferUsages::INDEX,
            ),
            face_index_count: face_indices.len() as u32,
            edge_vertices: buffer(
                "view3d edge vertices",
                bytemuck::cast_slice(&edge_vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            edge_vertex_count: edge_vertices.len() as u32,
            instances: instance_buffer(device, INSTANCE_BUFFER_START),
            target: None,
        }
    }

    /// Draws `scene` into the view's texture, made anew whenever `size` changes, and returns the texture.
    fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &mut egui_wgpu::Renderer,
        scene: &Scene,
        size: [u32; 2],
    ) -> TextureId {
        let target = match self.target.take() {
            Some(target) if target.size == size => target,
            old => Target::new(device, renderer, size, old.map(|t| t.texture)),
        };
        let uniforms = Uniforms {
            view_proj: scene.view_proj.to_cols_array(),
            viewport: size.map(|s| s as f32),
            _pad: [0.0; 2],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let boxes: &[u8] = bytemuck::cast_slice(&scene.boxes);
        let needed = boxes.len() as u64;
        if needed > self.instances.size() {
            self.instances = instance_buffer(device, needed.next_power_of_two());
        }
        if !boxes.is_empty() {
            queue.write_buffer(&self.instances, 0, boxes);
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("view3d"),
        });
        {
            // Only the resolved texture outlives the pass.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("view3d"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.colour,
                    depth_slice: None,
                    resolve_target: Some(&target.resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let count = scene.boxes.len() as u32;
            if count > 0 {
                pass.set_bind_group(0, &self.bind, &[]);
                pass.set_vertex_buffer(1, self.instances.slice(..));
                pass.set_pipeline(&self.faces);
                pass.set_vertex_buffer(0, self.face_vertices.slice(..));
                pass.set_index_buffer(self.face_indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..self.face_index_count, 0, 0..count);
                pass.set_pipeline(&self.edges);
                pass.set_vertex_buffer(0, self.edge_vertices.slice(..));
                pass.draw(0..self.edge_vertex_count, 0..count);
            }
        }
        queue.submit([encoder.finish()]);
        let texture = target.texture;
        self.target = Some(target);
        texture
    }
}

/// Room for a small kitchen's boxes; the buffer doubles past it.
const INSTANCE_BUFFER_START: u64 = 64 * size_of::<Instance>() as u64;

fn instance_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("view3d instances"),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use kaleidoscope_doc::EntityId;
    use kaleidoscope_library::cabinet_templates;
    use uuid::Uuid;

    use super::*;

    fn cabinet(width: f64, height: f64, depth: f64) -> Cabinet {
        let mut cabinet = Cabinet::from_template(cabinet_templates().unwrap().first().unwrap());
        cabinet.spec.size.width = Length::from_inches_f64(width).unwrap();
        cabinet.spec.size.height = Length::from_inches_f64(height).unwrap();
        cabinet.spec.size.depth = Length::from_inches_f64(depth).unwrap();
        cabinet
    }

    /// Cabinets keyed by IDs that sort in `order`, as UUIDv7 IDs sort in creation order.
    fn job(cabinets: &[(u128, Cabinet)]) -> BTreeMap<EntityId, Cabinet> {
        cabinets
            .iter()
            .map(|(order, cabinet)| {
                (
                    EntityId::from_uuid(Uuid::from_u128(*order)),
                    cabinet.clone(),
                )
            })
            .collect()
    }

    #[test]
    fn cabinets_stand_side_by_side_in_creation_order() {
        let cabinets = job(&[
            (3, cabinet(36.0, 84.0, 24.0)),
            (1, cabinet(18.0, 34.5, 24.0)),
            (2, cabinet(30.0, 30.0, 12.0)),
        ]);
        let placed: Vec<_> = Scene::new(&cabinets, 1.6)
            .boxes
            .iter()
            .map(|b| (b.min, b.size))
            .collect();
        assert_eq!(
            placed,
            [
                ([0.0, 0.0, 0.0], [18.0, 34.5, 24.0]),
                ([18.0, 0.0, 0.0], [30.0, 30.0, 12.0]),
                ([48.0, 0.0, 0.0], [36.0, 84.0, 24.0]),
            ]
        );
    }

    #[test]
    fn edges_are_a_darker_shade_of_their_box() {
        let scene = Scene::new(&job(&[(1, cabinet(24.0, 34.5, 24.0))]), 1.6);
        let [Instance { face, edge, .. }] = scene.boxes[..] else {
            panic!("one box per cabinet");
        };
        let shade = edge[0] / face[0];
        assert!(shade < 0.9, "edge {edge:?} on face {face:?}");
        for c in 1..3 {
            assert!(
                (edge[c] / face[c] - shade).abs() < 1e-6,
                "the same hue: edge {edge:?} on face {face:?}"
            );
        }
        assert_eq!(edge[3], face[3]);
    }

    /// The direction the view looks through the point `(x, y)` of the viewport, from -1 to 1 across it.
    fn ray(scene: &Scene, x: f32, y: f32) -> Vec3 {
        let inverse = scene.view_proj.inverse();
        let near = inverse.project_point3(Vec3::new(x, y, 0.0));
        let far = inverse.project_point3(Vec3::new(x, y, 1.0));
        (far - near).normalize()
    }

    #[test]
    fn the_home_view_looks_through_a_30_degree_lens_from_28_degrees_right_and_16_up() {
        let cabinets = job(&[
            (1, cabinet(18.0, 34.5, 24.0)),
            (2, cabinet(36.0, 84.0, 24.0)),
        ]);
        let scene = Scene::new(&cabinets, 1.6);
        let look = ray(&scene, 0.0, 0.0);
        let right = (-look.x).atan2(-look.z).to_degrees();
        let up = (-look.y).asin().to_degrees();
        let lens = ray(&scene, 0.0, 1.0)
            .angle_between(ray(&scene, 0.0, -1.0))
            .to_degrees();
        assert!((right - 28.0).abs() < 0.01, "{right}° right");
        assert!((up - 16.0).abs() < 0.01, "{up}° up");
        assert!((lens - 30.0).abs() < 0.01, "{lens}° lens");
    }

    #[test]
    fn the_home_view_fits_every_box_snugly_in_frame() {
        let base = cabinet(24.0, 34.5, 24.0);
        let tall = cabinet(30.0, 96.0, 24.0);
        let wall = cabinet(36.0, 30.0, 12.0);
        for count in [1, 3, 12] {
            let cabinets: Vec<_> = (1..)
                .zip([&base, &tall, &wall].into_iter().cycle().cloned())
                .take(count)
                .collect();
            let cabinets = job(&cabinets);
            for aspect in [0.5, 1.6, 3.0] {
                let scene = Scene::new(&cabinets, aspect);
                let mut reach = 0.0_f32;
                for b in &scene.boxes {
                    for i in 0..8 {
                        let corner = Vec3::from(b.min)
                            + Vec3::from(b.size)
                                * Vec3::new(
                                    (i & 1) as f32,
                                    (i >> 1 & 1) as f32,
                                    (i >> 2 & 1) as f32,
                                );
                        let p = scene.view_proj.project_point3(corner);
                        assert!(
                            p.x.abs() <= 1.0 && p.y.abs() <= 1.0 && (0.0..=1.0).contains(&p.z),
                            "{count} cabinets at aspect {aspect}: corner {corner} lands at {p}"
                        );
                        reach = reach.max(p.x.abs()).max(p.y.abs());
                    }
                }
                assert!(
                    reach > 0.9,
                    "{count} cabinets at aspect {aspect} fill only {reach} of the frame"
                );
            }
        }
    }

    #[test]
    fn a_job_with_no_cabinets_draws_nothing_through_a_sound_view() {
        let scene = Scene::new(&BTreeMap::new(), 1.6);
        assert_eq!(scene.boxes, []);
        assert!(scene.view_proj.is_finite(), "{}", scene.view_proj);
        assert!(scene.view_proj.determinant() != 0.0, "{}", scene.view_proj);
    }
}
