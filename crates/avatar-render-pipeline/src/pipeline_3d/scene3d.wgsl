struct Camera {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    projection: vec4<f32>,
    flags: vec4<f32>,
};
struct PointLight {
    position_radius: vec4<f32>,
    color_intensity: vec4<f32>,
};
struct Lights {
    ambient_color_intensity: vec4<f32>,
    key_dir_intensity: vec4<f32>,
    key_color_enabled: vec4<f32>,
    counts_pad: vec4<u32>,
    points: array<PointLight, 4>,
};
struct RenderStyle {
    // x = shading mode (0 Toon2D, 1 Standard, 2 FlatUnlit, 3 Clay)
    // y = textures_enabled (1/0), z = outline_width, w = rim_strength
    mode_flags: vec4<f32>,
    // x = toon_threshold, y = toon_softness, z = preview_2d, w = pad
    toon_params: vec4<f32>,
    shadow_tint_pad: vec4<f32>,
    outline_color_pad: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> lights: Lights;
@group(0) @binding(2) var<uniform> style: RenderStyle;
@group(1) @binding(0) var albedo: texture_2d<f32>;
@group(1) @binding(1) var albedo_sampler: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
};
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
};

fn project(world_pos: vec3<f32>) -> vec4<f32> {
    let d = world_pos - camera.eye.xyz;
    let x = dot(d, camera.right.xyz);
    let y = dot(d, camera.up.xyz);
    let z = dot(d, camera.forward.xyz);
    let n = camera.projection.z;
    let f = camera.projection.w;
    if camera.flags.x > 0.0 {
        return vec4<f32>(
            x * camera.projection.x / camera.flags.x,
            y * camera.projection.y / camera.flags.x,
            (f - z) / (f - n),
            1.0
        );
    }
    return vec4<f32>(
        x * camera.projection.x,
        y * camera.projection.y,
        n * (f - z) / (f - n),
        z
    );
}

@vertex fn vs_main(v: In) -> Out {
    var o: Out;
    o.clip = project(v.pos);
    o.pos = v.pos;
    o.normal = v.normal;
    o.color = v.color;
    o.uv = v.uv;
    return o;
}

fn outline_width(world_pos: vec3<f32>) -> f32 {
    let dist = max(length(world_pos - camera.eye.xyz), 0.15);
    return style.mode_flags.z * clamp(dist * 0.45, 0.25, 3.0);
}

@vertex fn vs_outline(v: In) -> Out {
    var o: Out;
    let width = outline_width(v.pos);
    let nrm = normalize(v.normal);
    let extruded = v.pos + nrm * width;
    o.clip = project(extruded);
    // Keep the expanded shell behind the original surface even on thin
    // overlapping meshes. Preserve its screen-space silhouette.
    let behind = project(v.pos + camera.forward.xyz * width * 2.0);
    if o.clip.w > 0.0 && behind.w > 0.0 {
        o.clip.z = behind.z / behind.w * o.clip.w;
    }
    o.pos = v.pos;
    o.normal = nrm;
    o.color = v.color;
    o.uv = v.uv;
    return o;
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let v = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    if camera.flags.y > 0.5 {
        return v;
    }
    return select(
        1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055,
        v * 12.92,
        v <= vec3<f32>(0.0031308)
    );
}

@fragment fn fs_outline(v: Out) -> @location(0) vec4<f32> {
    let base = textureSample(albedo, albedo_sampler, v.uv);
    if base.a < 0.35 {
        discard;
    }
    let ink = style.outline_color_pad.rgb * mix(vec3<f32>(1.0), base.rgb, 0.25);
    // A subpixel outline should contribute partial coverage rather than
    // an opaque dark pixel that flickers while zooming.
    let z = dot(v.pos - camera.eye.xyz, camera.forward.xyz);
    let scale = select(max(z, 0.0001), camera.flags.x, camera.flags.x > 0.0);
    let width_px = outline_width(v.pos) * camera.projection.y * camera.flags.w * 0.5 / scale;
    let coverage = smoothstep(0.2, 1.15, width_px);
    if coverage < 0.01 {
        discard;
    }
    return vec4<f32>(encode(ink) * coverage, coverage);
}

