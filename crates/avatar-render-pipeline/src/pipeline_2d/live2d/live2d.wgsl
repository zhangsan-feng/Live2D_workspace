// Optimized native wgpu shader for 2D Live2D rendering:
// - Single-pass main rendering with R8Unorm 2D-array clip masks
// - Dedicated branch-free fragment entry points (normal, shadow, mask_aa, mask_soft, wire)
// - Fullscreen procedural studio background grid / transparency checkerboard

struct FrameUniform {
    canvas_size: vec2<f32>,
    viewport_size: vec2<f32>,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    time: f32,
    ambient_tint: vec4<f32>,
    // x = bg_mode (0=WhiteGrid, 1=StudioDark, 2=Transparent, 3=ChromaGreen)
    bg_params: vec4<u32>,
};

struct DrawUniform {
    // xy = pixel offset (e.g. bangs shadow), zw = v_clip (cut_v, feather_v)
    offset_and_clip: vec4<f32>,
    // x = opacity, y = led_glow, z = sparkle_boost, w = cheek_blush
    fx0: vec4<f32>,
    // rgb = shadow/wire color, a = alpha_cutoff
    shadow_col: vec4<f32>,
    multiply: vec4<f32>,
    screen: vec4<f32>,
    // x = mode, y = use_clip (0=none, 1=normal, 2=invert), z = mask_layer
    flags: vec4<u32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> draw: DrawUniform;
@group(0) @binding(2) var t_clip_mask: texture_2d_array<f32>;

@group(1) @binding(0) var t_part: texture_2d<f32>;
@group(1) @binding(1) var s_part: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// --- Procedural Studio Background (single fullscreen triangle, 0 vertex buffers) ---

@vertex
fn vs_bg(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(3.0, 1.0),
    );
    return vec4<f32>(pos[vid], 0.0, 1.0);
}

@fragment
fn fs_bg(@builtin(position) frag_pos: vec4<f32>) -> @location(0) vec4<f32> {
    let mode = frame.bg_params.x;
    let p = frag_pos.xy;
    if (mode == 2u) {
        // Transparent preview checkerboard (soft light/neutral tiles).
        let tile = 16.0;
        let cx = u32(floor(p.x / tile));
        let cy = u32(floor(p.y / tile));
        let odd = ((cx + cy) & 1u) == 1u;
        let a = vec3<f32>(0.945, 0.950, 0.962);
        let b = vec3<f32>(0.885, 0.892, 0.912);
        let col = select(a, b, odd);
        return vec4<f32>(col, 1.0);
    }
    // WhiteGrid: crisp architectural light studio grid matching reference UI.
    let cell = 28.0;
    let lx = fract(p.x / cell) * cell;
    let ly = fract(p.y / cell) * cell;
    let is_line = (lx < 1.0) || (ly < 1.0);
    let base = vec3<f32>(0.972, 0.976, 0.988);
    let line = vec3<f32>(0.916, 0.925, 0.950);
    let col = select(base, line, is_line);
    return vec4<f32>(col, 1.0);
}

// --- Live2D ArtMesh Vertex & Dedicated Fragment Passes ---

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let cw = max(frame.canvas_size.x, 1.0);
    let ch = max(frame.canvas_size.y, 1.0);
    let vw = max(frame.viewport_size.x, 1.0);
    let vh = max(frame.viewport_size.y, 1.0);

    let model_aspect = cw / ch;
    let view_aspect = vw / vh;
    var scale = vec2<f32>(1.0, 1.0);
    if (view_aspect > model_aspect) {
        scale.x = model_aspect / view_aspect;
    } else {
        scale.y = view_aspect / model_aspect;
    }

    let pos_px = in.pos + draw.offset_and_clip.xy;
    let nx = (pos_px.x / cw) * 2.0 - 1.0;
    let ny = 1.0 - (pos_px.y / ch) * 2.0;

    let ndc = vec2<f32>(
        nx * scale.x * frame.zoom + frame.pan_x,
        ny * scale.y * frame.zoom + frame.pan_y,
    );

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = in.uv;
    return out;
}

fn sample_clip_mask(frag_xy: vec2<f32>, use_clip: u32, mask_layer: u32) -> f32 {
    if (use_clip == 0u) {
        return 1.0;
    }
    let dims = vec2<i32>(textureDimensions(t_clip_mask, 0));
    let max_coord = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let coord = clamp(vec2<i32>(frag_xy), vec2<i32>(0, 0), max_coord);
    let m = textureLoad(t_clip_mask, coord, i32(mask_layer), 0).r;
    if (use_clip == 2u) {
        return 1.0 - m;
    }
    return m;
}

