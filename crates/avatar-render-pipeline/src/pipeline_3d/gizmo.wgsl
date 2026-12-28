struct Camera {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    projection: vec4<f32>,
    flags: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct GizmoVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
};
@vertex fn vs_gizmo(@builtin(vertex_index) i: u32) -> GizmoVertex {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0)
    );
    let h = camera.flags.w;
    let w = h * camera.projection.y / camera.projection.x;
    let viewport = vec2<f32>(w, h);
    let extent = 44.0;
    let local = corners[i] * extent;
    let center = viewport - vec2<f32>(extent + 5.0);
    let ndc = (center + local) / viewport * 2.0 - 1.0;
    return GizmoVertex(vec4<f32>(ndc, 0.0, 1.0), local);
}
fn segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p-a, ab) / max(dot(ab, ab), 0.00001), 0.0, 1.0);
    return length(p - a - t * ab);
}
fn stroke(d: f32, radius: f32) -> f32 {
    return 1.0 - smoothstep(radius - 0.5, radius + 0.5, d);
}
fn disk(p: vec2<f32>, radius: f32) -> f32 {
    return stroke(length(p), radius);
}
// Composite in premultiplied linear space; convert once at the output.
fn paint(dst: vec4<f32>, rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    let a = clamp(alpha, 0.0, 1.0);
    return vec4<f32>(rgb * a, a) + dst * (1.0 - a);
}
fn glyph(p: vec2<f32>, axis: u32) -> f32 {
    let tl = vec2<f32>(-2.8, 3.2);
    let tr = vec2<f32>(2.8, 3.2);
    let bl = vec2<f32>(-2.8, -3.2);
    let br = vec2<f32>(2.8, -3.2);
    let mid = vec2<f32>(0.0);
    var d = 100.0;
    if axis == 0u {
        d = min(segment_distance(p, tl, br), segment_distance(p, tr, bl));
    } else if axis == 1u {
        d = min(min(segment_distance(p, tl, mid), segment_distance(p, tr, mid)),
            segment_distance(p, mid, vec2<f32>(0.0, -3.2)));
    } else {
        d = min(min(segment_distance(p, tl, tr), segment_distance(p, tr, bl)), segment_distance(p, bl, br));
    }
    return stroke(d, 0.85);
}
fn encode(c: vec3<f32>) -> vec3<f32> {
    if camera.flags.y > 0.5 { return c; }
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}
@fragment fn fs_gizmo(v: GizmoVertex) -> @location(0) vec4<f32> {
    let colors = array<vec3<f32>, 3>(
        vec3<f32>(0.77, 0.065, 0.10), vec3<f32>(0.18, 0.56, 0.025), vec3<f32>(0.045, 0.30, 0.88)
    );
    var endpoints: array<vec2<f32>, 6>;
    var depths: array<f32, 6>;
    var result = vec4<f32>(0.0);
    for (var i = 0u; i < 6u; i += 1u) {
        let axis = i % 3u;
        let sign = select(-1.0, 1.0, i < 3u);
        endpoints[i] = vec2<f32>(camera.right[axis], camera.up[axis]) * sign * 30.0;
        depths[i] = -camera.forward[axis] * sign;
    }
    // Paint far-to-near so a camera-aligned axis correctly covers its
    // opposite endpoint. Negative endpoints are deliberately hollow.
    for (var layer = 0u; layer < 6u; layer += 1u) {
        var index = 0u;
        var nearest_to_back = 2.0;
        for (var i = 0u; i < 6u; i += 1u) {
            if depths[i] < nearest_to_back {
                nearest_to_back = depths[i];
                index = i;
            }
        }
        depths[index] = 3.0;
        let axis = index % 3u;
        let color = colors[axis];
        let endpoint = endpoints[index];
        let positive = index < 3u;
        let line_alpha = select(0.28, 0.95, positive);
        if length(endpoint) > 1.0 {
            result = paint(result, color, stroke(segment_distance(v.local, vec2<f32>(0.0), endpoint), 0.8) * line_alpha);
        }
        let p = v.local - endpoint;
        if positive {
            result = paint(result, color, disk(p, 8.7));
            result = paint(result, vec3<f32>(0.018, 0.018, 0.022), glyph(p, axis) * disk(p, 8.0));
        } else {
            result = paint(result, vec3<f32>(0.045), disk(p, 7.0) * 0.84);
            result = paint(result, color, stroke(abs(length(p) - 6.4), 1.0) * 0.85);
        }
    }
    if result.a < 0.002 { discard; }
    return vec4<f32>(encode(clamp(result.rgb / result.a, vec3<f32>(0.0), vec3<f32>(1.0))) * result.a, result.a);
}
