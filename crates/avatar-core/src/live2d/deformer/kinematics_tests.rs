use super::*;
use crate::live2d::deformer::anchors::compute_unified_anchors;

fn fixture(collar_top: Option<f32>) -> RigManifest {
    // A tall canvas and short neck emulate the proportions of imported rigs.
    RigManifest {
        model_name: "neck_attachment_fixture".into(),
        display_name: "Fixture".into(),
        canvas_width: 1530.0,
        canvas_height: 2720.0,
        head_pivot: [765.0, 492.0],
        neck_pivot: [765.0, 540.0],
        eye_l_center: [818.5, 384.0],
        eye_r_center: [711.5, 384.0],
        mouth_center: [765.0, 450.0],
        parts: Vec::new(),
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
        render: crate::live2d::manifest::RenderConfig {
            collar_top,
            ..Default::default()
        },
        motions: Vec::new(),
        yaw_limit: 30.0,
        face_turn: Default::default(),
        capabilities: Default::default(),
    }
}

fn near(a: [f32; 2], b: [f32; 2]) {
    assert!(
        (a[0] - b[0]).hypot(a[1] - b[1]) < 0.001,
        "attachment mismatch: {a:?} vs {b:?}"
    );
}

#[test]
fn neck_tracks_head_at_the_top_and_body_at_the_collar() {
    for collar_top in [None, Some(550.0 / 2720.0)] {
        let rig = fixture(collar_top);
        let anchors = compute_unified_anchors(&rig);
        for angle in [-30.0, -12.0, 0.0, 12.0, 30.0] {
            let mut params = Live2DParams::default();
            params.set("ParamAngleZ", angle);
            params.set("ParamAngleX", 17.0);
            params.set("ParamAngleY", -12.0);
            params.set("ParamBodyAngleZ", -4.0);
            params.set("ParamBodyAngleX", 6.0);
            params.set("ParamBreath", 0.8);
            let kin = FrameKinematics::prepare(&params, &rig, &anchors, 0.0, true, false, false);

            for dx in [-40.0, 0.0, 40.0] {
                let x = kin.head_base_x + dx;
                let y = kin.head_base_y;
                near(
                    kin.apply_neck_deform(x, y),
                    kin.apply_head_transform(x, y, PartRole::FaceBase),
                );
                let y = kin.neck_collar_y;
                near(
                    kin.apply_neck_deform(x, y),
                    kin.eval_body_point(x, y, 1.0, true),
                );

                // Both endpoints are continuous, not just special-cased exactly.
                for edge in [kin.head_base_y, kin.neck_collar_y] {
                    let above = kin.apply_neck_deform(x, edge - 0.01);
                    let below = kin.apply_neck_deform(x, edge + 0.01);
                    assert!((above[0] - below[0]).hypot(above[1] - below[1]) < 0.1);
                }
            }
            let x = kin.head_base_x + kin.neck_half_width * 2.0;
            let y = (kin.head_base_y + kin.neck_collar_y) * 0.5;
            near(
                kin.apply_neck_deform(x, y),
                kin.eval_body_point(x, y, 1.0, true),
            );
        }
    }
}

#[test]
fn neutral_neck_has_no_distortion() {
    let rig = fixture(None);
    let anchors = compute_unified_anchors(&rig);
    let mut params = Live2DParams::default();
    params.set("ParamBreath", 0.0);
    let kin = FrameKinematics::prepare(&params, &rig, &anchors, 0.0, true, false, false);
    for x in [690.0, 765.0, 840.0] {
        for y in [450.0, 492.0, 520.0, 550.0] {
            near(kin.apply_neck_deform(x, y), [x, y]);
        }
    }
}

#[test]
fn both_eyes_share_local_gaze_projection_during_head_turns() {
    let rig = fixture(None);
    let anchors = compute_unified_anchors(&rig);
    for yaw in [-30.0, -18.0, 0.0, 18.0, 30.0] {
        let mut params = Live2DParams::default();
        params.set("ParamAngleX", yaw);
        params.set("ParamAngleY", 12.0);
        params.set("ParamAngleZ", -8.0);
        params.set("ParamEyeBallX", 0.6);
        let kin = FrameKinematics::prepare(&params, &rig, &anchors, 0.0, true, false, false);
        assert_eq!(kin.look[0], kin.look[2]);
        let delta = |center: [f32; 2], left: bool| {
            let base = kin.apply_eye_transform(center[0], center[1], left);
            let target = kin.apply_eye_transform(center[0] + 9.0, center[1] - 3.0, left);
            [target[0] - base[0], target[1] - base[1]]
        };
        near(delta(rig.eye_l_center, true), delta(rig.eye_r_center, false));
    }
}

