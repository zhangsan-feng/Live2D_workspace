//! Time-sampled node properties, affine composition, global parameter and FK channels.
use super::core::*;
use crate::live2d::{
    layer_tree::{LayerNodeKind, LayerTree2D, NodeId},
    params::Live2DParams,
    skeleton2d::{RigAnimationInputs, SkeletonRig},
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationAffine(pub [f32; 6]);
impl Default for AnimationAffine {
    fn default() -> Self {
        Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }
}
impl AnimationAffine {
    pub fn from_pose(pivot: [f32; 2], translate: [f32; 2], rotation: f32, scale: [f32; 2]) -> Self {
        let (s, c) = rotation.to_radians().sin_cos();
        let [a, b, d, e] = [c * scale[0], -s * scale[1], s * scale[0], c * scale[1]];
        Self([
            a,
            b,
            d,
            e,
            pivot[0] + translate[0] - a * pivot[0] - b * pivot[1],
            pivot[1] + translate[1] - d * pivot[0] - e * pivot[1],
        ])
    }
    pub fn point(self, p: [f32; 2]) -> [f32; 2] {
        let [a, b, c, d, x, y] = self.0;
        [a * p[0] + b * p[1] + x, c * p[0] + d * p[1] + y]
    }
    pub fn compose(self, local: Self) -> Self {
        let [a, b, c, d, x, y] = self.0;
        let [e, f, g, h, u, v] = local.0;
        Self([
            a * e + b * g,
            a * f + b * h,
            c * e + d * g,
            c * f + d * h,
            a * u + b * v + x,
            c * u + d * v + y,
        ])
    }
}

/// Resolved authored lattice with its origin and inherited strength.
#[derive(Debug, Clone)]
pub struct LocalWarpSample {
    pub node: NodeId,
    pub grid: u32,
    pub bounds: [f32; 4],
    pub warp: super::super::local_warp::LocalWarp,
    pub strength: f32,
}

#[derive(Debug, Clone)]
pub struct NodeAnimationSample {
    pub affine: AnimationAffine,
    pub opacity: f32,
    pub visible: Option<bool>,
    pub z: f32,
    pub warp: f32,
    pub bend: [f32; 2],
    pub vertex_offsets: BTreeMap<u32, [f32; 2]>,
    pub bind_offsets: BTreeMap<u32, [f32; 2]>,
    pub frame: Option<usize>,
    pub local_warps: Vec<LocalWarpSample>,
}
impl Default for NodeAnimationSample {
    fn default() -> Self {
        Self {
            affine: Default::default(),
            opacity: 1.0,
            visible: None,
            z: 0.0,
            warp: 1.0,
            bend: [0.0; 2],
            vertex_offsets: Default::default(),
            bind_offsets: Default::default(),
            frame: None,
            local_warps: Vec::new(),
        }
    }
}

impl LayerTree2D {
    pub fn animation_duration(&self) -> f32 {
        let mut duration = 0.0f32;
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            let Some(node) = self.node(id) else {
                continue;
            };
            if node.archived {
                continue;
            }
            stack.extend(node.children.iter().copied());
            if let Some(animation) = &node.capabilities.animation {
                duration = duration.max(animation.duration);
            }
        }
        duration
    }
    pub fn animation_pivot(&self, node: NodeId) -> [f32; 2] {
        let Some(n) = self.node(node) else {
            return [0.0; 2];
        };
        if let LayerNodeKind::ArtLayer { pivot, .. } = n.kind {
            return pivot;
        }
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for id in self.subtree_leaves(node) {
            if let LayerNodeKind::ArtLayer {
                bounds: [x, y, w, h],
                ..
            } = self.nodes[id].kind
            {
                lo[0] = lo[0].min(x);
                lo[1] = lo[1].min(y);
                hi[0] = hi[0].max(x + w);
                hi[1] = hi[1].max(y + h);
            }
        }
        if lo.iter().chain(&hi).all(|v| v.is_finite()) {
            [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5]
        } else {
            [0.0; 2]
        }
    }
    pub fn sample_node_animations(&self, time: f32) -> Vec<NodeAnimationSample> {
        self.sample_node_shapes(Some(time), None)
    }
    pub fn sample_node_shapes(
        &self,
        time: Option<f32>,
        params: Option<&Live2DParams>,
    ) -> Vec<NodeAnimationSample> {
        self.nodes
            .iter()
            .map(|n| {
                let mut out = NodeAnimationSample::default();
                if let Some((anim, t)) = n.capabilities.animation.as_ref().zip(time) {
                    let sample = sample_channels(anim.samples(t), anim.weight, || {
                        anim.pivot.unwrap_or_else(|| self.animation_pivot(n.id))
                    });
                    out = sample;
                }
                if let Some((binding, params)) =
                    n.capabilities.parameter_binding.as_ref().zip(params)
                {
                    let at = binding.coordinate(params, self);
                    let values = binding.sample(&at);
                    let shape =
                        sample_channels(values.iter().map(|v| (&v.target, v.value)), 1.0, || {
                            self.animation_pivot(n.id)
                        });
                    out.affine = shape.affine.compose(out.affine);
                    out.opacity *= shape.opacity;
                    out.warp *= shape.warp;
                    out.z += shape.z;
                    if shape.visible.is_some() {
                        out.visible = shape.visible;
                    }
                    for i in 0..2 {
                        out.bend[i] += shape.bend[i];
                    }
                    for (i, v) in shape.vertex_offsets {
                        let d = out.vertex_offsets.entry(i).or_default();
                        d[0] += v[0];
                        d[1] += v[1];
                    }
                    for (i, v) in shape.bind_offsets {
                        let d = out.bind_offsets.entry(i).or_default();
                        d[0] += v[0];
                        d[1] += v[1];
                    }
                }
                out
            })
            .collect()
    }

    /// Parameter tracks mix in deterministic tree order (parents before children),
    /// while bone tracks sum local angle offsets. They never mutate bind pose/config.
    pub fn animation_inputs(
        &self,
        time: f32,
        params: &mut Live2DParams,
        rig: &SkeletonRig,
    ) -> RigAnimationInputs {
        let mut offsets = RigAnimationInputs::default();
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            let Some(n) = self.node(id) else {
                continue;
            };
            if n.archived {
                continue;
            }
            stack.extend(n.children.iter().rev().copied());
            if let Some(anim) = &n.capabilities.animation {
                for (target, v) in anim.samples(time) {
                    match target {
                        AnimationTarget::Parameter(id) => {
                            let current = params.get(id);
                            let mut value = current + (v - current) * anim.weight;
                            if let Some(p) = self.parameter_spec(id) {
                                value = value.clamp(p.min, p.max);
                            }
                            params.set(id, value);
                        }
                        AnimationTarget::BoneRotation(name)
                        | AnimationTarget::BoneTranslateX(name)
                        | AnimationTarget::BoneTranslateY(name)
                        | AnimationTarget::BoneScaleX(name)
                        | AnimationTarget::BoneScaleY(name) => {
                            if let Some(i) = rig.bones.iter().position(|b| &b.name == name) {
                                let b = &mut offsets.bones[i];
                                let delta = v * anim.weight;
                                let factor = 1.0 + (v - 1.0) * anim.weight;
                                match target {
                                    AnimationTarget::BoneRotation(_) => {
                                        b.rotation += delta.to_radians()
                                    }
                                    AnimationTarget::BoneTranslateX(_) => b.translation[0] += delta,
                                    AnimationTarget::BoneTranslateY(_) => b.translation[1] += delta,
                                    AnimationTarget::BoneScaleX(_) => b.scale[0] *= factor,
                                    AnimationTarget::BoneScaleY(_) => b.scale[1] *= factor,
                                    _ => unreachable!(),
                                }
                            }
                        }
                        AnimationTarget::ConstraintMix(id) => {
                            *offsets.constraint_mixes.entry(id.clone()).or_insert(1.0) *=
                                1.0 + (v - 1.0) * anim.weight;
                        }
                        _ => {}
                    }
                }
            }
        }
        offsets
    }
}

