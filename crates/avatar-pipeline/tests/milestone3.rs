//! Milestone 3 acceptance tests for Qingxiao (048bd674):
//! 300-pose 9-axis × blink matrix, full 54-layer hair ownership & keep-out protection,
//! multi-strand S-wave, and 330-part sustained frame-budget profiling.

use std::{collections::HashSet, sync::Arc, time::Instant};

use avatar_animation::Live2DRuntimeDriver;
use avatar_core::{
    Live2DTrackingMode, SceneState,
    live2d::{
        Live2DDeformState, Live2DFrameOutput, Live2DParams, RigManifest,
        deformer::anchors::{BustMode, build_part_mesh},
        grip_glue::sample_grid,
        roles::PartRole,
    },
};
use avatar_render_pipeline::{Live2DRigRuntimeMeta, SharedLive2DRigHandle};

fn qingxiao_rig() -> RigManifest {
    static RIG: std::sync::OnceLock<RigManifest> = std::sync::OnceLock::new();
    RIG.get_or_init(|| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json",
        );
        let asset = avatar_asset::live2d::load_live2d_rig_from_path(path).unwrap();
        assert!(asset.manifest.face_turn.profile.is_some());
        asset.manifest
    }).clone()
}

fn make_driver(rig: &RigManifest) -> Live2DRuntimeDriver {
    let slot = SharedLive2DRigHandle::default();
    {
        let mut data = slot.lock().unwrap();
        data.revision = 1;
        data.runtime_meta = Some(Live2DRigRuntimeMeta {
            physics: rig.physics.clone(),
            strand_geometry: Some(Arc::new(rig.clone())),
            physics_fps: rig.physics_fps,
            hair_physics: rig.render.hair_physics,
            head_range: rig.head_range,
            rebound_profile: rig.render.rebound_profile,
            yaw_limit: rig.yaw_limit,
            face_turn: rig.face_turn.clone(),
            motions: rig.motions.clone(),
        });
    }
    Live2DRuntimeDriver::new(slot)
}

fn manual_scene() -> SceneState {
    let mut scene = SceneState::default();
    scene.enable_physics = true;
    scene.live2d.tracking_mode = Live2DTrackingMode::Manual;
    scene.live2d.physics.breath_enabled = false;
    scene.live2d.physics.auto_blink = false;
    scene
}

fn has_flipped_triangle(
    indices: &[u32],
    frame: &Live2DFrameOutput,
    index_start: u32,
    index_count: u32,
    rest_sign: f32,
) -> bool {
    let start = index_start as usize;
    let slice = &indices[start..start + index_count as usize];
    for tri in slice.chunks_exact(3) {
        let a = frame.vertices[tri[0] as usize].position;
        let b = frame.vertices[tri[1] as usize].position;
        let c = frame.vertices[tri[2] as usize].position;
        let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area2 * rest_sign < -1e-2 {
            return true;
        }
    }
    false
}