#[test]
fn ahoge_pins_root_collar_and_sways_upper_arch() {
    use crate::live2d::deformer::{Live2DDeformState, Live2DFrameOutput};
    use crate::live2d::manifest::{PartBlendMode, PartMeta};

    let make_ahoge_part = |id: &str, z_index: f32| PartMeta {
        id: id.into(),
        name: id.into(),
        name_zh: id.into(),
        group: "hair".into(),
        z_index,
        pivot: [764.0, 186.0],
        mesh_cols: 6,
        mesh_rows: 6,
        src: String::new(),
        bounds: PartBounds {
            x: 692.0,
            y: 126.0,
            w: 133.0,
            h: 82.0,
        },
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
        turn: Default::default(),
        swing: None,
        arm_pose: None,
        wrist_anchor: None,
        wrist_dir: None,
    };

    let mut rig = fixture(None);
    rig.parts = vec![make_ahoge_part("ahoge", 312.0), make_ahoge_part("ahoge_2", 313.0)];
    let anchors = compute_unified_anchors(&rig);
    let mut deformer = Live2DDeformState::new(rig.clone());
    let mut frame_pos = Live2DFrameOutput::default();
    let mut frame_neg = Live2DFrameOutput::default();

    let mut p_pos = Live2DParams::default();
    p_pos.set("ParamAhoge", 1.0);
    p_pos.set("ParamCatEarBounce", 0.8);
    p_pos.set("ParamAngleX", 18.0);
    p_pos.set("ParamAngleZ", 6.0);
    deformer.evaluate(&p_pos, 0.0, true, &[], &mut frame_pos);

    let mut p_neg = p_pos.clone();
    p_neg.set("ParamAhoge", -1.0);
    deformer.evaluate(&p_neg, 0.0, true, &[], &mut frame_neg);

    let kin = FrameKinematics::prepare(&p_pos, &rig, &anchors, 0.0, true, false, false);
    let per_part_verts = frame_pos.vertices.len() / 2;
    assert_eq!(frame_pos.vertices.len(), per_part_verts * 2);

    // Both layers share identical deformed vertices so the top arch and root layer never tear.
    for i in 0..per_part_verts {
        near(frame_pos.vertices[i].position, frame_pos.vertices[per_part_verts + i].position);
    }

    let b = rig.parts[0].bounds;
    let root_y = rig.parts[0].pivot[1];
    let root_span = root_y - b.y;
    let pin_y = root_y - 0.24 * root_span;

    let mut checked_pinned = 0usize;
    let mut max_tip_sway = 0.0f32;
    for v in &frame_pos.vertices[..per_part_verts] {
        let bx = b.x + v.uv[0] * b.w;
        let by = b.y + v.uv[1] * b.h;
        let expected_head = kin.apply_head_transform(bx, by, PartRole::Ahoge);
        if by >= pin_y - 1e-4 {
            // Root collar (including wide left/right loop bases) must remain locked to the crown.
            near(v.position, expected_head);
            checked_pinned += 1;
        } else if v.uv[1] <= 0.1 {
            max_tip_sway = max_tip_sway.max((v.position[0] - expected_head[0]).abs());
        }
    }
    assert!(checked_pinned > 0, "expected pinned root-collar vertices");
    assert!(max_tip_sway > 8.0, "expected visible upper-arch sway, got {max_tip_sway}");

    // Opposite ParamAhoge produces opposite horizontal sway at the apex while keeping roots identical.
    let apex_pos = frame_pos.vertices[3].position;
    let apex_neg = frame_neg.vertices[3].position;
    assert!(apex_pos[0] > apex_neg[0] + 15.0);
}

#[test]
fn socket_projection_shares_geometry_and_foreshortens_far_eye() {
    let mut rig = fixture(None);
    rig.face_turn.version = 2;
    let anchors = compute_unified_anchors(&rig);
    let mut p = Live2DParams::default();
    p.set("ParamBreath",0.);
    for yaw in [-28.,0.,28.] {
        p.set("ParamAngleX",yaw);
        let kin = FrameKinematics::prepare(&p,&rig,&anchors,0.,true,false,false);
        let widths = [true,false].map(|left| {
            let [x,y] = if left { rig.eye_l_center } else { rig.eye_r_center };
            let a = kin.apply_eye_transform(x-20.,y,left);
            let b = kin.apply_eye_transform(x+20.,y,left);
            (a[0]-b[0]).hypot(a[1]-b[1])
        });
        if yaw==0. {
            assert!((widths[0]-40.).abs()<0.001 && (widths[1]-40.).abs()<0.001);
        } else {
            assert!((widths[1]-widths[0])*yaw>0.);
        }
        println!("yaw {yaw} eye widths {widths:?}");
    }
    rig.face_turn.perspective = 0.;
    let kin = FrameKinematics::prepare(&p,&rig,&anchors,0.,true,false,false);
    let [x,y] = rig.eye_l_center;
    let a = kin.apply_eye_transform(x-20.,y,true);
    let b = kin.apply_eye_transform(x+20.,y,true);
    assert!(a[0].is_finite() && a[0]<b[0]);
}

#[test]
fn base_delta_migration_preserves_authored_result() {
    use crate::live2d::head_turn::migrate_residual;
    let mut rig = fixture(None);
    let anchors = compute_unified_anchors(&rig);
    let mut p = Live2DParams::default();
    p.apply_patch(&[("ParamAngleX",23.),("ParamAngleY",-14.)]);
    let old = FrameKinematics::prepare(&p,&rig,&anchors,0.,true,false,false);
    rig.face_turn.version = 2;
    let new = FrameKinematics::prepare(&p,&rig,&anchors,0.,true,false,false);
    let a = old.apply_head_transform(650.,278.,PartRole::CatEar);
    let b = new.apply_head_transform(650.,278.,PartRole::CatEar);
    let d = migrate_residual([4.,-6.],a,b);
    near([a[0]+4.,a[1]-6.],[b[0]+d[0],b[1]+d[1]]);
}
