//! Shared 3D camera uniform for reverse-Z mesh, grid and overlay projection.
use super::vec4;
use avatar_core::scene3d::OrbitCamera;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Camera {
    pub(super) eye: [f32; 4],
    pub(super) right: [f32; 4],
    pub(super) up: [f32; 4],
    pub(super) forward: [f32; 4],
    pub(super) projection: [f32; 4],
    pub(super) flags: [f32; 4],
}

pub(super) fn pack_camera(camera: OrbitCamera, aspect: f32, is_srgb: bool, height: u32) -> Camera {
    let (eye, right, up, forward) = camera.basis();
    let far = (camera.distance * 100.).max(100.);
    let near = if camera.orthographic {
        -(camera.distance * 50.).max(50.)
    } else {
        (camera.distance * 0.001).max(0.0001)
    };
    let f = 2.4142136;
    Camera {
        eye: vec4(eye, 0.),
        right: vec4(right, 0.),
        up: vec4(up, 0.),
        forward: vec4(forward, 0.),
        projection: [f / aspect.max(0.01), f, near, far],
        flags: [
            if camera.orthographic {
                camera.distance
            } else {
                0.
            },
            if is_srgb { 1. } else { 0. },
            camera.distance,
            height.max(1) as f32,
        ],
    }
}