@fragment
fn fs_wire(_in: VsOut) -> @location(0) vec4<f32> {
    let a = clamp(draw.fx0.x, 0.0, 1.0);
    return vec4<f32>(draw.shadow_col.rgb * a, a);
}

@fragment
fn fs_mask_aa(in: VsOut) -> @location(0) vec4<f32> {
    let tex_a = textureSample(t_part, s_part, in.uv).a;
    let cutoff = draw.shadow_col.a;
    let w = max(fwidth(tex_a), 0.0001);
    let cov = clamp((tex_a - cutoff) / w + 0.5, 0.0, 1.0);
    if (cov <= 0.001) {
        discard;
    }
    return vec4<f32>(cov, cov, cov, cov);
}

@fragment
fn fs_mask_soft(in: VsOut) -> @location(0) vec4<f32> {
    let a = textureSample(t_part, s_part, in.uv).a * draw.fx0.x;
    if (a <= 0.002) {
        discard;
    }
    return vec4<f32>(a, a, a, a);
}

@fragment
fn fs_shadow(in: VsOut) -> @location(0) vec4<f32> {
    let tex_a = textureSample(t_part, s_part, in.uv).a;
    let mask = sample_clip_mask(in.clip_pos.xy, draw.flags.y, draw.flags.z);
    let a = tex_a * draw.fx0.x * mask;
    if (a <= 0.002) {
        discard;
    }
    return vec4<f32>(draw.shadow_col.rgb * a, a);
}

@fragment
fn fs_normal(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(t_part, s_part, in.uv);
    let mask = sample_clip_mask(in.clip_pos.xy, draw.flags.y, draw.flags.z);

    var v_fade = 1.0;
    let v_cut = draw.offset_and_clip.z;
    let v_feather = draw.offset_and_clip.w;
    if (v_feather > 0.0) {
        v_fade = smoothstep(v_cut - v_feather, v_cut + v_feather, in.uv.y);
    } else if (v_feather < 0.0) {
        let f = -v_feather;
        v_fade = 1.0 - smoothstep(v_cut - f, v_cut + f, in.uv.y);
    }

    let final_scale = draw.fx0.x * mask * v_fade;
    let out_a = tex.a * final_scale;
    if (out_a <= 0.0015) {
        discard;
    }

    var rgb = tex.rgb * final_scale * draw.multiply.rgb;
    rgb = rgb * (vec3<f32>(1.0) - draw.screen.rgb) + vec3<f32>(out_a) * draw.screen.rgb;

    let led_glow = draw.fx0.y;
    let sparkle = draw.fx0.z;
    let blush = draw.fx0.w;
    if (led_glow > 0.001 || sparkle > 0.001 || blush > 0.001) {
        let safe_a = max(out_a, 0.0001);
        var straight = rgb / safe_a;

        if (led_glow > 0.001) {
            let max_c = max(straight.r, max(straight.g, straight.b));
            let min_c = min(straight.r, min(straight.g, straight.b));
            let sat = (max_c - min_c) / max(max_c, 0.001);
            let emissive_mask = smoothstep(0.28, 0.72, max_c) * (0.35 + 0.65 * sat);
            let pulse = 0.88 + 0.12 * sin(frame.time * 3.1 + in.uv.x * 6.2831);
            let boost = led_glow * emissive_mask * pulse * 0.42;
            straight = min(straight + straight * boost + vec3<f32>(0.08, 0.14, 0.18) * boost, vec3<f32>(1.0));
        }

        if (sparkle > 0.001) {
            let shimmer = 0.82 + 0.18 * sin(frame.time * 5.2 + (in.uv.x + in.uv.y) * 9.0);
            straight = min(straight + vec3<f32>(0.22, 0.25, 0.30) * sparkle * shimmer, vec3<f32>(1.0));
        }

        if (blush > 0.001) {
            // Localize procedural fallback blush to two soft cheek ovals beneath
            // the eyes so forehead, nose bridge, and chin never flush solid pink.
            let dl = (in.uv - vec2<f32>(0.26, 0.68)) / vec2<f32>(0.13, 0.075);
            let dr = (in.uv - vec2<f32>(0.74, 0.68)) / vec2<f32>(0.13, 0.075);
            let cheek_mask = max(exp(-dot(dl, dl) * 1.8), exp(-dot(dr, dr) * 1.8));
            let blush_col = vec3<f32>(1.0, 0.46, 0.54);
            straight = mix(straight, blush_col, clamp(blush * cheek_mask * 0.34, 0.0, 0.42));
        }

        rgb = straight * out_a;
    }

    rgb = min(rgb * frame.ambient_tint.rgb, vec3<f32>(out_a));
    return vec4<f32>(rgb, out_a);
}