#[test]
fn matrix_300_poses_clean() {
    let rig = qingxiao_rig();
    let mut state = Live2DDeformState::new(rig.clone());
    let indices = state.static_indices().to_vec();
    let mut frame = Live2DFrameOutput::default();
    let mut p = Live2DParams::default();

    let checked_ids: HashSet<&str> = [
        "face_base",
        "eye_R_lashes_upper",
        "eye_L_lashes_upper",
        "eye_R_closed",
        "eye_L_closed",
        "brow_R",
        "brow_L",
    ]
    .into_iter()
    .collect();
    let optical_ids: HashSet<&str> = [
        "eye_R_iris",
        "eye_L_iris",
        "eye_R_highlight_main",
        "eye_L_highlight_main",
        "eye_R_highlight_sub",
        "eye_L_highlight_sub",
    ]
    .into_iter()
    .collect();

    // Determine rest triangle orientation per checked part (sampling both open and closed neutral).
    let mut rest_signs = vec![0.0f32; rig.parts.len()];
    for eye_open in [1.0, 0.0] {
        p.apply_patch(&[("ParamEyeLOpen", eye_open), ("ParamEyeROpen", eye_open)]);
        state.evaluate(&p, 0., true, &[], &mut frame);
        for item in &frame.draw_items {
            let id = rig.parts[item.part_index].id.as_str();
            if checked_ids.contains(id) && rest_signs[item.part_index] == 0.0 && item.index_count >= 3 {
                let s = item.index_start as usize;
                let a = frame.vertices[indices[s] as usize].position;
                let b = frame.vertices[indices[s + 1] as usize].position;
                let c = frame.vertices[indices[s + 2] as usize].position;
                let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                if area2.abs() > 1e-4 {
                    rest_signs[item.part_index] = area2.signum();
                }
            }
        }
    }
    for s in &mut rest_signs {
        if *s == 0.0 {
            *s = 1.0;
        }
    }

    // Prepare pendant/target mesh pairs to verify zero grip detachment.
    let grip_pairs = [
        ("earring_R", "ear_R"),
        ("earring_L", "ear_L"),
        ("hairpin_ribbon_R", "butterfly_R"),
        ("hairpin_ribbon_L", "butterfly_L"),
    ];
    let grip_meshes: Vec<_> = grip_pairs
        .iter()
        .map(|(child, parent)| {
            let ci = rig.parts.iter().position(|pt| pt.id == *child).unwrap();
            let pi = rig.parts.iter().position(|pt| pt.id == *parent).unwrap();
            let cm = build_part_mesh(&rig.parts[ci], PartRole::Pendant, BustMode::None, None, false);
            let pm = build_part_mesh(&rig.parts[pi], PartRole::Ear, BustMode::None, None, true);
            let at = rig.parts[ci].grip.as_ref().unwrap().at;
            (ci, pi, cm, pm, at)
        })
        .collect();

    let mut poses = 0usize;
    let mut max_grip_err = 0.0f32;
    for &yaw in &[-30.0, -15.0, 0.0, 15.0, 30.0] {
        for &pitch in &[-30.0, -15.0, 0.0, 15.0, 30.0] {
            for &roll in &[-20.0, 0.0, 20.0] {
                for &(eye_open, smile) in &[(1.0, 0.0), (0.45, 0.0), (0.0, 0.0), (0.0, 1.0)] {
                    p.apply_patch(&[
                        ("ParamAngleX", yaw),
                        ("ParamAngleY", pitch),
                        ("ParamAngleZ", roll),
                        ("ParamEyeLOpen", eye_open),
                        ("ParamEyeROpen", eye_open),
                        ("ParamEyeLSmile", smile),
                        ("ParamEyeRSmile", smile),
                    ]);
                    state.evaluate(&p, poses as f32 * 0.016, true, &[], &mut frame);
                    poses += 1;

                    assert!(
                        frame
                            .vertices
                            .iter()
                            .all(|v| v.position[0].is_finite() && v.position[1].is_finite()),
                        "non-finite vertex at yaw={yaw} pitch={pitch} roll={roll} open={eye_open}"
                    );

                    for item in &frame.draw_items {
                        let id = rig.parts[item.part_index].id.as_str();
                        if eye_open == 0.0 && optical_ids.contains(id) {
                            panic!("optical layer {id} leaked while eye closed at yaw={yaw} pitch={pitch}");
                        }
                        if checked_ids.contains(id)
                            && item.opacity > 0.05
                            && has_flipped_triangle(
                                &indices,
                                &frame,
                                item.index_start,
                                item.index_count,
                                rest_signs[item.part_index],
                            )
                        {
                            panic!(
                                "flipped triangle on {id} at yaw={yaw} pitch={pitch} roll={roll} open={eye_open} smile={smile}"
                            );
                        }
                    }

                    // Ensure eyes and mouth stay strictly contained inside face_base
                    // (guards against mismatched legacy/v2 head coordinate frames).
                    let part_x_bounds = |id: &str| -> Option<(f32, f32)> {
                        let pidx = rig.parts.iter().position(|pt| pt.id == id)?;
                        let draw = frame.draw_items.iter().find(|d| d.part_index == pidx)?;
                        let s = draw.index_start as usize;
                        let mut lo = f32::INFINITY;
                        let mut hi = f32::NEG_INFINITY;
                        for &vi in &indices[s..s + draw.index_count as usize] {
                            let vx = frame.vertices[vi as usize].position[0];
                            lo = lo.min(vx);
                            hi = hi.max(vx);
                        }
                        Some((lo, hi))
                    };
                    if let Some((face_lo, face_hi)) = part_x_bounds("face_base") {
                        for feat in ["eye_R_sclera", "eye_L_sclera", "mouth_closed"] {
                            if let Some((flo, fhi)) = part_x_bounds(feat) {
                                let cx = 0.5 * (flo + fhi);
                                assert!(
                                    cx > face_lo && cx < face_hi,
                                    "{feat} center x={cx:.1} escaped face_base [{face_lo:.1}, {face_hi:.1}] at yaw={yaw} pitch={pitch} roll={roll}"
                                );
                            }
                        }
                    }

                    for (ci, pi, cm, pm, at) in &grip_meshes {
                        let sample = |idx: usize, grid: &avatar_core::live2d::grip_glue::PartGridMeta, n: usize| {
                            let draw = frame.draw_items.iter().find(|d| d.part_index == idx).unwrap();
                            let start = draw.index_start as usize;
                            let base = *indices[start..start + draw.index_count as usize]
                                .iter()
                                .min()
                                .unwrap() as usize;
                            let flat: Vec<f32> = frame.vertices[base..base + n]
                                .iter()
                                .flat_map(|v| v.position)
                                .collect();
                            sample_grid(grid, &flat, at[0], at[1])
                        };
                        let c_pt = sample(*ci, &cm.grid, cm.base_positions.len() / 2);
                        let p_pt = sample(*pi, &pm.grid, pm.base_positions.len() / 2);
                        max_grip_err = max_grip_err.max((c_pt[0] - p_pt[0]).hypot(c_pt[1] - p_pt[1]));
                    }
                }
            }
        }
    }
    assert_eq!(poses, 300);
    println!("M3 300-pose matrix passed; max pendant grip error = {max_grip_err:.4} px");
    assert!(max_grip_err < 0.5, "pendant grip detached: {max_grip_err} px");
}

