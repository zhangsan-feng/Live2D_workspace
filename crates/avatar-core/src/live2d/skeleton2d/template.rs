//! Automatic anatomical 2D shared-skeleton template builder from `RigManifest` anchors.
use std::f32::consts::PI;

use super::{core::*, weights::auto_skin_for_bones};
use crate::live2d::{
    deformer::anchors::compute_unified_anchors,
    manifest::{PartBounds, RigManifest},
    roles::{PartRole, resolve_role},
};

struct RigBuilder {
    rig: SkeletonRig,
    cw: f32,
    ch: f32,
}

impl RigBuilder {
    fn new(cw: f32, ch: f32) -> Self {
        Self {
            rig: SkeletonRig::default(),
            cw: cw.max(64.0),
            ch: ch.max(64.0),
        }
    }

    fn clamp_pt(&self, p: Point) -> Point {
        [
            if p[0].is_finite() {
                p[0].clamp(0.0, self.cw)
            } else {
                self.cw * 0.5
            },
            if p[1].is_finite() {
                p[1].clamp(0.0, self.ch)
            } else {
                self.ch * 0.5
            },
        ]
    }

    #[allow(clippy::too_many_arguments)]
    fn add_bone(
        &mut self,
        name: &str,
        parent: Option<usize>,
        head: Point,
        tail: Point,
        limit: f32,
        dynamic: bool,
        radius: f32,
    ) -> Option<usize> {
        if self.rig.bones.len() >= MAX_TREE_BONES {
            return None;
        }
        let h = self.clamp_pt(head);
        let mut t = self.clamp_pt(tail);
        if length(sub(t, h)) < 1.0 {
            let dy = if h[1] + 6.0 <= self.ch { 6.0 } else { -6.0 };
            t = [h[0], (h[1] + dy).clamp(0.0, self.ch)];
        }
        let lim = limit.clamp(0.05, PI);
        let mut bone = TreeBone::new(name.to_owned(), parent, h, t);
        bone.min_angle = -lim;
        bone.max_angle = lim;
        bone.dynamic = dynamic;
        bone.radius = radius.clamp(1.0, 200.0);
        let idx = self.rig.bones.len();
        self.rig.bones.push(bone);
        Some(idx)
    }

    #[allow(clippy::too_many_arguments)]
    fn add_chain(
        &mut self,
        base_name: &str,
        parent: Option<usize>,
        start: Point,
        end: Point,
        segments: usize,
        limit: f32,
        dynamic: bool,
        radius: f32,
    ) -> Vec<usize> {
        let segs = segments.max(1);
        let s = self.clamp_pt(start);
        let e = self.clamp_pt(end);
        let mut ids = Vec::with_capacity(segs);
        let mut cur_parent = parent;
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let t1 = (i + 1) as f32 / segs as f32;
            let p0 = add(s, mul(sub(e, s), t0));
            let p1 = add(s, mul(sub(e, s), t1));
            let label = if segs == 1 {
                base_name.to_owned()
            } else {
                format!("{base_name}{}", i + 1)
            };
            let Some(id) = self.add_bone(&label, cur_parent, p0, p1, limit, dynamic, radius) else {
                break;
            };
            ids.push(id);
            cur_parent = Some(id);
        }
        ids
    }

    fn add_collider(&mut self, bone: Option<usize>, center: Point, radius: f32) {
        if self.rig.colliders.len() >= MAX_COLLIDERS {
            return;
        }
        self.rig.colliders.push(CircleCollider {
            bone,
            center: self.clamp_pt(center),
            radius: radius.clamp(2.0, self.cw.min(self.ch) * 0.4),
        });
    }
}

fn union_bounds(
    manifest: &RigManifest,
    mut pred: impl FnMut(PartRole, i8) -> bool,
) -> Option<PartBounds> {
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for p in &manifest.parts {
        let res = resolve_role(
            &p.id,
            &p.group,
            p.role.as_deref(),
            p.side.as_deref(),
            p.role_as.as_deref(),
        );
        if !pred(res.role, res.side) {
            continue;
        }
        let b = p.bounds;
        if b.w <= 0.0 || b.h <= 0.0 {
            continue;
        }
        x0 = x0.min(b.x);
        y0 = y0.min(b.y);
        x1 = x1.max(b.x + b.w);
        y1 = y1.max(b.y + b.h);
    }
    (x0 < x1 && y0 < y1).then_some(PartBounds {
        x: x0,
        y: y0,
        w: (x1 - x0).max(1.0),
        h: (y1 - y0).max(1.0),
    })
}

