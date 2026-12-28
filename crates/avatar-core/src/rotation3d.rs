//! Unit quaternion operations shared by pose editing and IK.
pub type Quat = [f32; 4];
pub fn normalize(q: Quat) -> Quat {
    let n = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if n > 1e-8 && n.is_finite() {
        q.map(|v| v / n)
    } else {
        [0., 0., 0., 1.]
    }
}
pub fn mul([x, y, z, w]: Quat, [a, b, c, d]: Quat) -> Quat {
    normalize([
        w * a + x * d + y * c - z * b,
        w * b - x * c + y * d + z * a,
        w * c + x * b - y * a + z * d,
        w * d - x * a - y * b - z * c,
    ])
}
pub fn inverse([x, y, z, w]: Quat) -> Quat {
    [-x, -y, -z, w]
}
pub fn axis_angle(axis: [f32; 3], angle: f32) -> Quat {
    let (s, c) = (angle * 0.5).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}
pub fn from_euler_rad([x, y, z]: [f32; 3]) -> Quat {
    mul(
        axis_angle([0., 0., 1.], z),
        mul(axis_angle([0., 1., 0.], y), axis_angle([1., 0., 0.], x)),
    )
}
pub fn from_euler_deg(e: [f32; 3]) -> Quat {
    from_euler_rad(e.map(f32::to_radians))
}
pub fn to_euler_rad([x, y, z, w]: Quat) -> [f32; 3] {
    [
        (2. * (w * x + y * z)).atan2(1. - 2. * (x * x + y * y)),
        (2. * (w * y - z * x)).clamp(-1., 1.).asin(),
        (2. * (w * z + x * y)).atan2(1. - 2. * (y * y + z * z)),
    ]
}
