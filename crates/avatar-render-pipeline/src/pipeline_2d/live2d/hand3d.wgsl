// Two-pass cel-shaded 3D anime hand shader (inspired by remlab-live2d-studio's live_gloves.js):
// - Pass 1 (vs_surface / fs_surface): depth-tested 3D mesh -> offscreen RGBA8 (coverage, shade, wrist_mask, depth)
// - Pass 2 (vs_stage / fs_stage): composite onto Live2D canvas with crisp anime outer ink,
//   depth-discontinuity finger-overlap creases, cast finger shadow, and wrist-seam feathering.

struct SurfaceUniform {
    // [x0, y0, width, height] in canvas pixels
    rect: vec4<f32>,
    // [z_near, z_far, reserved, reserved] in canvas pixel units (+Z toward camera)
    z_range: vec4<f32>,
};

@group(0) @binding(0) var<uniform> surf: SurfaceUniform;

struct SurfaceVsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) axis_mat: vec2<f32>,
};

struct SurfaceVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) axis_mat: vec2<f32>,
};

@vertex
fn vs_surface(in: SurfaceVsIn) -> SurfaceVsOut {
    let u = (in.pos.x - surf.rect.x) / max(surf.rect.z, 1.0);
    let v = (in.pos.y - surf.rect.y) / max(surf.rect.w, 1.0);
    let ndc_x = u * 2.0 - 1.0;
    let ndc_y = 1.0 - v * 2.0;

    // +Z points toward camera -> map [z_near..z_far] to [0.05..0.95] (0 = nearest).
    let z_span = max(surf.z_range.x - surf.z_range.y, 1.0);
    let z_norm = clamp((surf.z_range.x - in.pos.z) / z_span, 0.0, 1.0);
    let ndc_z = 0.05 + z_norm * 0.90;

    var out: SurfaceVsOut;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, ndc_z, 1.0);
    out.normal = in.normal;
    out.axis_mat = in.axis_mat;
    return out;
}

@fragment
fn fs_surface(
    in: SurfaceVsOut,
    @builtin(front_facing) front_facing: bool,
) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front_facing) {
        n = -n;
    }
    // Soft frontal anime key light with wide wrap so outer edges stay bright & clean
    // rather than forming heavy dark cylindrical edge shadows.
    let light_dir = normalize(vec3<f32>(-0.14, -0.22, 0.96));
    let ndl = clamp(dot(n, light_dir) * 0.42 + 0.62, 0.0, 1.0);
    // Subtle dorsal fingernail / knuckle highlight encoded into green channel
    let shade = clamp(ndl + in.axis_mat.y * 0.10, 0.0, 1.0);
    // Raw wrist->fingertip axis (0 at wrist cuff -> 1 at fingertip) drives both
    // smooth wrist seam feathering and subtle rosy fingertip blush.
    let axis = clamp(in.axis_mat.x, 0.0, 1.0);
    let depth = clamp(in.clip_pos.z, 0.0, 1.0);
    return vec4<f32>(1.0, shade, axis, depth);
}

// --- Pass 2: Stage Composite with Anime Cel-Shading & Depth-Crease Ink ---

struct FrameUniform {
    canvas_size: vec2<f32>,
    viewport_size: vec2<f32>,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    time: f32,
    ambient_tint: vec4<f32>,
    bg_params: vec4<u32>,
};

struct StageUniform {
    // [x0, y0, width, height] in canvas pixels
    rect: vec4<f32>,
    // rgb = warm base skin, a = opacity
    skin_light: vec4<f32>,
    // rgb = cel shadow skin, a = outline_radius_px (in offscreen texels)
    skin_shadow: vec4<f32>,
    // rgb = dark anime ink, a = depth_crease_scale
    ink_color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;

@group(1) @binding(0) var<uniform> stage: StageUniform;
@group(1) @binding(1) var t_surface: texture_2d<f32>;
@group(1) @binding(2) var s_surface: sampler;

struct StageVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_stage(@builtin(vertex_index) vid: u32) -> StageVsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let uv = corners[vid];
    let pos_px = stage.rect.xy + uv * stage.rect.zw;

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

    let nx = (pos_px.x / cw) * 2.0 - 1.0;
    let ny = 1.0 - (pos_px.y / ch) * 2.0;
    let ndc = vec2<f32>(
        nx * scale.x * frame.zoom + frame.pan_x,
        ny * scale.y * frame.zoom + frame.pan_y,
    );

    var out: StageVsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs_stage(in: StageVsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(t_surface, 0));
    let pixel = 1.0 / max(dims, vec2<f32>(1.0, 1.0));
    let unit = pixel * stage.skin_shadow.a;

    let p = textureSample(t_surface, s_surface, in.uv);
    let rays = array<vec2<f32>, 8>(
        vec2<f32>(1.0, 0.0),
        vec2<f32>(-1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, -1.0),
        vec2<f32>(0.707, 0.707),
        vec2<f32>(-0.707, 0.707),
        vec2<f32>(0.707, -0.707),
        vec2<f32>(-0.707, -0.707),
    );

    var edge = 0.0;
    var fold = 0.0;
    var max_wrist = p.b;
    let crease_scale = stage.ink_color.a;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let q = textureSample(t_surface, s_surface, in.uv + unit * rays[i]);
        edge = max(edge, abs(p.r - q.r));
        max_wrist = max(max_wrist, q.b);
        if (p.r > 0.5 && q.r > 0.5) {
            let dz = abs(q.a - p.a) * crease_scale;
            fold = max(fold, smoothstep(0.032, 0.072, dz));
        }
    }

    // Suppress outer cut-edge ink smoothly across the wrist base so no hard dark strokes
    // poke into the forearm or wrist ribbons.
    let wrist_ink_gate = smoothstep(0.20, 0.42, max_wrist);
    let outline = smoothstep(0.14, 0.86, edge) * wrist_ink_gate;
    let fill_alpha = p.r * smoothstep(0.02, 0.18, p.b);
    let alpha = max(fill_alpha, outline * 0.82) * stage.skin_light.a;
    if (alpha <= 0.004) {
        discard;
    }

    // Airy anime cel-shading: bright luminous edges, gentle rosy depth shadow, and
    // delicate fingertip blush matching hand-painted Live2D illustrations.
    let over = textureSample(t_surface, s_surface, in.uv - unit * vec2<f32>(1.4, 1.9));
    var cast_sh = 0.0;
    if (p.r > 0.5 && over.r > 0.5) {
        cast_sh = smoothstep(0.030, 0.075, (p.a - over.a) * crease_scale);
    }
    let cel_sh = (1.0 - smoothstep(0.36, 0.68, p.g)) * 0.44;
    let tip_blush = smoothstep(0.70, 0.98, p.b) * 0.16;
    let shadow = clamp(max(cel_sh, cast_sh * 0.40) + tip_blush, 0.0, 0.72);

    var rgb = mix(stage.skin_light.rgb, stage.skin_shadow.rgb, shadow);
    // Delicate internal finger-overlap crease line
    let crease_col = mix(stage.skin_shadow.rgb, stage.ink_color.rgb, 0.55);
    rgb = mix(rgb, crease_col, fold * 0.52 * wrist_ink_gate);
    // Fine, warm anti-aliased outer anime linework (never heavy muddy borders)
    let is_outer = select(outline * 0.68, 0.84, p.r < 0.5);
    rgb = mix(rgb, stage.ink_color.rgb, clamp(is_outer, 0.0, 0.86));
    rgb = rgb * frame.ambient_tint.rgb;

    return vec4<f32>(rgb * alpha, alpha);
}
