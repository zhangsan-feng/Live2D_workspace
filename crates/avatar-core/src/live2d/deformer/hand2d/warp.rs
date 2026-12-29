use super::{Hand, Layer, smooth};
use crate::live2d::{
    deformer::{Live2DDeformState, Live2DFrameOutput, RuntimePart},
    skeleton2d::{
        Point, SkeletonPose, SkeletonRig, add, angle_between, dot, length, mul, rotate, sub,
    },
};

#[derive(Clone, Copy)]
struct Palm {
    origin: Point,
    axis: Point,
    size: f32,
}

impl Palm {
    fn new(origin: Point, tip: Point) -> Self {
        let delta = sub(tip, origin);
        let size = length(delta);
        let axis = if size > 0.001 {
            mul(delta, 1.0 / size)
        } else {
            [0.0, 1.0]
        };
        Self {
            origin,
            axis,
            size: size.max(1.0),
        }
    }

    fn local(self, p: Point) -> Point {
        let d = sub(p, self.origin);
        [dot(d, [self.axis[1], -self.axis[0]]), dot(d, self.axis)]
    }

    fn world(self, x: f32, y: f32) -> Point {
        add(
            self.origin,
            add(mul([self.axis[1], -self.axis[0]], x), mul(self.axis, y)),
        )
    }

    fn flip(self, p: Point, hand: &Hand) -> Point {
        let [x, y] = self.local(p);
        // Keep the wrist-cuff overlap zone pinned to the forearm so turning the
        // palm never pinches a sudden notch below the cuff edge.
        let t = smooth((y - self.size * 0.10) / (self.size * 0.34));
        let edge = (hand.flip * std::f32::consts::PI).sin();
        self.world(
            x * (1.0 + (hand.width() - 1.0) * t) + y * edge * 0.05 * t,
            y + x * edge * 0.07 * t,
        )
    }
}

fn curl_at(hand: &Hand, layer: Option<&Layer>, u: f32, sign: f32) -> f32 {
    if let Some(f) = layer.and_then(|l| l.finger) {
        let value = hand.curls[f.index].value;
        return if f.paired {
            (value + hand.curls[f.index + 1].value) * 0.5
        } else {
            value
        };
    }
    let position = if sign > 0.0 { 1.0 - u } else { u };
    let index = (position * 5.0 - 0.5).clamp(0.0, 4.0);
    let i = index as usize;
    let a = hand.curls[i].value;
    a + (hand.curls[(i + 1).min(4)].value - a) * smooth(index.fract())
}

// The affine bone scale shortens the segment. Add a small perspective
// bulge along its axis, pinned at both joints so adjacent meshes meet.
fn taper_segment(part: &mut RuntimePart, segment: Palm, curl: f32) {
    if curl == 0.0 {
        return;
    }
    for xy in part.deformed_positions.chunks_exact_mut(2) {
        let [x, y] = segment.local([xy[0], xy[1]]);
        let t = (y / segment.size).clamp(0.0, 1.0);
        let depth = t * (1.0 - t) * curl;
        if depth > 0.0 {
            xy.copy_from_slice(
                &segment.world(x * (1.0 - 0.12 * depth), y - segment.size * 0.1 * depth),
            );
        }
    }
}

