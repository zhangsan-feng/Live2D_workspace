use super::FaceTurn;
use crate::live2d::params::Live2DParams;

const HEAD: [&str; 3] = ["ParamAngleX", "ParamAngleY", "ParamAngleZ"];
const BODY: [&str; 3] = ["ParamBodyAngleX", "ParamBodyAngleY", "ParamBodyAngleZ"];

/// Screen coordinates, Y down and Z toward the viewer. Positive pitch moves
/// forward points up. Apply pitch, yaw, then in-plane roll.
#[derive(Debug, Clone, Copy)]
pub struct Rotation(pub [[f32; 3]; 3]);

impl Rotation {
    pub fn from_degrees([yaw, pitch, roll]: [f32; 3]) -> Self {
        let (s, c) = yaw.to_radians().sin_cos();
        let (p, q) = pitch.to_radians().sin_cos();
        let (r, t) = roll.to_radians().sin_cos();
        Self([
            [t * c, t * s * p - r * q, t * s * q + r * p],
            [r * c, r * s * p + t * q, r * s * q - t * p],
            [-s, c * p, c * q],
        ])
    }

    pub fn degrees(self) -> [f32; 3] {
        let m = self.0;
        [
            (-m[2][0]).atan2(m[0][0].hypot(m[1][0])).to_degrees(),
            m[2][1].atan2(m[2][2]).to_degrees(),
            m[1][0].atan2(m[0][0]).to_degrees(),
        ]
    }

    pub fn inverse(self) -> Self {
        Self(std::array::from_fn(|i| {
            std::array::from_fn(|j| self.0[j][i])
        }))
    }

    pub fn apply(self, v: [f32; 3]) -> [f32; 3] {
        self.0
            .map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
    }

    pub fn compose(self, local: Self) -> Self {
        let cols = local.inverse().0;
        Self(cols.map(|v| self.apply(v))).inverse()
    }
}

impl FaceTurn {
    pub fn neck(&self, p: &Live2DParams) -> Rotation {
        Rotation::from_degrees(std::array::from_fn(|i| {
            p.get(BODY[i]) * self.inheritance[i]
        }))
    }

    pub fn world(&self, p: &Live2DParams) -> Rotation {
        self.neck(p)
            .compose(Rotation::from_degrees(HEAD.map(|id| p.get(id))))
    }

    /// A neck-local tilt is an in-plane rotation of the already posed face.
    /// Camera inputs have already been converted to a full local rotation.
    pub fn projection_angles(&self, p: &Live2DParams) -> [f32; 3] {
        if self.camera_input {
            return self.world(p).degrees();
        }
        let [yaw, pitch, roll] = HEAD.map(|id| p.get(id));
        let mut angles = self.neck(p)
            .compose(Rotation::from_degrees([yaw, pitch, 0.0]))
            .degrees();
        angles[2] += roll;
        angles
    }

    pub fn camera_to_neck(&self, p: &mut Live2DParams) {
        let camera = Rotation::from_degrees(HEAD.map(|id| p.get(id)));
        let local = self.neck(p).inverse().compose(camera).degrees();
        for (id, angle) in HEAD.into_iter().zip(local) {
            p.set_unclamped(id, angle);
        }
    }
}
