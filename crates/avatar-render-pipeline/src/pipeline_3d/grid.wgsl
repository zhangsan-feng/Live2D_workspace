struct Camera {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    projection: vec4<f32>,
    flags: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct RayVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};
@vertex fn vs_grid(@builtin(vertex_index) i: u32) -> RayVertex {
    let points = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0)
    );
    return RayVertex(vec4<f32>(points[i], 0.0, 1.0), points[i]);
}

// One-pixel antialiased world-space lines; suppress unresolved frequencies
// independently along each axis, including near the perspective horizon.
fn line_coverage(p: vec2<f32>, footprint: vec2<f32>, spacing: f32) -> f32 {
    let d = abs(fract(p / spacing + 0.5) - 0.5) * spacing;
    let width = max(footprint, vec2<f32>(0.0000001));
    let coverage = (1.0 - smoothstep(width * 0.15, width * 0.9, d))
        * (1.0 - smoothstep(vec2<f32>(spacing * 0.12), vec2<f32>(spacing * 0.45), width));
    return max(coverage.x, coverage.y);
}

// Decimal world-grid LOD, following the behavior documented by Blender's
// default unitless viewport: the perspective floor starts at one unit;
// aligned orthographic views permit three smaller subdivisions.
// Use a local pixel footprint, not camera distance or viewport-wide density.
fn adaptive_grid(p: vec2<f32>, footprint: vec2<f32>, horizontal_world_pixel: f32, aligned: bool) -> f32 {
    let finest = select(1.0, 0.001, aligned);
    let resolution = max(4.0 * horizontal_world_pixel, 0.0000001);
    let decade = ceil(log2(max(resolution, finest)) / log2(10.0));
    let spacing = clamp(pow(10.0, decade), finest, 100000000.0);
    let previous = select(spacing * 0.1, 0.0, spacing <= finest);
    // Fade the smallest visible scale over the interval between two
    // adjacent world-space decades; on either side of a boundary, the
    // shared scales have the same intensity.
    let detail = clamp((spacing - resolution) / max(spacing - previous, 0.0000001), 0.0, 1.0);
    let minor = 0.34;
    let emphasized = 0.62;
    let fine_line = line_coverage(p, footprint, spacing) * minor * detail;
    let middle_line = line_coverage(p, footprint, spacing * 10.0) * mix(minor, emphasized, detail);
    let major_line = line_coverage(p, footprint, spacing * 100.0) * emphasized;
    return max(fine_line, max(middle_line, major_line));
}
fn encode(c: vec3<f32>) -> vec3<f32> {
    if camera.flags.y > 0.5 { return c; }
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}
struct GridPixel {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};
@fragment fn fs_grid(v: RayVertex) -> GridPixel {
    let xy = v.ndc / camera.projection.xy;
    let offset = camera.right.xyz * xy.x + camera.up.xyz * xy.y;
    var origin = camera.eye.xyz;
    var direction = camera.forward.xyz + offset;
    let ortho = camera.flags.x > 0.0;
    if ortho {
        origin += offset * camera.flags.x;
        direction = camera.forward.xyz;
    }

    // A perspective view always uses the ground plane. Aligned orthographic
    // front/side views use their corresponding vertical world planes.
    var normal_axis = 2u;
    var a = 0u;
    var b = 1u;
    if ortho && abs(camera.forward.x) > 0.999 {
        normal_axis = 0u;
        a = 1u;
        b = 2u;
    } else if ortho && abs(camera.forward.y) > 0.999 {
        normal_axis = 1u;
        a = 0u;
        b = 2u;
    }
    let colors = array<vec3<f32>, 3>(
        vec3<f32>(0.52, 0.07, 0.09), vec3<f32>(0.08, 0.40, 0.12), vec3<f32>(0.07, 0.24, 0.66)
    );
    let denom = direction[normal_axis];
    let safe_denom = select(-max(abs(denom), 0.000001), max(abs(denom), 0.000001), denom >= 0.0);
    let t = -origin[normal_axis] / safe_denom;
    let p = origin + direction * t;
    let coords = vec2<f32>(p[a], p[b]);
    let footprint = max(fwidth(coords), vec2<f32>(0.0000001));

    // The horizontal screen derivative measured in the camera's right
    // direction describes real world units per pixel even under perspective.
    let horizontal_world_pixel = abs(dot(dpdx(p), camera.right.xyz));
    let aligned = ortho && max(abs(camera.forward.x), max(abs(camera.forward.y), abs(camera.forward.z))) > 0.999;
    let grid = adaptive_grid(coords, footprint, horizontal_world_pixel, aligned);
    let axis_a = 1.0 - smoothstep(0.0, footprint.y * 1.3, abs(coords.y));
    let axis_b = 1.0 - smoothstep(0.0, footprint.x * 1.3, abs(coords.x));
    let axis = max(axis_a, axis_b);
    let color = mix(vec3<f32>(0.135, 0.135, 0.145), select(colors[a], colors[b], axis_b > axis_a), axis);
    let distance_fade = 1.0 - smoothstep(camera.flags.z * 8.0, camera.flags.z * 55.0, length(p - camera.eye.xyz));
    let grazing_fade = smoothstep(0.0, 0.045, abs(denom) / max(length(direction), 0.000001));
    let alpha = max(grid, axis * 0.95) * distance_fade * grazing_fade;
    let n = camera.projection.z;
    let f = camera.projection.w;
    let z = dot(p - camera.eye.xyz, camera.forward.xyz);
    if abs(denom) < 0.000001 || (!ortho && t < 0.0) || z < n || z > f || alpha < 0.005 { discard; }
    let depth = select(n*(f-z)/((f-n)*z), (f-z)/(f-n), ortho);
    return GridPixel(vec4<f32>(encode(color) * alpha, alpha), clamp(depth, 0.0, 1.0));
}