#[test]
fn full_hair_ownership_swave_and_keepout() {
    let rig = qingxiao_rig();
    let chains = rig.physics.as_ref().unwrap();
    let strand_ids: HashSet<&str> = chains
        .iter()
        .filter(|c| c.strand.is_some())
        .map(|c| c.id.as_str())
        .collect();

    // Verify all 54 hair layers & 20 pendant layers have unambiguous single ownership.
    let hair_parts: Vec<_> = rig.parts.iter().filter(|p| p.group == "hair").collect();
    assert_eq!(hair_parts.len(), 54);
    for hp in &hair_parts {
        let has_strand = hp.turn.strand.as_deref().is_some_and(|s| strand_ids.contains(s));
        let is_tuft = hp.hair_mode.as_deref() == Some("tuft");
        assert!(
            has_strand ^ is_tuft,
            "hair part {} must have exactly one motion owner (strand={:?}, hair_mode={:?})",
            hp.id,
            hp.turn.strand,
            hp.hair_mode
        );
    }
    let pendant_parts: Vec<_> = rig
        .parts
        .iter()
        .filter(|p| p.role.as_deref() == Some("pendant"))
        .collect();
    assert_eq!(pendant_parts.len(), 20);
    for pp in &pendant_parts {
        let sid = pp.turn.strand.as_deref().expect("pendant must bind a 2D strand");
        assert!(strand_ids.contains(sid), "unknown strand {sid} on {}", pp.id);
    }

    // Run violent head-shake + abrupt stop to verify S-wave, keep-out protection, and fixed pendant lengths.
    let mut runtime = make_driver(&rig);
    let mut scene = manual_scene();
    let mut reverse_back = false;
    let mut reverse_side_r = false;
    let mut reverse_side_l = false;
    let mut max_fixed_len_err = 0.0f32;
    let mut cheek_keepout_violations = 0usize;

    let cheek_r_part = rig.parts.iter().find(|p| p.id == "hair_cheek_R").unwrap();
    let cheek_l_part = rig.parts.iter().find(|p| p.id == "hair_cheek_L").unwrap();
    let cheek_r_mesh = build_part_mesh(cheek_r_part, PartRole::HairSide, BustMode::None, None, false);
    let cheek_l_mesh = build_part_mesh(cheek_l_part, PartRole::HairSide, BustMode::None, None, false);

    let dt = 1.0 / 120.0;
    for step in 0..=300 {
        let t = step as f32 * dt;
        let yaw = if t < 0.25 {
            28.0 * (t / 0.25)
        } else if t < 0.55 {
            28.0 - 56.0 * ((t - 0.25) / 0.30)
        } else if t < 0.80 {
            -28.0 + 28.0 * ((t - 0.55) / 0.25)
        } else {
            0.0
        };
        scene.live2d.manual_params.set("ParamAngleX", yaw);
        runtime.step(dt, &mut scene);

        let strands = &scene.live2d.params.strands;
        let check_rev = |id: &str| {
            let m = &strands[id];
            let last = m.offsets.len() - 2;
            let d0 = m.offsets[1][0] - m.offsets[0][0];
            let dn = m.offsets[last + 1][0] - m.offsets[last][0];
            t > 0.30 && d0 * dn < -0.05
        };
        reverse_back |= check_rev("hair_back");
        reverse_side_r |= check_rev("hair_side");
        reverse_side_l |= check_rev("hair_side_L");

        // Fixed-length pendant length integrity
        for pid in ["head_pendant", "earring_L", "hairpin_ribbon_R", "hairpin_ribbon_L"] {
            let m = &strands[pid];
            assert_eq!(m.compression, 0.0, "{pid} must remain fixed-length");
            for (seg, win) in m.rest.iter().zip(m.offsets.windows(2)) {
                let x = seg[0] + win[1][0] - win[0][0];
                let y = seg[1] + win[1][1] - win[0][1];
                max_fixed_len_err =
                    max_fixed_len_err.max((x.hypot(y) / seg[0].hypot(seg[1]) - 1.0).abs());
            }
        }

        // Cheek wisp keep-out protection check (rest-outside vertices must stay outside keep-out ellipses)
        for (sid, mesh) in [("hair_cheek_R", &cheek_r_mesh), ("hair_cheek_L", &cheek_l_mesh)] {
            let m = &strands[sid];
            assert!(!m.keep_out.is_empty());
            for xy in mesh.base_positions.chunks_exact(2) {
                let rest = [xy[0], xy[1]];
                let [dx, dy] = m.offset(rest);
                let clamped = m.apply_keep_out(rest, [rest[0] + dx, rest[1] + dy]);
                for zone in &m.keep_out {
                    if !zone.contains(rest) && zone.contains(clamped) {
                        cheek_keepout_violations += 1;
                    }
                }
            }
        }
    }

    println!(
        "M3 hair audit: 54/54 hair, 20/20 pendants, S-wave(back={reverse_back}, sideR={reverse_side_r}, sideL={reverse_side_l}), fixed_len_err={max_fixed_len_err:.5}, keepout_violations={cheek_keepout_violations}"
    );
    assert!(reverse_back && reverse_side_r && reverse_side_l);
    assert!(max_fixed_len_err <= 0.01);
    assert_eq!(cheek_keepout_violations, 0);
}

