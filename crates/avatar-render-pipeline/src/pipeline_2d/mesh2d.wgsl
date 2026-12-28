// 2D deformable mesh + multi-map texture + real-time normal/rim lighting shader.

struct Camera2D {
    // x = aspect_x_scale, y = zoom, zw = pan_offset
    view_params: vec4<f32>,
};

struct PointLightGpu {
    position_radius: vec4<f32>,
    color_intensity: vec4<f32>,
};

struct LightUniforms {
    ambient_color_intensity: vec4<f32>,
    key_dir_intensity: vec4<f32>,
    key_color_enabled: vec4<f32>,
    counts_pad: vec4<u32>,
    point_lights: array<PointLightGpu, 4>,
};

struct Material2D {
    tint: vec4<f32>,
    emissive_normal: vec4<f32>, // xyz = emissive factor, w = normal_strength
    rim_color_strength: vec4<f32>, // xyz = rim color, w = rim_strength
    flags: vec4<u32>, // x = shading_model (0 = Unlit, 1 = Lit2D)
};

@group(0) @binding(0) var<uniform> u_camera: Camera2D;
@group(0) @binding(1) var<uniform> u_lights: LightUniforms;

@group(1) @binding(0) var t_albedo: texture_2d<f32>;
@group(1) @binding(1) var t_normal: texture_2d<f32>;
@group(1) @binding(2) var t_emissive: texture_2d<f32>;
@group(1) @binding(3) var s_linear: sampler;
@group(1) @binding(4) var<uniform> u_material: Material2D;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    let zoom = u_camera.view_params.y;
    let pan = u_camera.view_params.zw;
    let aspect_scale = u_camera.view_params.x;

    let world = in.position * zoom + pan;
    out.clip_pos = vec4<f32>(world.x * aspect_scale, world.y, 0.0, 1.0);
    out.world_pos = world;
    out.uv = in.uv;
    out.normal = in.normal;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let tex_albedo = textureSample(t_albedo, s_linear, in.uv);
    let base_rgba = tex_albedo * in.color * u_material.tint;
    let alpha = clamp(base_rgba.a, 0.0, 1.0);

    if (alpha <= 0.001) {
        discard;
    }

    let lighting_enabled = u_lights.key_color_enabled.w > 0.5 && u_material.flags.x != 0u;
    var rgb = base_rgba.rgb;

    if (lighting_enabled) {
        let map_n = textureSample(t_normal, s_linear, in.uv).xyz * 2.0 - vec3<f32>(1.0);
        let n_strength = u_material.emissive_normal.w;
        let combined_n = normalize(vec3<f32>(
            in.normal.x + map_n.x * n_strength,
            in.normal.y + map_n.y * n_strength,
            max(0.15, in.normal.z * max(0.25, map_n.z))
        ));

        // Ambient base
        var light_accum = u_lights.ambient_color_intensity.rgb * u_lights.ambient_color_intensity.w;

        // Soft wrap diffuse key light (friendly for 2D anime / Live2D shading)
        let key_dir = normalize(u_lights.key_dir_intensity.xyz);
        let wrap_ndotl = clamp((dot(combined_n, key_dir) + 0.35) / 1.35, 0.0, 1.0);
        light_accum += u_lights.key_color_enabled.rgb * (u_lights.key_dir_intensity.w * wrap_ndotl);

        // Local point lights (stream atmosphere / cursor lights)
        let point_count = min(u_lights.counts_pad.x, 4u);
        let frag_pos = vec3<f32>(in.world_pos, 0.0);
        for (var i: u32 = 0u; i < point_count; i = i + 1u) {
            let pl = u_lights.point_lights[i];
            let to_light = pl.position_radius.xyz - frag_pos;
            let dist = length(to_light);
            let radius = max(pl.position_radius.w, 0.05);
            let atten = clamp(1.0 - dist / radius, 0.0, 1.0);
            let falloff = atten * atten;
            let dir = to_light / max(dist, 0.0001);
            let p_ndotl = clamp((dot(combined_n, dir) + 0.25) / 1.25, 0.0, 1.0);
            light_accum += pl.color_intensity.rgb * (pl.color_intensity.w * falloff * p_ndotl);
        }

        // View-facing Fresnel rim highlight
        let view_dir = vec3<f32>(0.0, 0.0, 1.0);
        let rim = pow(clamp(1.0 - dot(combined_n, view_dir), 0.0, 1.0), 2.4);
        let rim_contrib = u_material.rim_color_strength.rgb * (rim * u_material.rim_color_strength.w);

        rgb = base_rgba.rgb * light_accum + rim_contrib;
    }

    let emissive_sample = textureSample(t_emissive, s_linear, in.uv).rgb;
    rgb += emissive_sample + u_material.emissive_normal.xyz * base_rgba.rgb;

    // Premultiplied alpha output expected by `nsh-gpu` compositor.
    return vec4<f32>(rgb * alpha, alpha);
}
