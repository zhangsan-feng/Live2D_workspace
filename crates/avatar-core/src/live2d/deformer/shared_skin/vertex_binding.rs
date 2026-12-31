//! Compile the editable UV weight field into a sparse, per-mesh-vertex binding.
//!
//! The four paint samples can reference different bones. Keeping their union
//! avoids discontinuous influence changes when two weights cross in magnitude.
use super::Live2DVertex;
use crate::live2d::skeleton2d::{
    BoneTransform, LayerSkin, Point, SkeletonRig, add, dot, length, mul, sub,
};

struct PreparedInfluence {
    bone: usize,
    weight: f32,
    local: Point,
}

/// A compact stream in mesh vertex order. A vertex's range is bounded by two
/// consecutive offsets, so rigid vertices need only one influence and mixed
/// vertices retain every interpolated contribution.
pub(in super::super) struct PreparedVertexSkin {
    offsets: Vec<usize>,
    influences: Vec<PreparedInfluence>,
}

impl PreparedVertexSkin {
    pub(super) fn compile(
        binding: &LayerSkin,
        uvs: &[f32],
        positions: &[f32],
        rig: &SkeletonRig,
    ) -> Self {
        let count = uvs.len() / 2;
        let mut result = Self {
            offsets: Vec::with_capacity(count + 1),
            influences: Vec::with_capacity(count),
        };
        result.offsets.push(0);
        let explicit = binding
            .vertices
            .as_ref()
            .filter(|v| rig.evaluation.generic() && v.vertex_count == count);
        for (i, (uv, p)) in uvs
            .chunks_exact(2)
            .zip(positions.chunks_exact(2))
            .enumerate()
        {
            if let Some(entry) = explicit.and_then(|v| {
                v.bindings
                    .binary_search_by_key(&i, |b| b.vertex)
                    .ok()
                    .map(|j| &v.bindings[j])
            }) {
                result
                    .influences
                    .extend(entry.influences.iter().map(|v| PreparedInfluence {
                        bone: v.bone,
                        weight: v.weight,
                        local: v.local,
                    }));
                result.offsets.push(result.influences.len());
            } else {
                result.append_vertex(binding, [uv[0], uv[1]], [p[0], p[1]], rig);
            }
        }
        result
    }

    fn append_vertex(
        &mut self,
        binding: &LayerSkin,
        uv: Point,
        position: Point,
        rig: &SkeletonRig,
    ) {
        let start = self.influences.len();
        for (sample, blend) in binding.samples(uv) {
            if blend <= 0.0 {
                continue;
            }
            for influence in sample {
                let weight = influence.weight * blend;
                if weight <= 0.0 {
                    continue;
                }
                if let Some(prior) = self.influences[start..]
                    .iter_mut()
                    .find(|prior| prior.bone == influence.bone)
                {
                    prior.weight += weight;
                } else {
                    let Some(bone) = rig.bones.get(influence.bone) else {
                        continue;
                    };
                    let axis = sub(bone.tail, bone.head);
                    let axis = mul(axis, 1.0 / length(axis).max(1e-5));
                    let relative = sub(position, bone.head);
                    self.influences.push(PreparedInfluence {
                        bone: influence.bone,
                        weight,
                        local: [dot(relative, axis), dot(relative, [-axis[1], axis[0]])],
                    });
                }
            }
        }

        // Preserve intentional partial binding: the unweighted portion follows
        // the existing FFD pose. Only correct floating-point excess above one.
        let influences = &mut self.influences[start..];
        influences.sort_unstable_by_key(|entry| entry.bone);
        let total = influences.iter().map(|entry| entry.weight).sum::<f32>();
        if total > 1.0 {
            for entry in influences {
                entry.weight /= total;
            }
        }
        self.offsets.push(self.influences.len());
    }

    /// Apply the already prepared bone displacement matrices to the current
    /// FFD positions, retaining the original coordinate contract and bind pose.
    pub(super) fn apply(&self, matrices: &[[f32; 6]], vertices: &mut [Live2DVertex]) {
        for (vertex, range) in vertices.iter_mut().zip(self.offsets.windows(2)) {
            let [x, y] = vertex.position;
            let mut delta = [0.0, 0.0];
            for influence in &self.influences[range[0]..range[1]] {
                let Some(&[xx, xy, yx, yy, tx, ty]) = matrices.get(influence.bone) else {
                    continue;
                };
                delta[0] += influence.weight * (xx * x + xy * y + tx);
                delta[1] += influence.weight * (yx * x + yy * y + ty);
            }
            vertex.position = [x + delta[0], y + delta[1]];
        }
    }

    /// Bind-local points move through the full bone affine. Shape/Warp deltas
    /// are vectors in bind canvas space, not translations in posed space.
    pub(super) fn apply_local(
        &self,
        pose: &[BoneTransform],
        rest: &[f32],
        vertices: &mut [Live2DVertex],
    ) {
        for ((vertex, p), range) in vertices
            .iter_mut()
            .zip(rest.chunks_exact(2))
            .zip(self.offsets.windows(2))
        {
            let shaped = vertex.position;
            let delta = sub(shaped, [p[0], p[1]]);
            let mut sum = [0.0; 2];
            let mut total = 0.0;
            for influence in &self.influences[range[0]..range[1]] {
                let Some(bone) = pose.get(influence.bone) else {
                    continue;
                };
                let axis = bone.rest_axis;
                let vector = add(
                    mul(axis, influence.local[0]),
                    mul([-axis[1], axis[0]], influence.local[1]),
                );
                let point = add(bone.head, bone.transform_vector(add(vector, delta)));
                sum = add(sum, mul(point, influence.weight));
                total += influence.weight;
            }
            vertex.position = if total > 1.0 {
                mul(sum, 1.0 / total)
            } else {
                add(sum, mul(shaped, 1.0 - total))
            };
        }
    }
}