#[test]
fn sustained_330_part_budget() {
    let rig = qingxiao_rig();
    assert_eq!(rig.parts.len(), 330);
    let mut runtime = make_driver(&rig);
    let mut state = Live2DDeformState::new(rig);
    let mut scene = manual_scene();
    scene.live2d.physics.breath_enabled = true;
    scene.live2d.physics.auto_blink = true;
    let mut frame = Live2DFrameOutput::default();

    let mut phys_us = Vec::with_capacity(360);
    let mut deform_us = Vec::with_capacity(360);
    let dt = 1.0 / 120.0;
    for i in 0..360 {
        let t = i as f32 * dt;
        scene.live2d.manual_params.apply_patch(&[
            ("ParamAngleX", 22.0 * (t * 2.4).sin()),
            ("ParamAngleY", 14.0 * (t * 1.7).cos()),
            ("ParamAngleZ", 8.0 * (t * 1.1).sin()),
        ]);
        let t0 = Instant::now();
        runtime.step(dt, &mut scene);
        phys_us.push(t0.elapsed().as_micros());

        let t1 = Instant::now();
        state.evaluate(&scene.live2d.params, t, true, &[], &mut frame);
        deform_us.push(t1.elapsed().as_micros());
    }
    phys_us.sort_unstable();
    deform_us.sort_unstable();
    let p95 = |v: &[u128]| v[(v.len() * 95) / 100] as f64 / 1000.0;
    println!(
        "M3 sustained 330-part (360 frames): physics P95 = {:.3} ms, deform P95 = {:.3} ms",
        p95(&phys_us),
        p95(&deform_us)
    );
    assert!(frame.draw_items.len() > 200);
    assert!(frame.vertices.iter().all(|v| v.position[0].is_finite() && v.position[1].is_finite()));
}