fn sample_channels<'a>(
    channels: impl Iterator<Item = (&'a AnimationTarget, f32)>,
    w: f32,
    pivot: impl FnOnce() -> [f32; 2],
) -> NodeAnimationSample {
    let mut out = NodeAnimationSample::default();
    let (mut tr, mut rot, mut sc) = ([0.0; 2], 0.0, [1.0; 2]);
    for (target, v) in channels {
        let d = v * w;
        let mult = 1.0 + (v - 1.0) * w;
        match target {
            AnimationTarget::TranslateX => tr[0] = d,
            AnimationTarget::TranslateY => tr[1] = d,
            AnimationTarget::Rotation => rot = d,
            AnimationTarget::ScaleX => sc[0] = mult,
            AnimationTarget::ScaleY => sc[1] = mult,
            AnimationTarget::Opacity => out.opacity = mult,
            AnimationTarget::Visible if w >= 0.5 => out.visible = Some(v >= 0.5),
            AnimationTarget::DrawOrder => out.z = d,
            AnimationTarget::WarpStrength => out.warp = mult,
            AnimationTarget::MeshBendX => out.bend[0] = d,
            AnimationTarget::MeshBendY => out.bend[1] = d,
            AnimationTarget::VertexX(i) => out.vertex_offsets.entry(*i).or_default()[0] = d,
            AnimationTarget::VertexY(i) => out.vertex_offsets.entry(*i).or_default()[1] = d,
            AnimationTarget::BindVertexX(i) => out.bind_offsets.entry(*i).or_default()[0] = d,
            AnimationTarget::BindVertexY(i) => out.bind_offsets.entry(*i).or_default()[1] = d,
            AnimationTarget::Frame if w >= 0.5 => out.frame = Some(v as usize),
            _ => {}
        }
    }
    if tr != [0.0; 2] || rot != 0.0 || sc != [1.0; 2] {
        out.affine = AnimationAffine::from_pose(pivot(), tr, rot, sc);
    }
    out
}
