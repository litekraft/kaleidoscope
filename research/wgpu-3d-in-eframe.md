# Drawing 3D with wgpu inside eframe 0.37

Research for [#18](https://github.com/litekraft/kaleidoscope/issues/18): how the kitchen 3D view (a few hundred boxes with edge lines and an orbit camera) draws inside an egui panel. Versions are the ones `Cargo.lock` resolves: eframe, egui and egui-wgpu 0.37.0 on wgpu 30.0.1. Every source link points at those exact tags; the GitHub files at the tags are byte-identical to the crates in the cargo registry.

## Answer

- Draw with an egui-wgpu **paint callback**: implement `egui_wgpu::CallbackTrait` and add it to the panel's painter with `egui_wgpu::Callback::new_paint_callback(rect, …)`. Its draw calls go straight into egui's own render pass. This is the route egui documents and demos (`custom3d_wgpu`), and the one with the least code: egui-wgpu owns the depth and MSAA textures and resizes them with the window.
- Turn on the window depth buffer and multisampling in `eframe::NativeOptions` (`depth_buffer: 32`, `multisampling: 4`). The 3D pipelines must declare exactly the same depth format (`Depth32Float`), sample count (4) and colour format (`RenderState::target_format`).
- Draw every part as an instanced unit cube: one `TriangleList` draw for the faces, with a depth bias that pushes them back, and one `LineList` draw for each box's 12 edges.
- Pick on the CPU: unproject the cursor into a ray and test it against the part boxes.
- Crates: add `glam` (new, no required dependencies, about 0.5 to 0.7 s to build) and `bytemuck` as a direct dependency (already compiled into the tree). wgpu and egui-wgpu come through `eframe`'s re-exports, with no feature changes.
- The offscreen-texture route is the upgrade path for when the 3D view needs MSAA without paying for it across the whole window, render-on-change caching, or pixel readback (screenshots, a GPU id buffer). The scene drawing code takes a `wgpu::RenderPass` and carries over unchanged.

## What the app already pulls in

- `apps/kaleidoscope/Cargo.toml` depends on `eframe = "0.37"` with default features. eframe's defaults include `wgpu` and not `glow` ([eframe Cargo.toml][eframe-features]), so the native renderer is wgpu ([`Renderer::default`][epi-renderer]). `egui_glow` sits in `Cargo.lock` only as an optional dependency; `cargo tree -p kaleidoscope -i egui_glow` prints nothing.
- egui-wgpu's `default` feature turns on wgpu's defaults: the `wgsl` shader front end and the Metal, Vulkan, DX12 and GLES backends.
- eframe re-exports `egui_wgpu` and `egui_wgpu::wgpu` ([eframe lib.rs][eframe-reexports]), so the app reaches wgpu as `eframe::wgpu` on exactly the version egui-wgpu uses, with no direct dependency.
- `bytemuck` 1.25.2 with `derive` is in the tree through egui, epaint and egui-wgpu, but not a direct dependency of the app.
- `pollster` 1.0.1 is in the tree through eframe.
- No GPU-style 3D math crate is in the tree: no `glam`, `nalgebra`, `cgmath` or `mint`. `emath` has 2D types only. `euclid` 0.22 is in the tree (through epaint's `vello_cpu`), and its `Transform3D` has `inverse()`, but its `perspective(d)` is the CSS perspective with no near and far planes or depth range, and it has no look-at ([euclid `Transform3D`][euclid-t3d]), so the camera matrices would still be written by hand.

## Route 1: paint callback

### How the callback reaches a render pass

- `CallbackTrait` has three stages ([renderer.rs][r-callback]): `prepare` runs for every callback before egui's render pass, with the `Device`, `Queue`, egui's `CommandEncoder` and `&mut CallbackResources`; `finish_prepare` runs once after all of them; `paint` runs inside egui's render pass and receives `&mut wgpu::RenderPass<'static>` and `&CallbackResources`.
- Uploads (uniforms, changed instance buffers) belong in `prepare`, because `paint` only gets shared access to the resources.
- `CallbackResources` is a type map stored in egui-wgpu's `Renderer`. The demo inserts its pipeline, bind group and uniform buffer there once, through `render_state.renderer.write().callback_resources.insert(…)` ([custom3d_wgpu.rs][demo]). wgpu 30 resources are reference-counted and `Clone` ([render_pipeline.rs][wgpu-pipeline-clone]), so a callback struct can also hold them directly.
- The callback itself must be `Send + Sync`. A small struct per frame (the view-projection matrix and an `Arc` of the scene) satisfies that.
- The `RenderState` (device, queue, `target_format`, renderer) comes from `CreationContext::wgpu_render_state` or `Frame::wgpu_render_state()` ([epi.rs][epi-cc-rs], [epi.rs][epi-frame-rs]). `RenderState` is `Clone` ([lib.rs][lib-renderstate]), so the app can keep one from creation without threading `Frame` through every `ui` call.
- Before calling `paint`, egui-wgpu sets the scissor rect to the shape's clip rect and the viewport to the callback's rect in physical pixels ([renderer.rs][r-scissor], [renderer.rs][r-viewport]). After any callback it resets the viewport and rebinds its own pipeline, so the callback may leave any state behind.
- The viewport is clamped to the screen ([viewport.rs][viewport]). A 3D view that fills a panel is unaffected; one partly scrolled off-screen gets a squashed projection unless it computes its aspect ratio from `info.viewport_in_pixels()`.
- The callback type is backend-specific: egui-wgpu ignores anything that does not downcast to `egui_wgpu::Callback`, with a log warning ([renderer.rs][r-downcast]). The 3D view is tied to the wgpu renderer, which `docs/principles.md` already mandates.

### Depth buffer

- `NativeOptions::depth_buffer` and `stencil_buffer` are bit counts ([epi.rs][epi-native-options]). eframe maps them with `egui_wgpu::depth_format_from_bits` into `RendererOptions::depth_stencil_format` ([wgpu_integration.rs][integration], [lib.rs][lib-depth-bits]): 16 gives `Depth16Unorm`, 24 gives `Depth24Plus`, 32 gives `Depth32Float`, 24 + 8 gives `Depth24PlusStencil8`, 32 + 8 gives `Depth32FloatStencil8`. Any other pair gives no depth buffer at all.
- egui-wgpu creates one depth texture per window, at the window's full physical size and with the MSAA sample count ([winit.rs][w-resize]). The render pass clears it to 1.0 at the start of every frame and discards it at the end ([winit.rs][w-pass]).
- egui's own pipeline declares the depth format with writes off and `CompareFunction::Always` ([renderer.rs][r-egui-depth]), so egui widgets never touch depth and always draw over the 3D content painted before them.
- Consequences: the 3D view cannot clear depth itself (it is inside an already-open pass), so it relies on that per-frame clear. Two overlapping 3D views in one frame would share depth. Depth always clears to 1.0, so the projection uses standard Z with `Less`/`LessEqual`; reverse-Z (clear to 0.0, `Greater`) is not available in this route.
- Default `depth_buffer` is 0. With the default, any 3D pipeline that declares a depth format fails validation against egui's pass.

### Multisampling

- `NativeOptions::multisampling` maps to `RendererOptions::msaa_samples` ([wgpu_integration.rs][integration]). Its docs say egui already anti-aliases by feathering, "but if you are embedding 3D in egui you may want to turn on multisampling" ([renderer.rs][r-options]).
- With `msaa_samples > 1`, egui-wgpu renders the whole window into a multisampled colour texture, resolves it into the surface texture, and builds egui's own pipeline with the same sample count ([winit.rs][w-resize], [winit.rs][w-pass], [renderer.rs][r-egui-msaa]). The MSAA colour attachment uses `StoreOp::Store`.
- So MSAA in this route covers every screen, not just the 3D view, for the life of the window, and cannot change at run time: the options go into `Painter::new` once.
- Memory, by arithmetic: 4× MSAA colour (4 bytes × 4 samples) plus 4× `Depth32Float` (4 bytes × 4 samples) is 32 bytes per physical window pixel. That is about 66 MB at 1920×1080, about 190 MB for a 14-inch MacBook Pro window at its default 3024×1964 physical pixels, and about 265 MB at 3840×2160. Depth alone without MSAA is 4 bytes per pixel (8 MB, 24 MB, 33 MB).
- 4× is the portable choice: wgpu guarantees `MULTISAMPLE_X4` (and resolve) for `Bgra8Unorm`, `Rgba8Unorm` and every depth format ([format.rs][wgpu-format-features]).

### Resizing

- Nothing to do. On a window resize egui-wgpu reconfigures the surface and recreates the depth and MSAA textures ([winit.rs][w-on-resized], [winit.rs][w-resize]). Inside the window, the callback's rect sets the viewport every frame, and the projection's aspect ratio comes from the same rect.
- egui-wgpu's default device asks for `max_texture_dimension_2d: 8192` so a depth texture can cover 4K-plus windows ([setup.rs][setup-device]).

### Per-frame cost

- No extra render pass or texture. Each egui repaint runs `prepare` (a 64-byte uniform write, plus an instance-buffer write when the scene changes) and two instanced draws in `paint`.
- For 500 parts that is 6,000 triangles and 6,000 line segments, and an instance buffer of about 40 KB (a 4×4 matrix and a colour per part). This is negligible next to egui's own work.
- egui is reactive: it repaints on input, so the scene redraws while the user drags or hovers, and not otherwise. The 3D scene redraws on every repaint, including a hover elsewhere in the window, because egui clears the whole surface each frame.
- The fixed cost is the whole-window MSAA and depth above, paid on every screen and every repaint.

## Route 2: offscreen texture shown as an image

### How it works

- The app creates its own textures: a multisampled colour target, a single-sample resolve target and a depth target, sized to the panel in physical pixels.
- It renders with its own `CommandEncoder` and render pass during `ui()`, then `queue.submit`s. Its command buffer reaches the queue before egui's, so the image is current in the same frame.
- It hands the resolve target to egui with `Renderer::register_native_texture(device, &view, filter)`, which returns an `egui::TextureId`, and draws it with `ui.painter().image(id, rect, uv, Color32::WHITE)` or `ui.image(…)` ([renderer.rs][r-native-texture]).
- The texture must be `Rgba8Unorm` ([renderer.rs][r-native-texture]). egui's shader treats texture data as gamma-encoded, premultiplied colour ([egui.wgsl][egui-wgsl]), which matches what the 3D shader writes in route 1 too: egui-wgpu prefers a non-sRGB `Rgba8Unorm` or `Bgra8Unorm` surface ([lib.rs][lib-framebuffer-format]).
- The texture needs `RENDER_ATTACHMENT | TEXTURE_BINDING` usage.

### Depth buffer and multisampling

- Both are the app's own and sized to the panel. The view clears depth to any value it likes (reverse-Z is possible) and clears colour to its own background.
- MSAA applies only to the 3D view, only while it is open. The MSAA colour can use `StoreOp::Discard` after resolving, which saves the bandwidth egui's whole-window path spends storing it. The rest of the UI stays single-sample.
- The pipelines target `Rgba8Unorm` and the app's own depth format and sample count; nothing has to stay in step with `NativeOptions`.

### Resizing

- The app compares the panel's size in physical pixels (`rect.size() * pixels_per_point`, rounded) with its textures every frame. On a change it recreates all three and calls `Renderer::update_egui_texture_from_wgpu_texture(device, &view, filter, id)` to keep the same `TextureId` ([renderer.rs][r-update-texture]). It frees the id with `Renderer::free_texture` when the view closes ([renderer.rs][r-free-texture]).
- A live window resize recreates the textures every frame. That is cheap but churns allocations; rounding sizes up and drawing a sub-rectangle of the texture with `uv` avoids it.
- Sampling with a `Linear` filter blurs slightly if the rect is not pixel-aligned; sizing the rect in whole physical pixels or using `Nearest` keeps it crisp.

### Per-frame cost

- One extra render pass, one extra submit and one textured quad in egui's pass. Memory is panel-sized and exists only while the view is open.
- The view can skip rendering when neither camera nor scene changed and keep showing the last image, so a hover elsewhere costs only the quad.
- The texture can be copied to a buffer, which enables screenshots, exported images and a GPU id buffer for picking.

## Side by side

| | Paint callback | Offscreen texture |
|---|---|---|
| Render pass | egui's own, no extra | one extra pass and submit |
| Depth | window-sized, owned by egui-wgpu, set by `NativeOptions::depth_buffer`, cleared to 1.0 each frame | panel-sized, owned by the view, any clear value |
| MSAA | `NativeOptions::multisampling`, whole window, every screen, fixed at startup | 3D view only, only while open |
| Resize | handled by egui-wgpu | view recreates three textures and updates the `TextureId` |
| Format coupling | pipelines must match `target_format`, the depth format and the sample count exactly | pipelines target `Rgba8Unorm` and the view's own choices |
| Redraw | every egui repaint | can skip when nothing changed |
| Readback | not possible | possible |
| Code | least: the demo's shape | more: texture lifecycle, encoder and submit, about 70 more lines by estimate |

## Edge lines in wgpu

- `PrimitiveTopology::LineList` draws one segment per pair of vertices ([render.rs][wgpu-topology]). An index buffer of 24 indices gives a box's 12 edges, and instancing draws every part in one call.
- wgpu has no line width: `PrimitiveState` has no width field ([render.rs][wgpu-primitive-state]), and lines rasterise one physical pixel wide. On a 2× display that is half a point. Wider lines need each edge expanded into a screen-space quad in the vertex shader.
- `PolygonMode::Line` is the wrong tool: it needs `Features::POLYGON_MODE_LINE`, which is native-only, unsupported on the GLES backend ([features.rs][wgpu-polygon-line]), and not requested by egui-wgpu's default device descriptor ([setup.rs][setup-device]). It also draws every triangle's diagonal, not just the box edges.
- Lines and faces at the same depth z-fight. The fix is a depth bias on the **face** pipeline (positive `constant` and `slope_scale`, which push faces back under standard Z) with the line pipeline at `LessEqual`. wgpu rejects depth bias on non-triangle topologies with `DepthBiasWithIncompatibleTopology` ([resource.rs][wgpu-bias-topology]), so the bias cannot go on the lines. Keep `clamp` at 0.0: a non-zero clamp needs `DownlevelFlags::DEPTH_BIAS_CLAMP` ([resource.rs][wgpu-bias-topology]), which the GLES fallback may lack.
- With depth testing on, only the visible edges show, which is the hidden-line look a shop drawing expects.
- Without MSAA, one-pixel lines stair-step visibly while the camera orbits, most of all on 1× monitors. That is the main reason to turn MSAA on.
- In wgpu 30, `DepthStencilState::depth_write_enabled` is an `Option<bool>` and `depth_compare` an `Option<CompareFunction>`; with a depth format both must be `Some` ([render.rs][wgpu-depth-stencil]).

## Picking a cabinet under the cursor

- **CPU ray (recommended).** Map the cursor to normalised device coordinates within the view's rect, unproject the points at depth 0 and 1 through the inverse view-projection (`Mat4::try_inverse`, then `project_point3`), and test the ray against every part box. For a part placed by a model matrix, move the ray into the unit cube's space with the inverse model matrix and run a slab test; keep the nearest hit. A few hundred boxes take microseconds, the answer is synchronous, it works the same in both routes, and it is a pure function that unit tests can cover.
- **GPU id buffer.** Render part ids into an `R32Uint` target, copy the texel under the cursor into a buffer and map it. `R32Uint` has no guaranteed multisample support ([format.rs][wgpu-format-features]), so it needs its own single-sample pass with its own depth. Rows copy at a 256-byte alignment (`COPY_BYTES_PER_ROW_ALIGNMENT`, [lib.rs][wgpu-row-align]), and mapping is asynchronous, so the answer arrives a frame or more later. A paint callback cannot add a second attachment to egui's pass, so this needs the offscreen route anyway. It pays off for very large or non-box geometry, not for a few hundred boxes.

## Never crash: wgpu errors panic by default

- wgpu's default handler for uncaptured errors panics: `default_error_handler` logs and calls `panic!("wgpu error: …")` ([wgpu_core.rs][wgpu-default-handler]). Neither eframe nor egui-wgpu installs a handler of its own. A shader typo or a pipeline whose depth format or sample count does not match egui's pass would crash the app.
- Wrap resource creation in an error scope: `let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);`, create the shader and pipelines, then `scope.pop()` ([device.rs][wgpu-error-scope]). On native wgpu the popped future is ready at once ([wgpu_core.rs][wgpu-pop-scope]), so `pollster::block_on(scope.pop())` returns immediately. pollster is already compiled in the tree through eframe; a noop-waker poll from `std::task` works without it.
- On an error the view shows a message instead of 3D and never adds its callback, so egui's pass never sees an invalid pipeline.
- `device.on_uncaptured_error(Arc::new(|err| …))` ([device.rs][wgpu-error-scope]) replaces the panicking handler for everything on the device, egui included. It is a backstop worth a decision of its own; it does not make a broken frame render.
- In the code, the egui demo uses `unwrap` on `resources.get()`; the workspace lints deny that, so `let Some(gpu) = resources.get::<Gpu>() else { return }`.
- glam checks its inputs only with its `glam-assert` or `debug-glam-assert` features ([glam crate docs][glam-root], [glam perspective][glam-perspective]), so without them it never panics. A zero-sized rect still gives an infinite aspect ratio and a `NaN` matrix, so the view skips drawing and picking when the rect has no area.

## Crates beyond what the app pulls in

- **`glam` 0.34** (new). Zero required dependencies. With `default-features = false, features = ["std"]` it builds in about 0.5 s (release) to 0.7 s (dev) on an Apple M1 Pro with rustc 1.99.1, measured with `cargo build --timings` in a scratch crate. It gives `Vec3`, `Mat4`, `try_inverse` that returns `Option`, and projections named by NDC convention: `glam::camera::rh::proj::directx::perspective` produces Z in [0, 1] with Y up, which is the WebGPU convention ([glam camera docs][glam-camera], [glam perspective][glam-perspective]), and `glam::camera::rh::view::look_at_mat4` builds the view ([glam look_at][glam-look-at]). In glam 0.34, projections and views live only in this `camera` module ([CHANGELOG][glam-changelog]); code written against `Mat4::perspective_rh` and its siblings does not compile against it. It earns its place over hand-written matrices because the inverse and the depth-range convention are where hand-written 3D math goes wrong.
- **`bytemuck`** (direct dependency, nothing new to compile). Vertex, instance and uniform structs derive `Pod` and `Zeroable` and upload with `bytemuck::cast_slice` / `bytes_of`. Without it the upload needs `unsafe`, which the workspace forbids. Convert glam matrices with `to_cols_array_2d()` so glam needs no `bytemuck` feature.
- **`pollster`** (optional, nothing new to compile) for blocking on the error scope.
- **No new rendering crates.** `eframe::wgpu` and `eframe::egui_wgpu` cover everything, with no change to eframe's features. No `wgpu` line in `Cargo.toml`, so its version always follows egui-wgpu's.

## Recommendation

Paint callback, `depth_buffer: 32`, `multisampling: 4`, instanced cube faces plus `LineList` edges, CPU ray picking, glam for the math. Create the GPU resources lazily the first time the 3D view shows, inside an error scope, so startup does no 3D work. Keep the scene drawing behind one function that takes a `&mut wgpu::RenderPass`, so moving to the offscreen route touches only the texture lifecycle and the pipeline formats. Move when one of these shows up: whole-window MSAA memory matters on target machines, the view needs render-on-change, or a feature needs the pixels (screenshots, images in printouts, GPU picking).

Lengths stay integer nanometres in the engine ([principles][principles]); the app converts each part's size and position to `f32` metres relative to the room origin when it builds instances. At kitchen scale `f32` resolves to about a micrometre.

### Sketch

`apps/kaleidoscope/src/main.rs`:

```rust
let options = eframe::NativeOptions {
    depth_buffer: view3d::DEPTH_BITS,
    multisampling: view3d::SAMPLES,
    // viewport as in main.rs
    ..Default::default()
};
```

`apps/kaleidoscope/src/view3d.rs`, types:

```rust
use std::sync::Arc;
use eframe::{egui, egui_wgpu, wgpu};
use glam::{Mat4, Vec2, Vec3};

/// Read by `NativeOptions` and by the pipelines; egui's pass and ours must agree.
pub const DEPTH_BITS: u8 = 32; // Depth32Float
pub const SAMPLES: u16 = 4;

/// One part as drawn: the unit cube scaled, turned and placed.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance { model: [[f32; 4]; 4], colour: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms { view_proj: [[f32; 4]; 4] }

/// What the view shows, rebuilt when the job's cabinets change.
pub struct Scene {
    revision: u64,
    instances: Vec<Instance>,
    /// Inverse model matrix per part, for picking.
    hits: Vec<(Mat4, CabinetId)>,
}

/// GPU state, kept in egui-wgpu's `callback_resources`.
struct Gpu {
    faces: wgpu::RenderPipeline,   // TriangleList, back-face culling, depth bias
    edges: wgpu::RenderPipeline,   // LineList, LessEqual, no bias
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    cube: wgpu::Buffer,            // 24 vertices: position, normal
    face_indices: wgpu::Buffer,    // 36
    edge_indices: wgpu::Buffer,    // 24
    instances: wgpu::Buffer,
    instance_count: u32,
    revision: u64,
}

/// One frame's draw: plain data, so it is Send + Sync.
struct Draw { view_proj: Mat4, scene: Arc<Scene> }

struct Orbit { target: Vec3, yaw: f32, pitch: f32, distance: f32 }

pub struct View3d {
    render_state: Option<egui_wgpu::RenderState>, // cloned from CreationContext
    gpu: GpuState,                                // Pending, Ready or Failed(String)
    camera: Orbit,
    selected: Option<CabinetId>,
}
```

Pipeline creation, called once from `View3d::ui` when `gpu` is `Pending`:

```rust
fn install(rs: &egui_wgpu::RenderState) -> Result<(), String> {
    let scope = rs.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let gpu = Gpu::new(&rs.device, rs.target_format);
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(err.to_string());
    }
    rs.renderer.write().callback_resources.insert(gpu);
    Ok(())
}