#[test]
fn roll_rigidly_rotates_all_face_layers_after_xy_projection() {
    for version in [1, 2] {
        let mut rig = qingxiao_rig();
        rig.face_turn.version = version;
        if version == 1 {
            rig.face_turn.profile = None;
        }
        check_rigid_roll(rig);
    }
}

fn check_rigid_roll(mut rig: RigManifest) {
    // Keep the frontal nose visible at large yaw so its vertices can be compared.
    rig.parts.iter_mut().find(|part| part.id == "nose").unwrap().angle_opacity = None;
    let mut state = Live2DDeformState::new(rig.clone());
    let mut frame = Live2DFrameOutput::default();
    let mut p = Live2DParams::default();
    let range = rig.head_range.unwrap_or_default();
    p.apply_patch(&[("ParamEyeLOpen", 1.0), ("ParamEyeROpen", 1.0), ("ParamMouthOpenY", 0.0)]);
    for (yaw, pitch) in [(0.0, 0.0), (-25.0, 18.0), (25.0, -18.0)] {
        p.apply_patch(&[("ParamBodyAngleX", 9.0), ("ParamBodyAngleY", -6.0), ("ParamBodyAngleZ", 8.0)]);
        p.apply_patch(&[("ParamAngleX", yaw), ("ParamAngleY", pitch), ("ParamAngleZ", 0.0)]);
        state.evaluate(&p, 0.0, true, &[], &mut frame);
        let mut indices = Vec::new();
        for id in ["face_base", "eye_L_sclera", "eye_R_sclera", "eye_L_iris", "eye_R_iris", "brow_L", "brow_R", "nose", "mouth_closed"] {
            let draw = frame.draw_items.iter().find(|d| rig.parts[d.part_index].id == id)
                .unwrap_or_else(|| panic!("missing face layer {id}"));
            let start = draw.index_start as usize;
            indices.extend_from_slice(&state.static_indices()[start..start + draw.index_count as usize]);
        }
        let rest: Vec<_> = indices.iter().map(|&i| frame.vertices[i as usize].position).collect();
        for roll in [-30.0, 30.0] {
            p.set("ParamAngleZ", roll);
            state.evaluate(&p, 0.0, true, &[], &mut frame);
            let (sin, cos) = (roll * range.z).to_radians().sin_cos();
            let [ox, oy] = rest[0];
            let [tx, ty] = frame.vertices[indices[0] as usize].position;
            for (&index, &[x, y]) in indices.iter().zip(&rest) {
                let [u, v] = frame.vertices[index as usize].position;
                let dx = x - ox;
                let dy = y - oy;
                let error = (u - tx - dx * cos + dy * sin).hypot(v - ty - dx * sin - dy * cos);
                assert!(error < 0.001, "vertex {index}, pose {yaw}/{pitch}/{roll}, error {error}");
            }
        }
    }
}

