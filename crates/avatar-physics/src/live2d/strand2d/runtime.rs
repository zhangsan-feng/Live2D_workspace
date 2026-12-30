use super::{Anchor, Pendulum};
use avatar_core::live2d::{
    deformer::{
        anchors::{UnifiedAnchors, compute_unified_anchors},
        kinematics::FrameKinematics,
    },
    manifest::{PhysicsChainSpec, RigManifest},
    params::Live2DParams,
    strand::{Channel, StrandSpec},
};
use std::sync::Arc;

struct Active {
    chain: PhysicsChainSpec,
    solver: Pendulum,
}

#[derive(Default)]
pub(in crate::live2d) struct Strands {
    active: Vec<Active>,
    geometry: Option<(Arc<RigManifest>, UnifiedAnchors)>,
    turn_enabled: bool,
}

impl Strands {
    pub fn configure(&mut self, rig: Option<Arc<RigManifest>>) {
        self.geometry = rig.map(|rig| {
            let anchors = compute_unified_anchors(&rig);
            (rig, anchors)
        });
        self.reset();
    }

    pub fn set(&mut self, chains: &[PhysicsChainSpec]) {
        self.active = chains
            .iter()
            .filter_map(|chain| {
                Some(Active {
                    solver: Pendulum::new(chain.strand.clone()?),
                    chain: chain.clone(),
                })
            })
            .collect();
    }

    pub fn reset(&mut self) {
        for active in &mut self.active {
            active.solver.reset();
        }
    }

    pub fn update(&mut self, dt: f32, params: &mut Live2DParams, enabled: bool) {
        params.strands.clear();
        if self.active.is_empty() {
            return;
        }
        if !enabled {
            self.reset();
            for active in &self.active {
                for out in &active.chain.outputs {
                    params.set(&out.param, 0.);
                }
            }
            return;
        }
        let mut frame = self.geometry.as_ref().map(|(rig, anchors)| {
            let mut kin =
                FrameKinematics::prepare(params, rig, anchors, 0., self.turn_enabled, false, false);
            kin.body_shift.z = 0.;
            kin.body_shift.active =
                kin.body_shift.x.abs() > 1e-5 || kin.body_shift.y.abs() > 1e-5;
            kin
        });
        for active in &mut self.active {
            let spec = active.chain.strand.as_ref().unwrap();
            let anchor = match &mut frame {
                Some(kin) => projected_anchor(kin, spec),
                None => {
                    // Standalone chains use the model origin as their pivot.
                    let rotation =
                        avatar_core::live2d::head_turn::FaceTurn::default().world(params);
                    let [x, y, _] = rotation.apply([spec.anchor[0], spec.anchor[1], 0.]);
                    Anchor {
                        position: [
                            x + params.get("ParamBodyPosX"),
                            y + params.get("ParamBodyPosY"),
                        ],
                        angle: rotation.degrees()[2].to_radians(),
                    }
                }
            };
            active.solver.advance(dt, anchor);
            let mut motion = active.solver.motion();
            for offset in &mut motion.offsets {
                *offset = offset.map(|n| n * active.chain.mix);
            }
            for (i, (out, channel)) in active.chain.outputs.iter().zip(&spec.channels).enumerate() {
                let value = match *channel {
                    Channel::X(i) => motion.offsets[i][0],
                    Channel::Y => motion.offsets.last().unwrap()[1],
                    Channel::Compression => motion.compression,
                };
                let limit = out.clamp.unwrap_or(f32::MAX);
                let scale = spec.output_scales.get(i).copied().unwrap_or(1.);
                params.set(&out.param, (value * scale).clamp(-limit, limit));
            }
            params.strands.insert(active.chain.id.clone(), motion);
        }
    }

    pub fn set_turn(&mut self, enabled: bool) {
        self.turn_enabled = enabled;
    }
}

fn projected_anchor(kin: &mut FrameKinematics, spec: &StrandSpec) -> Anchor {
    kin.depth = Some(spec.depth);
    let (root, angle) = kin.strand_root(spec.anchor, spec.rest[0]);
    let position = kin.body_shift.project(root[0], root[1], 1.).0;
    Anchor { position, angle }
}
