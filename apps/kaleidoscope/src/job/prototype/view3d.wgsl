// PROTOTYPE, throwaway. Boxes for parts: lit faces, and every box edge as a screen-space quad so line width is a choice.

struct Uniforms {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    line_px: f32,
    shade: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct Instance {
    @location(2) min: vec3<f32>,
    @location(3) size: vec3<f32>,
    @location(4) face: vec4<f32>,
    @location(5) edge: vec4<f32>,
    @location(6) grid: f32,
};

struct FaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) grid: f32,
};

@vertex
fn vs_face(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, i: Instance) -> FaceOut {
    let world = i.min + position * i.size;
    return FaceOut(u.view_proj * vec4<f32>(world, 1.0), world, normal, i.face, i.grid);
}

@fragment
fn fs_face(v: FaceOut) -> @location(0) vec4<f32> {
    let n = normalize(v.normal);
    let key = max(dot(n, normalize(vec3<f32>(0.35, 0.8, 0.6))), 0.0);
    let fill = max(dot(n, normalize(vec3<f32>(-0.6, 0.2, 0.7))), 0.0);
    let lit = 0.62 + 0.28 * (n.y * 0.5 + 0.5) + 0.25 * key + 0.12 * fill;
    var rgb = mix(v.colour.rgb, v.colour.rgb * lit, u.shade);
    if v.grid > 0.0 {
        let p = v.world.xz / 12.0;
        let w = fwidth(p);
        let cell = abs(fract(p - 0.5) - 0.5) / max(w, vec2<f32>(0.00001));
        let line = 1.0 - clamp(min(cell.x, cell.y), 0.0, 1.0);
        let fade = 1.0 - smoothstep(0.2, 0.7, max(w.x, w.y));
        rgb = mix(rgb, rgb * 0.84, line * fade * v.grid);
    }
    return vec4<f32>(min(rgb, vec3<f32>(1.0)), v.colour.a);
}

struct EdgeOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec4<f32>,
};

@vertex
fn vs_edge(
    @location(0) a: vec3<f32>,
    @location(1) b: vec3<f32>,
    @location(7) along: f32,
    @location(8) side: f32,
    i: Instance,
) -> EdgeOut {
    var pa = u.view_proj * vec4<f32>(i.min + a * i.size, 1.0);
    var pb = u.view_proj * vec4<f32>(i.min + b * i.size, 1.0);
    if i.edge.a <= 0.0 || (pa.z < 0.0 && pb.z < 0.0) {
        return EdgeOut(vec4<f32>(0.0, 0.0, -1.0, 1.0), i.edge);
    }
    if pa.z < 0.0 {
        pa = mix(pa, pb, pa.z / (pa.z - pb.z));
    } else if pb.z < 0.0 {
        pb = mix(pb, pa, pb.z / (pb.z - pa.z));
    }
    let delta = (pb.xy / pb.w - pa.xy / pa.w) * u.viewport;
    let len = length(delta);
    let dir = select(vec2<f32>(1.0, 0.0), delta / len, len > 0.00001);
    let across = vec2<f32>(-dir.y, dir.x);
    let p = select(pa, pb, along > 0.5);
    let half_px = u.line_px * 0.5;
    let offset = (across * side + dir * (along * 2.0 - 1.0)) * half_px * 2.0 / u.viewport;
    return EdgeOut(vec4<f32>(p.xy + offset * p.w, p.z, p.w), i.edge);
}

@fragment
fn fs_edge(v: EdgeOut) -> @location(0) vec4<f32> {
    return v.colour;
}