// Inside Gpu::new, per pipeline:
depth_stencil: Some(wgpu::DepthStencilState {
    format: wgpu::TextureFormat::Depth32Float,
    depth_write_enabled: Some(true),
    depth_compare: Some(wgpu::CompareFunction::LessEqual),
    stencil: wgpu::StencilState::default(),
    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 }, // faces only; default for edges
}),
multisample: wgpu::MultisampleState { count: u32::from(SAMPLES), ..Default::default() },
fragment: Some(wgpu::FragmentState { targets: &[Some(target_format.into())], /* … */ }),
```

The callback:

```rust
impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue,
               _screen: &egui_wgpu::ScreenDescriptor, _encoder: &mut wgpu::CommandEncoder,
               resources: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = resources.get_mut::<Gpu>() else { return Vec::new() };
        let uniforms = Uniforms { view_proj: self.view_proj.to_cols_array_2d() };
        queue.write_buffer(&gpu.uniforms, 0, bytemuck::bytes_of(&uniforms));
        if gpu.revision != self.scene.revision {
            gpu.upload(device, queue, &self.scene); // grows the buffer when needed
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>,
             resources: &egui_wgpu::CallbackResources) {
        let Some(gpu) = resources.get::<Gpu>() else { return };
        pass.set_bind_group(0, &gpu.bind_group, &[]);
        pass.set_vertex_buffer(0, gpu.cube.slice(..));
        pass.set_vertex_buffer(1, gpu.instances.slice(..));
        pass.set_pipeline(&gpu.faces);
        pass.set_index_buffer(gpu.face_indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..36, 0, 0..gpu.instance_count);
        pass.set_pipeline(&gpu.edges);
        pass.set_index_buffer(gpu.edge_indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..24, 0, 0..gpu.instance_count);
    }
}
```

The panel:

```rust
impl View3d {
    pub fn ui(&mut self, ui: &mut egui::Ui, scene: &Arc<Scene>) {
        // GpuState::Pending → install(); Failed → show the message and return.
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        if rect.width() < 1.0 || rect.height() < 1.0 { return; }
        self.camera.drive(&response, ui); // primary drag orbits (drag_motion), secondary drag pans, scroll zooms
        let view_proj = self.camera.view_proj(rect.aspect_ratio());
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.selected = pick(scene, view_proj, rect, pos);
            }
        }
        ui.painter().rect_filled(rect, 0.0, BACKGROUND); // the callback cannot clear colour
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect, Draw { view_proj, scene: Arc::clone(scene) },
        ));
    }
}