fn warp(
    part: &mut RuntimePart,
    hand: &Hand,
    palm: Palm,
    layer: Option<&Layer>,
    side: usize,
    palm_only: bool,
    flip_here: bool,
) {
    let sign = if side == 0 { 1.0 } else { -1.0 };
    let spread = hand.spread.value;
    let heart = if layer.is_none_or(|l| l.gesture == 0) {
        hand.heart
    } else {
        0.0
    };
    let flip = flip_here && (hand.flip != 0.0 || hand.width() != 1.0);
    if !flip
        && heart <= 0.001
        && (palm_only || (spread == 0.0 && hand.curls.iter().all(|c| c.value == 0.0)))
    {
        return;
    }
    for (xy, uv) in part
        .deformed_positions
        .chunks_exact_mut(2)
        .zip(part.uvs.chunks_exact(2))
    {
        let mut p = [xy[0], xy[1]];
        let [x, y] = palm.local(p);
        let axial = y / palm.size;
        let flex = smooth((axial - 0.32) / 0.55);
        if !palm_only && flex > 0.0 {
            let curl = curl_at(hand, layer, uv[0], sign);
            let length = (y - palm.size * 0.32).max(0.0);
            let fan = (x / palm.size * 0.95).clamp(-0.32, 0.32);
            let lateral = x + length * fan * spread * flex;
            // Integrate a smooth axial compression so the grid never folds
            // back on itself at the transition from palm to fingertips.
            let t = (length / (0.55 * palm.size)).min(1.0);
            let bent = length - 0.55 * palm.size * (t - t.powi(3) + 0.5 * t.powi(4));
            let short = (0.18 * length + 0.40 * bent) * curl;
            p = palm.world(lateral * (1.0 - 0.10 * curl * flex), y - short);
        }
        // Pronate the hanging 2D hand 180° around its longitudinal axis during
        // `ParamChestHeart` so the 4-finger arch lands on TOP of the heart and
        // the thumbs meet at the BOTTOM V-tip (matching real human anatomy).
        // Complete the wrist roll briskly around the middle of the lift so the
        // hand stays full-width during both rest and chest approach.
        if heart > 0.001 {
            let [hx, hy] = palm.local(p);
            let roll_t = smooth((heart - 0.34) / 0.32);
            let pronate = (std::f32::consts::PI * roll_t).cos();
            let mut mx = hx * pronate;
            let mut my = hy;
            let axial = (hy / palm.size).clamp(0.0, 1.2);
            // Gentle outward knuckle bow (`0.22..0.62`) + inward fingertip hook (`0.45..1.0`)
            // sculpts a rounded upper heart lobe whose tips touch at the chest centerline.
            let lobe = (axial * (1.0 - axial).max(0.0) * 4.0).powi(2);
            let arch = smooth((axial - 0.42) / 0.54);
            mx += sign * palm.size * 0.06 * lobe * heart;
            if arch > 0.0 {
                let inward = -sign * palm.size * 0.28 * arch * arch * heart;
                let tuck_y = palm.size * 0.05 * arch * arch * heart;
                mx += inward;
                my -= tuck_y;
            }
            p = palm.world(mx, my);
        }
        if flip {
            p = palm.flip(p, hand);
        }
        xy.copy_from_slice(&p);
    }
}

