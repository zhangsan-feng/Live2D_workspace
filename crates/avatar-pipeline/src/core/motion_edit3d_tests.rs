use super::*;
use avatar_core::{
    RenderDimension,
    motion3d::{BoneKeyframe, BoneMotionPose, IkKeyframe, MorphKeyframe},
    rig3d::{Morph3D, MorphEffect3D},
    scene3d::{Bone3D, MeshVertex3D, Model3D},
};
#[test]
fn vmd_export_roundtrip_keeps_bone_morph_and_ik_keys() {
    let mut clip = MotionClip3D {
        name: "test".into(),
        tracks: Default::default(),
        morph_tracks: Default::default(),
        ik_tracks: Default::default(),
        end_frame: 30,
    };
    clip.tracks.insert(
        "頭".into(),
        vec![BoneKeyframe {
            frame: 8,
            pose: BoneMotionPose {
                translation: [1., 2., 3.],
                ..Default::default()
            },
            curves: [[0., 0., 1., 1.]; 4],
        }],
    );
    clip.morph_tracks.insert(
        "smile".into(),
        vec![MorphKeyframe {
            frame: 15,
            weight: 0.5,
        }],
    );
    clip.ik_tracks.insert(
        "足ＩＫ".into(),
        vec![IkKeyframe {
            frame: 30,
            enabled: false,
        }],
    );
    let bytes = avatar_export::external::encode_vmd(&clip).unwrap();
    let decoded = avatar_asset::vmd::parse(&bytes, "saved").unwrap();
    assert_eq!(decoded.tracks["頭"][0].pose.translation, [1., 2., 3.]);
    assert_eq!(decoded.morph_tracks["smile"][0].weight, 0.5);
    assert!(!decoded.ik_tracks["足ＩＫ"][0].enabled);
    assert_eq!(decoded.end_frame, 30);
}
#[test]
fn editor_commands_notify_shared_state_and_invalid_commands_do_not() {
    let app = AppController::new();
    app.set_dimension(RenderDimension::Mode3D);
    let v = MeshVertex3D {
        position: [0.; 3],
        normal: [0., 0., 1.],
        color: [1.; 3],
        uv: [0.; 2],
    };
    let mut model = Model3D::new("test".into(), vec![v; 3]).unwrap();
    model.bones.push(Bone3D {
        name: "head".into(),
        name_en: "head".into(),
        parent: None,
        head: [0.; 3],
        tail: [0., 0., 1.],
    });
    model.morphs.push(Morph3D {
        name: "smile".into(),
        name_en: "smile".into(),
        effect: MorphEffect3D::Vertex(vec![(0, [0., 0., 1.])]),
    });
    app.insert_loaded_model_3d("test.pmx".into(), model)
        .unwrap();
    let mut sub = app.subscribe_events(&[PipelineTopic::Timeline3D]);
    let mut other = app.subscribe_events(&[PipelineTopic::Models3d]);
    assert!(app.new_action_3d(99).is_err());
    assert!(sub.try_take().is_empty());
    app.new_action_3d(0).unwrap();
    assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
    app.select_bone_3d(0, Some(99));
    assert!(sub.try_take().is_empty());
    assert!(other.try_take().is_empty());
    app.select_bone_3d(0, Some(0));
    assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
    other.try_take();
    app.seek_timeline_3d(10).unwrap();
    sub.try_take();
    app.set_bone_rotation_3d(0, 0, [20., 0., 0.]);
    assert!(app.edit_bone_key_3d(true).unwrap().selected_key);
    assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
    assert!(app.clone().timeline_3d().selected_key);
    app.edit_bone_key_3d(false).unwrap();
    assert!(!app.timeline_3d().selected_key);
    app.set_morph_3d(0, 0, Some(0.6)).unwrap();
    assert_eq!(app.edit_morph_key_3d(0, 0, true).unwrap().morph_tracks, 1);
    assert!(app.set_morph_3d(0, 9, Some(0.5)).is_err());
}
