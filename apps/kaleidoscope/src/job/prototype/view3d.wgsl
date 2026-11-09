// PROTOTYPE, throwaway. Boxes for parts: lit faces, and every box edge one physical pixel wide.

struct Uniforms {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct Instance {
    @location(2) min: vec3<f32>,
    @location(3) size: vec3<f32>,
    @location(4) face: vec4<f32>,
    @location(5) edge: vec4<f32>,
};

struct FaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) colour: vec4<f32>,
};

@vertex
fn vs_face(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, i: Instance) -> FaceOut {
    let world = i.min + position * i.size;
    return FaceOut(u.view_proj * vec4<f32>(world, 1.0), normal, i.face);
}

@fragment
fn fs_face(v: FaceOut) -> @location(0) vec4<f32> {
    let n = normalize(v.normal);
    let key = max(dot(n, normalize(vec3<f32>(0.35, 0.8, 0.6))), 0.0);
    let fill = max(dot(n, normalize(vec3<f32>(-0.6, 0.2, 0.7))), 0.0);
    let lit = 0.62 + 0.28 * (n.y * 0.5 + 0.5) + 0.25 * key + 0.12 * fill;
    return vec4<f32>(min(v.colour.rgb * lit, vec3<f32>(1.0)), v.colour.a);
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
    let offset = (across * side + dir * (along * 2.0 - 1.0)) / u.viewport;
    return EdgeOut(vec4<f32>(p.xy + offset * p.w, p.z, p.w), i.edge);
}

@fragment
fn fs_edge(v: EdgeOut) -> @location(0) vec4<f32> {
    return v.colour;
}
