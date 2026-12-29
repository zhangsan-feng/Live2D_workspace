use super::*;
use crate::live2d::skeleton2d::*;
#[test]
fn shared_transform_keeps_two_layer_seam_together() {
    let binding = LayerSkin::rigid(0);
    let pose = [BoneTransform {
        rest_head: [0., 0.],
        head: [2., 3.],
        tail: [2., 13.],
        angle: 0.2,
        ..Default::default()
    }];
    let mut a = [Live2DVertex {
        position: [10., 10.],
        uv: [0., 1.],
    }];
    let mut b = [Live2DVertex {
        position: [10., 10.],
        uv: [1., 0.],
    }];
    let matrices = matrices(
        &pose,
        &[BoneAnchor::None],
        &[],
        &SkeletonAnchorFrames::default(),
    );
    skin(&compile(&binding, &[0., 1.]), &matrices, &mut a);
    skin(&compile(&binding, &[1., 0.]), &matrices, &mut b);
    assert_eq!(a[0].position, b[0].position);
    assert_eq!(a[0].uv, [0., 1.]);
    assert_ne!(a[0].position, [10., 10.]);
}
#[test]
fn head_anchor_tracks_ffd_shift_without_lever_drift() {
    let binding = LayerSkin::rigid(0);
    let frames = SkeletonAnchorFrames {
        head: AnchorFrame {
            rest: [100., 100.],
            live: [140., 115.],
            roll: 0.0,
        },
        ..Default::default()
    };
    // Rest bone (angle=0, head==rest_head) must add zero displacement even under large FFD shift.
    let rest_pose = [BoneTransform {
        rest_head: [100., 100.],
        head: [100., 100.],
        tail: [100., 150.],
        angle: 0.0,
        ..Default::default()
    }];
    let mut v_rest = [Live2DVertex {
        position: [140., 165.],
        uv: [0.5, 0.5],
    }];
    let m_rest = matrices(&rest_pose, &[BoneAnchor::Head], &[], &frames);
    skin(&compile(&binding, &[0.5, 0.5]), &m_rest, &mut v_rest);
    assert!((v_rest[0].position[0] - 140.).abs() < 1e-4);
    assert!((v_rest[0].position[1] - 165.).abs() < 1e-4);

    // 90-degree rotation around live head pivot [140, 115] maps [140, 165] -> [90, 115].
    let rot_pose = [BoneTransform {
        rest_head: [100., 100.],
        head: [100., 100.],
        tail: [50., 100.],
        angle: std::f32::consts::FRAC_PI_2,
        ..Default::default()
    }];
    let mut v_rot = [Live2DVertex {
        position: [140., 165.],
        uv: [0.5, 0.5],
    }];
    let m_rot = matrices(&rot_pose, &[BoneAnchor::Head], &[], &frames);
    skin(&compile(&binding, &[0.5, 0.5]), &m_rot, &mut v_rot);
    assert!((v_rot[0].position[0] - 90.).abs() < 1e-3);
    assert!((v_rot[0].position[1] - 115.).abs() < 1e-3);
}
#[test]
fn interpolated_mesh_weights_are_limited_to_four_and_preserve_total() {
    let mut b = LayerSkin::rigid(0);
    for (n, i) in [0, 1, PAINT_GRID, PAINT_GRID + 1].into_iter().enumerate() {
        for (j, w) in b.points[i].iter_mut().enumerate() {
            *w = Influence {
                bone: n * 4 + j,
                weight: 0.125,
            };
        }
    }
    let w = weights_at(&b, [0.5 / (PAINT_GRID - 1) as f32; 2]);
    assert_eq!(w.weights.iter().filter(|w| **w > 0.0).count(), 4);
    assert!((w.weights.iter().sum::<f32>() - 0.5).abs() < 1e-5);
}

#[test]
fn axial_stretch_and_translation_skin_cleanly_in_rotated_head_frame() {
    let binding = LayerSkin::rigid(0);
    let frames = SkeletonAnchorFrames {
        head: AnchorFrame {
            rest: [100., 100.],
            live: [120., 105.],
            roll: 0.25,
        },
        ..Default::default()
    };
    let mut r = SkeletonRig::default();
    r.bones.push(TreeBone::new(
        "hair".into(),
        None,
        [100., 100.],
        [100., 150.],
    ));
    let mut pose = Vec::new();
    forward_extended(&r, &[0.0], &[[5.0, 0.0]], &[[1.2, 0.9]], &mut pose);
    let m = matrices(&pose, &[BoneAnchor::Head], &[], &frames);
    let live_tail_rest = frames.head.transform([100., 150.]);
    let mut v = [Live2DVertex {
        position: live_tail_rest,
        uv: [0.5, 1.0],
    }];
    skin(&compile(&binding, &[0.5, 1.0]), &m, &mut v);
    let expected = frames.head.transform(pose[0].tail);
    assert!((v[0].position[0] - expected[0]).abs() < 1e-3);
    assert!((v[0].position[1] - expected[1]).abs() < 1e-3);
}
