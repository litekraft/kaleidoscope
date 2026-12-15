//! Draws the viewport scene into a texture registered with egui.

use std::task::{Context, Poll, Waker};

use bytemuck::{Pod, Zeroable};
use eframe::egui::{Color32, TextureId};
use eframe::egui_wgpu::{self, RenderState};
use eframe::wgpu::{self, util::DeviceExt as _};
use glam::{Mat4, Vec3};
use kaleidoscope_model::Bounds;

use super::{Instance, Scene, inches, rgba, unit_corner};

/// The view's texture is in the one format egui shows from wgpu. It holds colours as the shader writes them, and the multisample resolve leaves edge pixels with premultiplied alpha, as egui blends them.
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

/// Draws `scene` into the view's texture at `size` physical pixels and returns the texture for egui to show.
pub(super) fn draw(
    render_state: &RenderState,
    scene: &Scene,
    size: [u32; 2],
) -> Result<TextureId, String> {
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

fn cube_edge_corners() -> impl Iterator<Item = (usize, usize)> {
    (0..8).flat_map(|a| {
        [1, 2, 4]
            .into_iter()
            .filter(move |&axis| a & axis == 0)
            .map(move |axis| (a, a | axis))
    })
}

/// Two triangles widen an edge to a quad, with one vertex per `(along, side)` pair.
fn edge_quad(a: Vec3, b: Vec3, width: f32) -> [EdgeVertex; 6] {
    [
        (0.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (0.0, 1.0),
    ]
    .map(|(along, side)| EdgeVertex {
        a: a.into(),
        b: b.into(),
        along,
        side: side * width,
    })
}

fn cube_edges() -> Vec<EdgeVertex> {
    cube_edge_corners()
        .flat_map(|(a, b)| edge_quad(unit_corner(a), unit_corner(b), 1.0))
        .collect()
}

pub(super) struct Outline {
    instance: Instance,
    vertices: Vec<EdgeVertex>,
}

impl Outline {
    pub(super) fn new(
        bounds: &Bounds,
        eye: Vec3,
        view_proj: Mat4,
        colour: Color32,
        scale: f32,
    ) -> Option<Self> {
        let min = Vec3::from(bounds.min.map(inches));
        let size = Vec3::from(bounds.size.map(inches));
        if size.min_element() <= 0.0 {
            return None;
        }
        let low = eye.cmplt(min).bitmask();
        let high = eye.cmpgt(min + size).bitmask();
        let vertices: Vec<_> = cube_edge_corners()
            .filter_map(|(a, b)| {
                // Only an edge between one front-facing and one back-facing face is on the silhouette.
                let fixed = !(a ^ b) as u32;
                let visible = (low & !(a as u32)) | (high & a as u32);
                if (visible & fixed).count_ones() != 1 {
                    return None;
                }
                let (a, b) = (unit_corner(a), unit_corner(b));
                // Clip to the near plane before the edge shader divides by w to widen the line.
                // The render pass clips the remaining planes and depth-tests against the scene.
                let depth = |p: Vec3| (view_proj * (min + size * p).extend(1.0)).z;
                let (za, zb) = (depth(a), depth(b));
                let (a, b) = match (za < 0.0, zb < 0.0) {
                    (true, true) => return None,
                    (true, false) => (a.lerp(b, za / (za - zb)), b),
                    (false, true) => (a, b.lerp(a, zb / (zb - za))),
                    (false, false) => (a, b),
                };
                Some(edge_quad(a, b, 2.5 * scale))
            })
            .flatten()
            .collect();
        (!vertices.is_empty()).then(|| Self {
            instance: Instance {
                min: min.into(),
                size: size.into(),
                face: [0.0; 4],
                edge: rgba(colour),
            },
            vertices,
        })
    }
}

/// The view's pipelines, buffers and texture.
struct Gpu {
    faces: wgpu::RenderPipeline,
    countertop_faces: wgpu::RenderPipeline,
    see_through_faces: wgpu::RenderPipeline,
    edges: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
    face_vertices: wgpu::Buffer,
    face_indices: wgpu::Buffer,
    face_index_count: u32,
    edge_vertices: wgpu::Buffer,
    edge_vertex_count: u32,
    outline_vertices: wgpu::Buffer,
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
                        bias: wgpu::DepthBiasState,
                        depth_write: bool| {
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
                    depth_write_enabled: Some(depth_write),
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOUR,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // Faces sit a little deeper than their edges, so every edge wins the depth test against its own faces. Depth bias works only on triangles, and a zero clamp keeps it working on GLES.
        let face_pipeline = |name, bias, write| {
            pipeline(
                name,
                ("vs_face", "fs_face"),
                wgpu::VertexBufferLayout {
                    array_stride: size_of::<FaceVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &face_attributes,
                },
                Some(wgpu::Face::Back),
                bias,
                write,
            )
        };
        let faces = face_pipeline(
            "view3d faces",
            wgpu::DepthBiasState {
                constant: 4,
                slope_scale: 2.0,
                clamp: 0.0,
            },
            true,
        );
        // Slope bias would expose the internal vertical face where two depths meet.
        let countertop_faces =
            face_pipeline("view3d countertops", wgpu::DepthBiasState::default(), true);
        let see_through_faces = face_pipeline(
            "view3d see-through faces",
            wgpu::DepthBiasState::default(),
            false,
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
            true,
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
            countertop_faces,
            see_through_faces,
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
            outline_vertices: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("view3d outline vertices"),
                size: (edge_vertices.len() * size_of::<EdgeVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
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
        let room: &[u8] = bytemuck::cast_slice(&scene.room);
        let shadows: &[u8] = bytemuck::cast_slice(&scene.shadows);
        let parts: &[u8] = bytemuck::cast_slice(&scene.parts);
        let tops: &[u8] = bytemuck::cast_slice(&scene.countertops);
        let tops_offset = (room.len() + shadows.len()) as u64;
        let parts_offset = tops_offset + tops.len() as u64;
        let outline_offset = parts_offset + parts.len() as u64;
        let needed = outline_offset
            + scene
                .outline
                .as_ref()
                .map_or(0, |_| size_of::<Instance>() as u64);
        if needed > self.instances.size() {
            self.instances = instance_buffer(device, needed.next_power_of_two());
        }
        queue.write_buffer(&self.instances, 0, room);
        if !shadows.is_empty() {
            queue.write_buffer(&self.instances, room.len() as u64, shadows);
        }
        if !tops.is_empty() {
            queue.write_buffer(&self.instances, tops_offset, tops);
        }
        if !parts.is_empty() {
            queue.write_buffer(&self.instances, parts_offset, parts);
        }
        if let Some(outline) = &scene.outline {
            queue.write_buffer(
                &self.instances,
                outline_offset,
                bytemuck::bytes_of(&outline.instance),
            );
            queue.write_buffer(
                &self.outline_vertices,
                0,
                bytemuck::cast_slice(&outline.vertices),
            );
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
            // Room, shadows and continuous countertop surfaces have no box outlines.
            let first_top = (scene.room.len() + scene.shadows.len()) as u32;
            let first_part = first_top + scene.countertops.len() as u32;
            let opaque_parts = scene
                .parts
                .iter()
                .take_while(|part| part.face[3] >= 1.0)
                .count() as u32;
            let first_transparent = first_part + opaque_parts;
            let count = first_part + scene.parts.len() as u32;
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_pipeline(&self.faces);
            pass.set_vertex_buffer(0, self.face_vertices.slice(..));
            pass.set_index_buffer(self.face_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..self.face_index_count, 0, 0..first_top);
            if first_top < first_part {
                pass.set_pipeline(&self.countertop_faces);
                pass.draw_indexed(0..self.face_index_count, 0, first_top..first_part);
                pass.set_pipeline(&self.faces);
            }
            pass.draw_indexed(0..self.face_index_count, 0, first_part..first_transparent);
            pass.set_pipeline(&self.edges);
            pass.set_vertex_buffer(0, self.edge_vertices.slice(..));
            pass.draw(0..self.edge_vertex_count, first_part..first_transparent);
            if first_transparent < count {
                pass.set_pipeline(&self.see_through_faces);
                pass.set_vertex_buffer(0, self.face_vertices.slice(..));
                pass.set_index_buffer(self.face_indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..self.face_index_count, 0, first_transparent..count);
            }
            if let Some(outline) = &scene.outline {
                pass.set_pipeline(&self.edges);
                pass.set_vertex_buffer(0, self.outline_vertices.slice(..));
                pass.draw(0..outline.vertices.len() as u32, count..count + 1);
            }
        }
        queue.submit([encoder.finish()]);
        let texture = target.texture;
        self.target = Some(target);
        texture
    }
}

/// Room for a small kitchen's parts; the buffer doubles past it.
const INSTANCE_BUFFER_START: u64 = 256 * size_of::<Instance>() as u64;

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
    use kaleidoscope_core::Length;

    use super::*;

    #[test]
    fn the_outline_uses_only_silhouette_edges_and_clips_at_the_near_plane() {
        let bounds = Bounds {
            min: [Length::ZERO; 3],
            size: [Length::from_inches_f64(1.0).unwrap(); 3],
        };
        let edges = |eye, view_proj| {
            Outline::new(&bounds, eye, view_proj, Color32::WHITE, 1.0)
                .unwrap()
                .vertices
                .iter()
                .step_by(6)
                .map(|edge| (edge.a, edge.b))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            edges(Vec3::new(0.5, 0.5, 3.0), Mat4::IDENTITY),
            [
                ([0., 0., 1.], [1., 0., 1.]),
                ([0., 0., 1.], [0., 1., 1.]),
                ([1., 0., 1.], [1., 1., 1.]),
                ([0., 1., 1.], [1., 1., 1.])
            ],
        );
        let angled = edges(Vec3::splat(3.0), Mat4::IDENTITY);
        assert_eq!(angled.len(), 6);
        assert!(angled.iter().all(|(a, b)| *a != [0.; 3] && *b != [1.; 3]));
        let clipped = edges(
            Vec3::splat(3.0),
            Mat4::from_translation(Vec3::new(0., 0., -0.5)),
        );
        assert_eq!(clipped.len(), 4);
        assert!(clipped.iter().all(|(a, b)| a[2] >= 0.5 && b[2] == 1.0));
    }
}