impl Orbit {
    fn view_proj(&self, aspect: f32) -> Mat4 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let eye = self.target + self.distance * Vec3::new(cp * sy, sp, cp * cy);
        glam::camera::rh::proj::directx::perspective(45f32.to_radians(), aspect, 0.05, 100.0)
            * glam::camera::rh::view::look_at_mat4(eye, self.target, Vec3::Y)
    }
}

fn pick(scene: &Scene, view_proj: Mat4, rect: egui::Rect, pos: egui::Pos2) -> Option<CabinetId> {
    let inverse = view_proj.try_inverse()?;
    let ndc = Vec2::new(
        (pos.x - rect.min.x) / rect.width() * 2.0 - 1.0,
        1.0 - (pos.y - rect.min.y) / rect.height() * 2.0,
    );
    let near = inverse.project_point3(ndc.extend(0.0));
    let far = inverse.project_point3(ndc.extend(1.0));
    scene.hits.iter()
        .filter_map(|(to_local, id)| slab_hit(*to_local, near, far).map(|t| (t, *id)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}
```

Shader outline (`view3d.wgsl`). Box normals are axis-aligned in cube space, so the model matrix turns them correctly once normalised, with no separate normal matrix:

```wgsl
struct Uniforms { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;

struct In {
    @location(0) position: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>, @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>, @location(5) m3: vec4<f32>,
    @location(6) colour: vec4<f32>,
};
struct Out { @builtin(position) clip: vec4<f32>, @location(0) colour: vec4<f32> };

@vertex fn vs_main(v: In) -> Out {
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    let n = normalize((model * vec4(v.normal, 0.0)).xyz);
    let light = 0.65 + 0.35 * max(dot(n, normalize(vec3(0.3, 1.0, 0.5))), 0.0);
    return Out(u.view_proj * model * vec4(v.position, 1.0), vec4(v.colour.rgb * light, 1.0));
}
@fragment fn fs_face(i: Out) -> @location(0) vec4<f32> { return i.colour; }
@fragment fn fs_edge(i: Out) -> @location(0) vec4<f32> { return vec4(0.1, 0.1, 0.1, 1.0); }
```

The target is a non-sRGB format in both routes, so the shader writes gamma-encoded colour, the same space as egui's colours.

## Open questions

- Is whole-window 4× MSAA (about 32 bytes per physical pixel, roughly 190 MB on a 14-inch MacBook Pro and 265 MB at 4K) acceptable on the lowest machine a shop runs Kaleidoscope on? If not, the choices are depth only (8 to 33 MB, stair-stepped edges) or the offscreen route.
- Are one-physical-pixel edges thick enough on 2× displays, or do edges need screen-space quads?
- Should the app install `on_uncaptured_error` as a whole-app backstop? That is an app-wide decision beyond the 3D view.

## Sources

1. [eframe 0.37.0 `Cargo.toml` default features][eframe-features]
2. [eframe 0.37.0 `lib.rs`, re-exports][eframe-reexports]
3. [eframe 0.37.0 `epi.rs`, `Renderer::default`][epi-renderer]
4. [eframe 0.37.0 `epi.rs`, `NativeOptions::multisampling`, `depth_buffer`, `stencil_buffer`][epi-native-options]
5. [eframe 0.37.0 `epi.rs`, `CreationContext::wgpu_render_state`][epi-cc-rs]
6. [eframe 0.37.0 `epi.rs`, `Frame::wgpu_render_state`][epi-frame-rs]
7. [eframe 0.37.0 `native/wgpu_integration.rs`, `RendererOptions` from `NativeOptions`][integration]
8. [egui-wgpu 0.37.0 `renderer.rs`, `Callback` and `CallbackTrait`][r-callback]
9. [egui-wgpu 0.37.0 `renderer.rs`, `RendererOptions`][r-options]
10. [egui-wgpu 0.37.0 `renderer.rs`, egui pipeline depth state][r-egui-depth]
11. [egui-wgpu 0.37.0 `renderer.rs`, egui pipeline multisample state][r-egui-msaa]
12. [egui-wgpu 0.37.0 `renderer.rs`, scissor per primitive][r-scissor]
13. [egui-wgpu 0.37.0 `renderer.rs`, callback viewport and `paint` call][r-viewport]
14. [egui-wgpu 0.37.0 `renderer.rs`, callback downcast][r-downcast]
15. [egui-wgpu 0.37.0 `renderer.rs`, `register_native_texture`][r-native-texture]
16. [egui-wgpu 0.37.0 `renderer.rs`, `update_egui_texture_from_wgpu_texture`][r-update-texture]
17. [egui-wgpu 0.37.0 `renderer.rs`, `free_texture`][r-free-texture]
18. [egui-wgpu 0.37.0 `winit.rs`, depth and MSAA texture creation][w-resize]
19. [egui-wgpu 0.37.0 `winit.rs`, `on_window_resized`][w-on-resized]
20. [egui-wgpu 0.37.0 `winit.rs`, egui's render pass][w-pass]
21. [egui-wgpu 0.37.0 `lib.rs`, `RenderState`][lib-renderstate]
22. [egui-wgpu 0.37.0 `lib.rs`, `preferred_framebuffer_format`][lib-framebuffer-format]
23. [egui-wgpu 0.37.0 `lib.rs`, `depth_format_from_bits`][lib-depth-bits]
24. [egui-wgpu 0.37.0 `setup.rs`, default device descriptor][setup-device]
25. [egui-wgpu 0.37.0 `egui.wgsl`, fragment shaders][egui-wgsl]
26. [epaint 0.37.0 `viewport.rs`, `ViewportInPixels::from_points`][viewport]
27. [egui 0.37.0 demo `custom3d_wgpu.rs`][demo]
28. [egui-wgpu 0.37.0 docs: `CallbackTrait`](https://docs.rs/egui-wgpu/0.37.0/egui_wgpu/trait.CallbackTrait.html), [`RendererOptions`](https://docs.rs/egui-wgpu/0.37.0/egui_wgpu/struct.RendererOptions.html), [`Renderer`](https://docs.rs/egui-wgpu/0.37.0/egui_wgpu/struct.Renderer.html), [`RenderState`](https://docs.rs/egui-wgpu/0.37.0/egui_wgpu/struct.RenderState.html)
29. [eframe 0.37.0 docs: `NativeOptions`](https://docs.rs/eframe/0.37.0/eframe/struct.NativeOptions.html), [`Frame`](https://docs.rs/eframe/0.37.0/eframe/struct.Frame.html)
30. [wgpu 30.0.1 `api/render_pipeline.rs`, `RenderPipeline` is `Clone`][wgpu-pipeline-clone]
31. [wgpu-types 30.0.1 `texture/format.rs`, guaranteed format features][wgpu-format-features]
32. [wgpu-types 30.0.1 `render.rs`, `PrimitiveTopology`][wgpu-topology]
33. [wgpu-types 30.0.1 `render.rs`, `PrimitiveState`][wgpu-primitive-state]
34. [wgpu-types 30.0.1 `render.rs`, `DepthStencilState`][wgpu-depth-stencil]
35. [wgpu-types 30.0.1 `features.rs`, `POLYGON_MODE_LINE`][wgpu-polygon-line]
36. [wgpu-types 30.0.1 `lib.rs`, `COPY_BYTES_PER_ROW_ALIGNMENT`][wgpu-row-align]
37. [wgpu-core 30.0.1 `device/resource.rs`, depth bias validation][wgpu-bias-topology]
38. [wgpu 30.0.1 `backend/wgpu_core.rs`, `default_error_handler`][wgpu-default-handler]
39. [wgpu 30.0.1 `backend/wgpu_core.rs`, `pop_error_scope`][wgpu-pop-scope]
40. [wgpu 30.0.1 `api/device.rs`, `on_uncaptured_error` and `push_error_scope`][wgpu-error-scope]
41. [wgpu 30.0.1 docs: `Device`](https://docs.rs/wgpu/30.0.1/wgpu/struct.Device.html), [`DepthBiasState`](https://docs.rs/wgpu/30.0.1/wgpu/struct.DepthBiasState.html), [`Features`](https://docs.rs/wgpu/30.0.1/wgpu/struct.Features.html), [`TextureFormatFeatureFlags`](https://docs.rs/wgpu/30.0.1/wgpu/struct.TextureFormatFeatureFlags.html)
42. [glam 0.34.2 crate docs, feature flags][glam-root] and [`camera` module][glam-camera]
43. [glam 0.34.2 `camera::rh::proj::directx::perspective`][glam-perspective]
44. [glam 0.34.2 `camera::rh::view::look_at_mat4`][glam-look-at]
45. [glam 0.34.2 CHANGELOG][glam-changelog]
46. [euclid 0.22.14 `Transform3D`][euclid-t3d]
47. [Kaleidoscope engineering principles][principles]

[eframe-features]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/Cargo.toml#L28-L39
[eframe-reexports]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/lib.rs#L155-L162
[epi-renderer]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/epi.rs#L634-L650
[epi-native-options]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/epi.rs#L308-L327
[epi-cc-rs]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/epi.rs#L78-L84
[epi-frame-rs]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/epi.rs#L937-L945
[integration]: https://github.com/emilk/egui/blob/0.37.0/crates/eframe/src/native/wgpu_integration.rs#L237-L250
[r-callback]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L24-L121
[r-options]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L173-L234
[r-egui-depth]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L389-L397
[r-egui-msaa]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L427-L431
[r-scissor]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L528-L560
[r-viewport]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L591-L629
[r-downcast]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L1000-L1006
[r-native-texture]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L804-L825
[r-update-texture]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L827-L848
[r-free-texture]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/renderer.rs#L790-L794
[w-resize]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/winit.rs#L339-L408
[w-on-resized]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/winit.rs#L462-L480
[w-pass]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/winit.rs#L677-L728
[lib-renderstate]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/lib.rs#L103-L130
[lib-framebuffer-format]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/lib.rs#L421-L437
[lib-depth-bits]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/lib.rs#L439-L450
[setup-device]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/setup.rs#L260-L277
[egui-wgsl]: https://github.com/emilk/egui/blob/0.37.0/crates/egui-wgpu/src/egui.wgsl#L173-L200
[viewport]: https://github.com/emilk/egui/blob/0.37.0/crates/epaint/src/viewport.rs#L25-L53
[demo]: https://github.com/emilk/egui/blob/0.37.0/crates/egui_demo_app/src/apps/custom3d_wgpu.rs
[wgpu-pipeline-clone]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu/src/api/render_pipeline.rs#L11-L12
[wgpu-format-features]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/texture/format.rs#L914-L1000
[wgpu-topology]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/render.rs#L284-L295
[wgpu-primitive-state]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/render.rs#L385-L419
[wgpu-depth-stencil]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/render.rs#L820-L844
[wgpu-polygon-line]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/features.rs#L918-L932
[wgpu-row-align]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-types/src/lib.rs#L116
[wgpu-bias-topology]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu-core/src/device/resource.rs#L4585-L4597
[wgpu-default-handler]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu/src/backend/wgpu_core.rs#L692-L695
[wgpu-pop-scope]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu/src/backend/wgpu_core.rs#L1860-L1885
[wgpu-error-scope]: https://github.com/gfx-rs/wgpu/blob/v30.0.1/wgpu/src/api/device.rs#L505-L550
[glam-root]: https://docs.rs/glam/0.34.2/glam/index.html
[glam-camera]: https://docs.rs/glam/0.34.2/glam/camera/index.html
[glam-perspective]: https://docs.rs/glam/0.34.2/glam/camera/rh/proj/directx/fn.perspective.html
[glam-look-at]: https://docs.rs/glam/0.34.2/glam/camera/rh/view/fn.look_at_mat4.html
[glam-changelog]: https://github.com/bitshifter/glam-rs/blob/0.34.2/CHANGELOG.md#0340---2026-10-03
[euclid-t3d]: https://docs.rs/euclid/0.22.14/euclid/struct.Transform3D.html
[principles]: ../docs/principles.md
