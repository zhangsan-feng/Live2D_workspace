//! Mix continuous channels once, before native deformation and skeletal projection.
use avatar_core::{Live2DParams, Live2DPhysicsConfig, live2d::params::param_range};
use avatar_physics::live2d::rebound::{PoseSpring, Response};

#[cfg(test)]
mod tests;

const HEAD: [&str; 3] = ["ParamAngleX", "ParamAngleY", "ParamAngleZ"];
const BODY: [&str; 6] = [
    "ParamBodyAngleX",
    "ParamBodyAngleY",
    "ParamBodyAngleZ",
    "ParamBodyPosX",
    "ParamBodyPosY",
    "ParamBodyPosZ",
];
const LIMBS: [&str; 10] = [
    "ParamArmL",
    "ParamArmR",
    "ParamElbowL",
    "ParamElbowR",
    "ParamWristL",
    "ParamWristR",
    "ParamLegL",
    "ParamLegR",
    "ParamKneeL",
    "ParamKneeR",
];

pub(crate) fn managed(id: &str) -> bool {
    HEAD.contains(&id) || BODY.contains(&id) || LIMBS.contains(&id)
}

#[derive(Default)]
pub(crate) struct PoseRebound {
    head: PoseSpring<3>,
    body: PoseSpring<6>,
    limbs: PoseSpring<10>,
}

fn mix<const N: usize>(
    spring: &mut PoseSpring<N>,
    response: Response,
    params: &mut Live2DParams,
    ids: [&str; N],
    strength: f32,
    dt: f32,
    target: Option<[f32; N]>,
) -> [f32; N] {
    if !(0.0..=1.).contains(&strength) || strength == 0. {
        spring.reset();
        return [0.; N];
    }
    let base = ids.map(|id| params.get(id));
    spring.seed(base);
    let values = spring.step(target.unwrap_or(base), dt, ids.map(param_range), response);
    std::array::from_fn(|i| {
        let delta = (values[i] - base[i]) * strength;
        params.set(ids[i], base[i] + delta);
        delta
    })
}

impl PoseRebound {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn set_profile(&mut self, profile: avatar_physics::live2d::rebound::ReboundProfile) {
        self.head.set_profile(profile);
        self.body.set_profile(profile);
        self.limbs.set_profile(profile);
    }

    pub fn apply(
        &mut self,
        params: &mut Live2DParams,
        cfg: &Live2DPhysicsConfig,
        dt: f32,
        pointer: Option<([f32; 3], [f32; 6])>,
    ) {
        let delta = mix(
            &mut self.head,
            Response::Head,
            params,
            HEAD,
            cfg.head_rebound,
            dt,
            pointer.map(|v| v.0),
        );
        if pointer.is_some() {
            // Preserve the eye lead using the final head contribution.
            params.set(
                "ParamEyeBallX",
                params.get("ParamEyeBallX") - delta[0] * 0.80 / 30.,
            );
            params.set(
                "ParamEyeBallY",
                params.get("ParamEyeBallY") - delta[1] * 0.60 / 16.,
            );
        }
        mix(
            &mut self.body,
            Response::Torso,
            params,
            BODY,
            cfg.body_rebound,
            dt,
            pointer.map(|v| v.1),
        );
        mix(
            &mut self.limbs,
            Response::Limbs,
            params,
            LIMBS,
            cfg.limb_rebound,
            dt,
            None,
        );
    }
}