@fragment fn fs_mesh(v: Out, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let base = textureSample(albedo, albedo_sampler, v.uv);
    if base.a < 0.35 {
        discard;
    }
    let mode = style.mode_flags.x;
    let use_tex = style.mode_flags.y > 0.5;
    let normal = normalize(select(-v.normal, v.normal, front));
    let view_dir = normalize(camera.eye.xyz - v.pos);

    var surface_rgb = v.color;
    if use_tex && mode < 2.5 {
        surface_rgb = v.color * base.rgb;
    } else if mode >= 2.5 {
        surface_rgb = vec3<f32>(0.78, 0.79, 0.83);
    }

    // Mode 2: Flat unlit 2D color preview.
    if mode >= 1.5 && mode < 2.5 {
        return vec4<f32>(encode(surface_rgb), 1.0);
    }

    // Mode 0: 3D-to-2D NPR Anime Cel Shading (Toon2D).
    if mode < 0.5 {
        if lights.key_color_enabled.w <= 0.5 {
            return vec4<f32>(encode(surface_rgb), 1.0);
        }
        let key_dir = normalize(lights.key_dir_intensity.xyz);
        let ndotl = dot(normal, key_dir);
        let half_lambert = ndotl * 0.5 + 0.5;
        let threshold = clamp(style.toon_params.x, 0.05, 0.95);
        let softness = clamp(style.toon_params.y, 0.005, 0.4);
        let cel = smoothstep(threshold - softness, threshold + softness, half_lambert);

        // Luminous anime ramp in linear space: keeps skin/hair clean while preserving cel contrast.
        let amb_strength = clamp(lights.ambient_color_intensity.w, 0.20, 1.5);
        let hemi = 0.92 + 0.10 * clamp(normal.z, -1.0, 1.0);
        let shadow_col = style.shadow_tint_pad.rgb
            * mix(vec3<f32>(0.82), lights.ambient_color_intensity.rgb, 0.50)
            * (0.68 + amb_strength * 0.28)
            * hemi;
        let key_strength = clamp(lights.key_dir_intensity.w, 0.25, 2.0);
        let lit_col = mix(vec3<f32>(1.0), lights.key_color_enabled.rgb, 0.55)
            * (0.94 + key_strength * 0.22)
            * hemi;

        var toon_light = mix(shadow_col, lit_col, cel);

        // Soft anime specular/rim accent along silhouette edges.
        let fresnel = pow(clamp(1.0 - max(dot(normal, view_dir), 0.0), 0.0, 1.0), 2.6);
        let rim_mask = smoothstep(0.30, 0.76, fresnel) * smoothstep(0.08, 0.60, half_lambert);
        toon_light += lights.key_color_enabled.rgb * rim_mask * style.mode_flags.w * 0.85;

        // Cel-stepped fill/rim contribution from active point lights.
        for (var i = 0u; i < min(lights.counts_pad.x, 4u); i += 1u) {
            let p = lights.points[i];
            let d = p.position_radius.xyz - v.pos;
            let len_d = length(d);
            let att = clamp(1.0 - len_d / max(p.position_radius.w, 0.05), 0.0, 1.0);
            let p_hl = dot(normal, d / max(len_d, 0.0001)) * 0.5 + 0.5;
            let p_cel = smoothstep(0.38, 0.62, p_hl);
            toon_light += p.color_intensity.rgb * p.color_intensity.w * att * att * p_cel * 0.32;
        }
        return vec4<f32>(encode(surface_rgb * toon_light), 1.0);
    }

    // Mode 1 (Standard) & Mode 3 (Clay): studio 3-point wrap diffuse + hemisphere ambient.
    var illumination = vec3<f32>(1.0);
    if lights.key_color_enabled.w > 0.5 {
        let hemi = 0.88 + 0.14 * clamp(normal.z, -1.0, 1.0);
        illumination = lights.ambient_color_intensity.rgb * max(lights.ambient_color_intensity.w, 0.22) * 0.72 * hemi;
        let wrap_diffuse = clamp((dot(normal, normalize(lights.key_dir_intensity.xyz)) + 0.25) / 1.25, 0.0, 1.0);
        illumination += lights.key_color_enabled.rgb * lights.key_dir_intensity.w * wrap_diffuse * 0.82;
        for (var i = 0u; i < min(lights.counts_pad.x, 4u); i += 1u) {
            let p = lights.points[i];
            let d = p.position_radius.xyz - v.pos;
            let length_d = length(d);
            let a = clamp(1.0 - length_d / max(p.position_radius.w, 0.05), 0.0, 1.0);
            let p_diff = max(dot(normal, d / max(length_d, 0.0001)), 0.0);
            illumination += p.color_intensity.rgb * p.color_intensity.w * a * a * p_diff * 0.45;
        }
    }
    return vec4<f32>(encode(surface_rgb * illumination), 1.0);
}