#[test]
fn scalp_contact_and_accessory_roots_at_extreme_turns() {
    use avatar_core::live2d::deformer::{anchors::compute_unified_anchors, kinematics::FrameKinematics};
    let rig = qingxiao_rig();
    let anchors = compute_unified_anchors(&rig);
    let mut state = Live2DDeformState::new(rig.clone());
    let mut frame = Live2DFrameOutput::default();
    let mut p = Live2DParams::default();
    let mut gap = 0.0f32;
    let mut accessory_error = 0.0f32;
    let mut tip_motion = 0.0f32;
    let layers = [
        ("face_base", PartRole::FaceBase),
        ("hair_bangs", PartRole::HairBangs),
        ("cat_ear_L", PartRole::CatEar),
        ("butterfly_L", PartRole::Butterfly),
    ].map(|(id, role)| {
        let index = rig.parts.iter().position(|part| part.id == id).unwrap();
        let mesh = if role == PartRole::HairBangs {
            avatar_core::live2d::deformer::anchors::build_fringe_mesh(&rig.parts[index])
        } else {
            build_part_mesh(&rig.parts[index], role, BustMode::None, None, false)
        };
        (index, role, mesh)
    });
    let root = rig.parts[layers[1].0].pivot;
    let spec = rig.physics.as_ref().unwrap().iter().find(|chain| chain.id == "hair_front")
        .unwrap().strand.as_ref().unwrap();
    for yaw in [-30., 0., 30.] {
        for pitch in [-30., 0., 30.] {
            for roll in [-30., 0., 30.] {
                p.apply_patch(&[("ParamAngleX", yaw), ("ParamAngleY", pitch), ("ParamAngleZ", roll)]);
                let kin = FrameKinematics::prepare(&p, &rig, &anchors, 0., true, false, false);
                let mut tips = Vec::new();
                for swing in [0., 12.] {
                    p.strands.insert("hair_front".into(), avatar_core::live2d::strand::StrandMotion {
                        anchor: spec.anchor,
                        rest: spec.rest.clone(),
                        offsets: vec![[0., 0.], [swing, 0.], [swing, 0.], [swing, 0.]],
                        positions: Vec::new(),
                        compression: 0.,
                        keep_out: spec.keep_out.clone(),
                    });
                    state.evaluate(&p, 0., true, &[], &mut frame);
                    let sample = |layer: usize, point: [f32; 2]| {
                        let (index, _, mesh) = &layers[layer];
                        let draw = frame.draw_items.iter().find(|d| d.part_index == *index).unwrap();
                        let start = draw.index_start as usize;
                        let base = *state.static_indices()[start..start + draw.index_count as usize]
                            .iter().min().unwrap() as usize;
                        let flat: Vec<_> = frame.vertices[base..base + mesh.base_positions.len() / 2]
                            .iter().flat_map(|v| v.position).collect();
                        sample_grid(&mesh.grid, &flat, point[0], point[1])
                    };
                    let [x, y] = sample(0, root);
                    let [u, v] = sample(1, root);
                    gap = gap.max((x - u).hypot(y - v));
                    tips.push(sample(1, [root[0], root[1] + 110.]));
                    for layer in 2..4 {
                        let (index, role, _) = &layers[layer];
                        let pivot = rig.parts[*index].pivot;
                        let [x, y] = kin.apply_head_transform(pivot[0], pivot[1], *role);
                        let [u, v] = sample(layer, pivot);
                        accessory_error = accessory_error.max((x - u).hypot(y - v));
                    }
                }
                tip_motion = tip_motion.max((tips[0][0] - tips[1][0]).abs());
            }
        }
    }
    println!("scalp {gap}, accessory {accessory_error}, tip {tip_motion}");
    assert!(gap < 0.5 && accessory_error < 0.5 && tip_motion > 5.);
}