fn valid_anchor(p: Point, cw: f32, ch: f32) -> bool {
    valid_point(p) && p[0] > 0.5 && p[1] > 0.5 && p[0] < cw - 0.5 && p[1] < ch - 0.5
}

/// Generates an anatomically proportioned 2D shared skeleton with smooth automatic
/// layer bindings and default head/torso colliders from a `RigManifest`.
pub fn generate_default_skeleton(manifest: &RigManifest) -> SkeletonRig {
    let cw = manifest.canvas_width.max(64.0);
    let ch = manifest.canvas_height.max(64.0);
    let anchors = compute_unified_anchors(manifest);
    let mut b = RigBuilder::new(cw, ch);

    let neck = if valid_anchor([anchors.neck_base_x, anchors.neck_base_y], cw, ch) {
        [anchors.neck_base_x, anchors.neck_base_y]
    } else {
        [cw * 0.5, ch * 0.22]
    };
    let mut head_p = if valid_anchor([anchors.head_base_x, anchors.head_base_y], cw, ch) {
        [anchors.head_base_x, anchors.head_base_y]
    } else {
        [neck[0], (neck[1] - ch * 0.025).max(8.0)]
    };
    if length(sub(head_p, neck)) < 4.0 {
        head_p = [neck[0], (neck[1] - ch * 0.02).max(4.0)];
    }

    let head_h = anchors
        .face_base_bounds
        .map_or(ch * 0.14, |fb| fb.h.clamp(ch * 0.06, ch * 0.30));
    let torso_bounds = union_bounds(manifest, |r, _| {
        matches!(
            r,
            PartRole::BodyInner | PartRole::BodyGeneric | PartRole::JacketTorso
        )
    });
    let hip_y = if anchors.has_skirt_bounds && anchors.skirt_y > neck[1] + 20.0 {
        anchors.skirt_y.min(ch * 0.72)
    } else if let Some(tb) = torso_bounds {
        (tb.y + tb.h * 0.62).clamp(neck[1] + head_h * 0.8, ch * 0.72)
    } else {
        (neck[1] + head_h * 2.2).min(ch * 0.62)
    };
    let chest_y = neck[1] + (hip_y - neck[1]) * 0.45;
    let bone_r = (head_h * 0.04).clamp(3.0, 14.0);

    // 1. Core Spine & Head (static structural chain for FK/IK posing, anchored to FFD frames)
    let root = b
        .add_bone("根骨", None, [neck[0], hip_y], [neck[0], chest_y], 0.6, false, bone_r * 1.5)
        .unwrap();
    b.rig.bones[root].anchor = BoneAnchor::Body;
    let spine = b
        .add_bone("胸椎", Some(root), [neck[0], chest_y], neck, 0.6, false, bone_r * 1.4)
        .unwrap();
    let neck_bone = b
        .add_bone("颈部", Some(spine), neck, head_p, 0.7, false, bone_r)
        .unwrap();
    b.rig.bones[neck_bone].anchor = BoneAnchor::Neck;
    let head_top = [head_p[0], (head_p[1] - head_h * 0.9).max(4.0)];
    let head_bone = b
        .add_bone("头部", Some(neck_bone), head_p, head_top, 0.8, false, bone_r * 1.2)
        .unwrap();
    b.rig.bones[head_bone].anchor = BoneAnchor::Head;

    // 2. Arms (parented to spine, static for FK/IK)
    let arm_l_bounds = union_bounds(manifest, |r, s| r == PartRole::ArmLimb && s >= 0);
    let arm_r_bounds = union_bounds(manifest, |r, s| r == PartRole::ArmLimb && s < 0);
    let arm_l = arm_l_bounds.map(|ab| {
        let start = if anchors.has_arm_l && valid_anchor(anchors.arm_l_root, cw, ch) {
            anchors.arm_l_root
        } else {
            [ab.x + ab.w * 0.25, ab.y + ab.h * 0.12]
        };
        let end = [ab.x + ab.w * 0.65, ab.y + ab.h * 0.92];
        b.add_chain("左臂", Some(spine), start, end, 2, 1.9, false, bone_r)
    });
    let arm_r = arm_r_bounds.map(|ab| {
        let start = if anchors.has_arm_r && valid_anchor(anchors.arm_r_root, cw, ch) {
            anchors.arm_r_root
        } else {
            [ab.x + ab.w * 0.75, ab.y + ab.h * 0.12]
        };
        let end = [ab.x + ab.w * 0.35, ab.y + ab.h * 0.92];
        b.add_chain("右臂", Some(spine), start, end, 2, 1.9, false, bone_r)
    });

    // 3. Dynamic Hair Chains (parented to head)
    let side_hair_l = union_bounds(manifest, |r, s| r == PartRole::HairSide && s >= 0).map(|hb| {
        let start = if anchors.has_side_hair_l && valid_anchor(anchors.side_hair_l_root, cw, ch) {
            anchors.side_hair_l_root
        } else {
            [hb.x + hb.w * 0.45, hb.y + hb.h * 0.08]
        };
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.95];
        b.add_chain("左鬓发", Some(head_bone), start, end, 2, 0.38, true, bone_r)
    });
    let side_hair_r = union_bounds(manifest, |r, s| r == PartRole::HairSide && s < 0).map(|hb| {
        let start = if anchors.has_side_hair_r && valid_anchor(anchors.side_hair_r_root, cw, ch) {
            anchors.side_hair_r_root
        } else {
            [hb.x + hb.w * 0.55, hb.y + hb.h * 0.08]
        };
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.95];
        b.add_chain("右鬓发", Some(head_bone), start, end, 2, 0.38, true, bone_r)
    });
    let back_hair = union_bounds(manifest, |r, _| {
        matches!(r, PartRole::BackHairWarp | PartRole::HairBackStrand)
    })
    .map(|hb| {
        let start = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.10];
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.95];
        b.add_chain("后发", Some(head_bone), start, end, 3, 0.35, true, bone_r * 1.2)
    });
    let bangs = union_bounds(manifest, |r, _| r == PartRole::HairBangs).map(|hb| {
        let start = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.08];
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.92];
        b.add_chain("刘海", Some(head_bone), start, end, 1, 0.25, true, bone_r * 0.8)
    });
    let ahoge = union_bounds(manifest, |r, _| r == PartRole::Ahoge).map(|hb| {
        let start = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.92];
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.08];
        b.add_chain("呆毛", Some(head_bone), start, end, 1, 0.50, true, bone_r * 0.6)
    });
    let twintail_l = union_bounds(manifest, |r, s| r == PartRole::Twintail && s >= 0).map(|hb| {
        let start = [hb.x + hb.w * 0.35, hb.y + hb.h * 0.08];
        let end = [hb.x + hb.w * 0.55, hb.y + hb.h * 0.95];
        b.add_chain("左马尾", Some(head_bone), start, end, 2, 0.45, true, bone_r)
    });
    let twintail_r = union_bounds(manifest, |r, s| r == PartRole::Twintail && s < 0).map(|hb| {
        let start = [hb.x + hb.w * 0.65, hb.y + hb.h * 0.08];
        let end = [hb.x + hb.w * 0.45, hb.y + hb.h * 0.95];
        b.add_chain("右马尾", Some(head_bone), start, end, 2, 0.45, true, bone_r)
    });

    // 4. Dynamic Head Pendants (earrings / hairpin tassels with gentle gravity plumb)
    let pendant_l = union_bounds(manifest, |r, s| r == PartRole::Pendant && s >= 0).map(|pb| {
        let start = [pb.x + pb.w * 0.5, pb.y + pb.h * 0.08];
        let end = [pb.x + pb.w * 0.5, pb.y + pb.h * 0.95];
        let ids = b.add_chain("左垂饰", Some(head_bone), start, end, 1, 0.42, true, bone_r * 0.7);
        for &id in &ids {
            b.rig.bones[id].spring = BoneSpringParams {
                stiffness: 34.0,
                damping: 4.4,
                wind: 0.7,
                gravity: 10.0,
            };
        }
        ids
    });
    let pendant_r = union_bounds(manifest, |r, s| r == PartRole::Pendant && s < 0).map(|pb| {
        let start = [pb.x + pb.w * 0.5, pb.y + pb.h * 0.08];
        let end = [pb.x + pb.w * 0.5, pb.y + pb.h * 0.95];
        let ids = b.add_chain("右垂饰", Some(head_bone), start, end, 1, 0.42, true, bone_r * 0.7);
        for &id in &ids {
            b.rig.bones[id].spring = BoneSpringParams {
                stiffness: 34.0,
                damping: 4.4,
                wind: 0.7,
                gravity: 10.0,
            };
        }
        ids
    });

    // 5. Dynamic Skirt / Ribbons / Tail (parented to root)
    let skirt = anchors.has_skirt_bounds.then(|| {
        let start = [anchors.skirt_x + anchors.skirt_w * 0.5, anchors.skirt_y + anchors.skirt_h * 0.06];
        let end = [anchors.skirt_x + anchors.skirt_w * 0.5, anchors.skirt_y + anchors.skirt_h * 0.94];
        b.add_chain("裙摆", Some(root), start, end, 2, 0.32, true, bone_r * 1.4)
    });
    let ribbon_l = union_bounds(manifest, |r, s| {
        matches!(r, PartRole::Ribbon | PartRole::WaistRibbon) && s >= 0
    })
    .map(|rb| {
        let start = [rb.x + rb.w * 0.5, rb.y + rb.h * 0.08];
        let end = [rb.x + rb.w * 0.5, rb.y + rb.h * 0.95];
        b.add_chain("左飘带", Some(root), start, end, 2, 0.42, true, bone_r * 0.9)
    });
    let ribbon_r = union_bounds(manifest, |r, s| {
        matches!(r, PartRole::Ribbon | PartRole::WaistRibbon) && s < 0
    })
    .map(|rb| {
        let start = [rb.x + rb.w * 0.5, rb.y + rb.h * 0.08];
        let end = [rb.x + rb.w * 0.5, rb.y + rb.h * 0.95];
        b.add_chain("右飘带", Some(root), start, end, 2, 0.42, true, bone_r * 0.9)
    });
    let tail = union_bounds(manifest, |r, _| r == PartRole::WhaleTail).map(|tb| {
        let start = [tb.x + tb.w * 0.5, tb.y + tb.h * 0.10];
        let end = [tb.x + tb.w * 0.5, tb.y + tb.h * 0.95];
        b.add_chain("尾巴", Some(root), start, end, 3, 0.48, true, bone_r)
    });

    // 6. Default Head & Torso Circle Colliders
    let head_center = anchors.face_base_bounds.map_or(
        [head_p[0], (head_p[1] - head_h * 0.42).max(4.0)],
        |fb| [fb.x + fb.w * 0.5, fb.y + fb.h * 0.48],
    );
    b.add_collider(Some(head_bone), head_center, head_h * 0.40);
    b.add_collider(Some(spine), [neck[0], chest_y], head_h * 0.52);

    // 7. Automatic role-based layer binding
    for part in &manifest.parts {
        let res = resolve_role(
            &part.id,
            &part.group,
            part.role.as_deref(),
            part.side.as_deref(),
            part.role_as.as_deref(),
        );
        let branch: Option<&[usize]> = match res.role {
            PartRole::HairSide => {
                if res.side >= 0 {
                    side_hair_l.as_deref()
                } else {
                    side_hair_r.as_deref()
                }
            }
            PartRole::BackHairWarp | PartRole::HairBackStrand => back_hair.as_deref(),
            PartRole::HairBangs => bangs.as_deref(),
            PartRole::Ahoge => ahoge.as_deref(),
            PartRole::Twintail => {
                if res.side >= 0 {
                    twintail_l.as_deref()
                } else {
                    twintail_r.as_deref()
                }
            }
            PartRole::Pendant => {
                if res.side >= 0 {
                    pendant_l.as_deref()
                } else {
                    pendant_r.as_deref()
                }
            }
            PartRole::ArmLimb | PartRole::PropHand => {
                if res.side >= 0 {
                    arm_l.as_deref()
                } else {
                    arm_r.as_deref()
                }
            }
            PartRole::SkirtPleated | PartRole::ClothSway => skirt.as_deref(),
            PartRole::Ribbon | PartRole::WaistRibbon => {
                if res.side >= 0 {
                    ribbon_l.as_deref()
                } else {
                    ribbon_r.as_deref()
                }
            }
            PartRole::WhaleTail => tail.as_deref(),
            PartRole::PropFloat => None,
            _ => None,
        };

        let bounds = [part.bounds.x, part.bounds.y, part.bounds.w, part.bounds.h];
        let skin = if let Some(ids) = branch.filter(|ids| !ids.is_empty()) {
            auto_skin_for_bones(&b.rig, bounds, ids)
        } else {
            match res.role {
                PartRole::PropFloat => continue,
                PartRole::LowerBody => LayerSkin::rigid(root),
                PartRole::BodyInner
                | PartRole::BodyGeneric
                | PartRole::JacketTorso
                | PartRole::Strap
                | PartRole::HipPouch
                | PartRole::FallbackBody => auto_skin_for_bones(&b.rig, bounds, &[root, spine]),
                PartRole::ChestAccessory | PartRole::NeckShadow => LayerSkin::rigid(spine),
                _ => LayerSkin::rigid(head_bone),
            }
        };
        b.rig.layers.insert(part.id.clone(), skin);
    }

    b.rig
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::manifest::{PartBlendMode, PartMeta};

    fn mock_part(id: &str, group: &str, x: f32, y: f32, w: f32, h: f32) -> PartMeta {
        PartMeta {
            id: id.to_owned(),
            name: id.to_owned(),
            name_zh: id.to_owned(),
            group: group.to_owned(),
            z_index: 0.0,
            pivot: [x + w * 0.5, y + h * 0.1],
            mesh_cols: 8,
            mesh_rows: 8,
            src: String::new(),
            bounds: PartBounds { x, y, w, h },
            visible: true,
            opacity: 1.0,
            clip_by: None,
            clip_invert: false,
            mask_only: false,
            led_glow: None,
            blend: PartBlendMode::Normal,
            role: None,
            side: None,
            role_as: None,
            grip: None,
            angle_opacity: None,
            mesh: None,
            drape: None,
            follow_body: 0.0,
            hair_mode: None,
            swing: None,
        }
    }

    #[test]
    fn generates_valid_template_and_binds_semantic_branches() {
        let manifest = RigManifest {
            model_name: "fixture".into(),
            display_name: "Fixture".into(),
            canvas_width: 1530.0,
            canvas_height: 2720.0,
            head_pivot: [765.0, 520.0],
            neck_pivot: [765.0, 560.0],
            eye_l_center: [818.0, 384.0],
            eye_r_center: [712.0, 384.0],
            mouth_center: [765.0, 450.0],
            parts: vec![
                mock_part("back_hair", "hair", 300., 160., 900., 1200.),
                mock_part("body_inner", "body", 520., 520., 490., 1400.),
                mock_part("skirt_pleated", "body", 460., 1250., 610., 680.),
                mock_part("arm_L", "body", 850., 640., 220., 620.),
                mock_part("arm_R", "body", 460., 640., 220., 620.),
                mock_part("face_base", "head", 640., 280., 250., 260.),
                mock_part("hair_side_L", "hair", 820., 260., 160., 520.),
                mock_part("hair_side_R", "hair", 550., 260., 160., 520.),
                mock_part("hair_bangs", "hair", 620., 200., 290., 240.),
                mock_part("ahoge", "hair", 730., 90., 70., 120.),
                mock_part("ribbon_L", "accessory", 840., 1280., 120., 650.),
            ],
            bust: None,
            head_range: None,
            hair_hang: None,
            jaw_mesh: None,
            mouth: Default::default(),
            head9axis: None,
            blends: Vec::new(),
            glue: Vec::new(),
            arm_swing: Default::default(),
            physics: None,
            physics_fps: None,
            render: Default::default(),
            motions: Vec::new(),
            yaw_limit: 30.0,
            capabilities: Default::default(),
        };

        let rig = generate_default_skeleton(&manifest);
        assert!(rig.valid());
        assert!(rig.bones.len() >= 15 && rig.bones.len() <= MAX_TREE_BONES);
        assert_eq!(rig.layers.len(), manifest.parts.len());
        assert_eq!(rig.colliders.len(), 2);
        assert!(rig.bones.iter().any(|b| b.name.starts_with("左臂")));
        assert!(rig.bones.iter().any(|b| b.name.starts_with("后发") && b.dynamic));
        assert!(rig.bones.iter().any(|b| b.name.starts_with("裙摆") && b.dynamic));
    }
}