impl Live2DDeformState {
    pub(in super::super) fn deform_hands(&mut self) {
        let cache = &self.shared_skin_cache;
        for side in 0..2 {
            let hand = &self.hands.sides[side];
            let hand_bone = cache.bone_hand_sides[side].map(|(i, _)| &cache.rig.bones[i]);
            let arm =
                cache.bone_hand_sides[side].map(|(_, root)| self.last_anchor_frames.arms[root]);
            let common = hand_bone
                .zip(arm)
                .map(|(b, frame)| Palm::new(frame.transform(b.head), frame.transform(b.tail)));
            for layer in self.hands.layers.iter().filter(|l| l.side == side) {
                let group = self.hands.groups[side][layer.gesture];
                let index = layer.index;
                let alpha = self.hands.opacity(layer);
                let reference = &self.parts[group.wrist.unwrap()].meta;
                let origin = reference.pivot;
                let bounds = reference.bounds;
                let palm =
                    common.unwrap_or_else(|| Palm::new(origin, [origin[0], bounds.y + bounds.h]));
                let part = &mut self.parts[index];
                if !part.meta.visible {
                    continue;
                }
                part.live_opacity *= alpha;
                if let Some(frame) = arm
                    && layer.gesture != 0
                    && self.shared_skin_cache.part_arm_roots[index].is_some()
                {
                    let offset = sub(palm.origin, frame.transform(origin));
                    for p in part.deformed_positions.chunks_exact_mut(2) {
                        p[0] += offset[0];
                        p[1] += offset[1];
                    }
                }
                if let Some(bone) = layer.driven.and_then(|i| cache.rig.bones.get(i))
                    && let Some(frame) = arm
                {
                    let segment = Palm::new(frame.transform(bone.head), frame.transform(bone.tail));
                    taper_segment(part, segment, curl_at(hand, Some(layer), 0.0, 1.0));
                    continue;
                }
                // Authored replacement gestures (`open/point/fist/peace`) already contain
                // hand-painted fingers in their intended pose. Keep their original art
                // crisp without raw rectangular finger splay/squash distortion.
                let has_driven_fingers = self.hands.layers.iter().any(|l| {
                    l.side == side && l.gesture == layer.gesture && l.driven.is_some()
                });
                let preserve_art =
                    layer.driven.is_none() && (has_driven_fingers || layer.gesture >= 1);
                warp(
                    part,
                    hand,
                    palm,
                    Some(layer),
                    side,
                    preserve_art,
                    common.is_none(),
                );
            }
            // A single arm texture has no separate hand layer. Restrict the
            // deformation to its distal UV region and keep the sleeve fixed.
            if !self.hands.groups[side].iter().any(|g| g.present) {
                let prefix = if side == 0 { "arm_R" } else { "arm_L" };
                for part in &mut self.parts {
                    if part.meta.id != prefix || !part.meta.visible {
                        continue;
                    }
                    let b = part.meta.bounds;
                    let palm = common.unwrap_or_else(|| {
                        let tip = [b.x + b.w * 0.5, b.y + b.h];
                        Palm::new(
                            add(part.meta.pivot, mul(sub(tip, part.meta.pivot), 0.78)),
                            tip,
                        )
                    });
                    warp(part, hand, palm, None, side, false, true);
                }
            }
        }
    }

    pub(in super::super) fn finish_hands(
        &mut self,
        rig: &SkeletonRig,
        pose: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        self.update_arm_shadow(pose, out);
        if self.hand3d_enabled {
            self.emit_hand3d_placements(rig, pose, out);
            return;
        }
        for side in 0..2 {
            let Some((wrist, root)) = self.shared_skin_cache.bone_hand_sides[side] else {
                continue;
            };
            let frame = self.last_anchor_frames.arms[root];
            let shift = self.last_anchor_frames.body_shift;
            let project = |p| {
                let [x, y] = frame.transform(p);
                if shift.active {
                    shift.project(x, y, 1.0).0
                } else {
                    [x, y]
                }
            };
            let palm = Palm::new(project(pose[wrist].head), project(pose[wrist].tail));
            let hand = &self.hands.sides[side];
            let swap = self.arm_pose.live_wrist(side);
            let mut origin = palm.origin;
            let mut rotation = 0.0;
            let opacity = self.arm_pose.hand_opacity(side);
            if let Some(sw) = swap.filter(|sw| sw.has_open_wrist) {
                let t = smooth(sw.weight);
                origin = add(origin, mul(sub(sw.wrist, origin), t));
                rotation = angle_between(palm.axis, sw.dir) * t;
            }
            if swap.is_none() && hand.width() == 1.0 && hand.flip == 0.0 {
                continue;
            }
            for item in &mut out.draw_items {
                if item.hand3d_side != Some(side as u8) || !item.hand3d_replace {
                    continue;
                }
                item.opacity *= opacity;
                let part = &self.parts[item.part_index];
                let start = part.base_vertex_offset as usize;
                let end = start + part.base_positions.len() / 2;
                for v in &mut out.vertices[start..end] {
                    let p = if hand.flip != 0.0 || hand.width() != 1.0 {
                        palm.flip(v.position, hand)
                    } else {
                        v.position
                    };
                    v.position = add(origin, rotate(sub(p, palm.origin), rotation));
                }
            }
        }
        out.draw_items.retain(|item| item.opacity > 0.004);
    }
}