#[test]
fn opaque_fringe_overlap_stays_on_forehead_through_combined_turns() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json",
    );
    let asset = avatar_asset::live2d::load_live2d_rig_from_path(path).unwrap();
    let rig = &asset.manifest;
    let layers = ["face_base", "hair_bangs_5", "hair_bangs_center"].map(|id| {
        let i = rig.parts.iter().position(|part| part.id == id).unwrap();
        let mesh = if id == "face_base" {
            build_part_mesh(&rig.parts[i], PartRole::FaceBase, BustMode::None, None, false)
        } else {
            avatar_core::live2d::deformer::anchors::build_fringe_mesh(&rig.parts[i])
        };
        (i, mesh)
    });
    let face = &rig.parts[layers[0].0];
    let texture = &asset.textures[layers[0].0];
    let mut contour = Vec::new();
    for row in 0..texture.height as usize {
        let opaque = |col: usize| texture.rgba8_premul[4 * (row * texture.width as usize + col) + 3] > 128;
        let Some(left) = (0..texture.width as usize).find(|&x| opaque(x)) else { continue };
        let right = (0..texture.width as usize).rfind(|&x| opaque(x)).unwrap();
        let y = face.bounds.y + row as f32 + 0.5;
        contour.push([face.bounds.x + left as f32, y]);
        contour.push([face.bounds.x + right as f32 + 1.0, y]);
    }
    let anchors = avatar_core::live2d::deformer::anchors::compute_unified_anchors(rig);
    let mut overlap = Vec::new();
    for y in 260..280 {
        for x in 730..801 {
            if layers.iter().all(|(i, _)| {
                let b = rig.parts[*i].bounds;
                let tex = &asset.textures[*i];
                let pixel = (y - b.y as usize) * tex.width as usize + x - b.x as usize;
                tex.rgba8_premul[4 * pixel + 3] > 200
            }) {
                overlap.push([x as f32 + 0.5, y as f32 + 0.5]);
            }
        }
    }
    assert!(overlap.len() > 500);
    let mut state = Live2DDeformState::new(rig.clone());
    let mut frame = Live2DFrameOutput::default();
    let mut p = Live2DParams::default();
    for chain in rig.physics.as_ref().unwrap() {
        let Some(spec) = &chain.strand else { continue };
        let swing = if chain.id == "hair_front" { 20.0 } else { -20.0 };
        let mut offsets = vec![[swing, 0.0]; spec.rest.len() + 1];
        offsets[0] = [0.0, 0.0];
        p.strands.insert(chain.id.clone(), avatar_core::live2d::strand::StrandMotion {
            anchor: spec.anchor, rest: spec.rest.clone(), offsets,
            positions: Vec::new(), compression: 0.0, keep_out: spec.keep_out.clone(),
        });
    }
    let mut max_gap = 0.0f32;
    for yaw in [-30., 0., 30.] {
        for pitch in [-30., 0., 30.] {
            for roll in [-30., 0., 30.] {
                p.apply_patch(&[("ParamAngleX", yaw), ("ParamAngleY", pitch), ("ParamAngleZ", roll)]);
                state.evaluate(&p, 0., true, &[], &mut frame);
                let positions = layers.each_ref().map(|(i, mesh)| {
                    let draw = frame.draw_items.iter().find(|d| d.part_index == *i).unwrap();
                    let start = draw.index_start as usize;
                    let first = *state.static_indices()[start..start + draw.index_count as usize]
                        .iter().min().unwrap() as usize;
                    frame.vertices[first..first + mesh.base_positions.len() / 2]
                        .iter().flat_map(|v| v.position).collect::<Vec<_>>()
                });
                let kin = avatar_core::live2d::deformer::kinematics::FrameKinematics::prepare(
                    &p, rig, &anchors, 0., true, false, false,
                );
                let outline: Vec<_> = contour.iter().map(|&[x, y]| {
                    sample_grid(&layers[0].1.grid, &positions[0], x, y)
                }).collect();
                for (point, role) in [
                    (rig.eye_l_center, PartRole::EyeSclera),
                    (rig.eye_r_center, PartRole::EyeSclera),
                    (rig.mouth_center, PartRole::MouthClosed),
                ] {
                    let [x, y] = kin.apply_head_transform(point[0], point[1], role);
                    let inside = outline.windows(4).step_by(2).any(|row| {
                        let corners = [row[0], row[1], row[3], row[2]];
                        (0..4).all(|i| {
                            let [a, b] = corners[i];
                            let [c, d] = corners[(i + 1) % 4];
                            (c - a) * (y - b) - (d - b) * (x - a) >= -0.001
                        })
                    });
                    assert!(inside, "feature {role:?} outside face at {yaw}/{pitch}/{roll}");
                }
                for &[x, y] in &overlap {
                    let points = [0, 1, 2].map(|i| sample_grid(&layers[i].1.grid, &positions[i], x, y));
                    for [u, v] in &points[1..] {
                        max_gap = max_gap.max((u - points[0][0]).hypot(v - points[0][1]));
                    }
                }
            }
        }
    }
    println!("opaque overlap samples {}, max gap {max_gap}", overlap.len());
    assert!(max_gap < 0.5);
}
