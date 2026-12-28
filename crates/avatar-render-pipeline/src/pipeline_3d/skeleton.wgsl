struct Camera {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    projection: vec4<f32>,
    flags: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct BoneIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec3<f32>,
};
struct BoneOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex fn vs_bone(v: BoneIn) -> BoneOut {
    let d = v.pos - camera.eye.xyz;
    let x = dot(d, camera.right.xyz);
    let y = dot(d, camera.up.xyz);
    let z = dot(d, camera.forward.xyz);
    let n = camera.projection.z;
    let f = camera.projection.w;
    var clip: vec4<f32>;
    if camera.flags.x > 0.0 {
        clip = vec4<f32>(
            x * camera.projection.x / camera.flags.x,
            y * camera.projection.y / camera.flags.x,
            (f - z) / (f - n),
            1.0
        );
    } else {
        clip = vec4<f32>(
            x * camera.projection.x,
            y * camera.projection.y,
            n * (f - z) / (f - n),
            z
        );
    }
    return BoneOut(clip, v.color);
}

@fragment fn fs_bone(v: BoneOut) -> @location(0) vec4<f32> {
    return vec4<f32>(v.color, 1.0);
}
