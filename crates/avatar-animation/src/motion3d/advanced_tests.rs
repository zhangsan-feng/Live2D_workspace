use super::*;
use avatar_core::{
    rig3d::{IkChain3D, IkLink3D, Morph3D, MorphEffect3D},
    scene3d::{
        Bone3D, MeshVertex3D, Model3D, SkinWeight3D, evaluate_skeleton_with_motion,
        skin_model_vertices_with_morphs,
    },
};
fn bone(name: &str, parent: Option<usize>, head: [f32; 3]) -> Bone3D {
    Bone3D {
        name: name.into(),
        name_en: name.into(),
        parent,
        head,
        tail: head,
    }
}
fn model() -> Model3D {
    let v = MeshVertex3D {
        position: [1., 0., 0.],
        normal: [0., 0., 1.],
        color: [1.; 3],
        uv: [0.; 2],
    };
    let mut m = Model3D::new("test".into(), vec![v; 3]).unwrap();
    m.bones = vec![
        bone("root", None, [0.; 3]),
        bone("tip", Some(0), [1., 0., 0.]),
        bone("goal", None, [0., 1., 0.]),
    ];
    m.skin_weights = vec![
        SkinWeight3D {
            joints: [0; 4],
            weights: [1., 0., 0., 0.]
        };
        3
    ];
    m.morphs = vec![Morph3D {
        name: "smile".into(),
        name_en: "smile".into(),
        effect: MorphEffect3D::Vertex(vec![(0, [0., 0., 1.])]),
    }];
    m
}
fn clip(name: &str, x: f32, weight: f32) -> MotionClip3D {
    MotionClip3D {
        name: name.into(),
        tracks: HashMap::from([(
            "root".into(),
            vec![BoneKeyframe {
                frame: 0,
                pose: BoneMotionPose {
                    translation: [x, 0., 0.],
                    ..Default::default()
                },
                curves: [[0., 0., 1., 1.]; 4],
            }],
        )]),
        morph_tracks: HashMap::from([("smile".into(), vec![MorphKeyframe { frame: 0, weight }])]),
        ik_tracks: Default::default(),
        end_frame: 30,
    }
}
#[test]
fn ccd_reaches_goal() {
    let mut m = model();
    m.ik_chains.push(IkChain3D {
        goal: 2,
        effector: 1,
        iterations: 16,
        angle_limit: 0.5,
        links: vec![IkLink3D {
            bone: 0,
            limits: None,
        }],
    });
    let mut scene = Scene3D::default();
    scene.insert(m).unwrap();
    evaluate_object(&mut scene, 0);
    let o = &scene.objects[0];
    let p = evaluate_skeleton_with_motion(&o.model.bones, &o.bone_rotations_deg, &o.motion_pose);
    assert!((p[1].head[1] - 1.).abs() < 0.01);
    assert!(p[1].head[0].abs() < 0.01);
}
#[test]
fn blend_morph_and_keys() {
    let mut scene = Scene3D::default();
    scene.insert(model()).unwrap();
    scene.motion = Some(bind(&scene, 0, clip("a", 0., 0.)).unwrap());
    let blend = bind_blend(&scene, 0, clip("b", 2., 1.)).unwrap();
    scene.motion.as_mut().unwrap().blend = Some(blend);
    evaluate(&mut scene);
    let o = &scene.objects[0];
    assert_eq!(o.motion_pose[&0].translation, [1., 0., 0.]);
    assert_eq!(o.evaluated_morphs[&0], 0.5);
    let posed =
        evaluate_skeleton_with_motion(&o.model.bones, &o.bone_rotations_deg, &o.motion_pose);
    let skin = skin_model_vertices_with_morphs(&o.model, &posed, &o.evaluated_morphs);
    assert_eq!(skin[0].position, [2., 0., 0.5]);
    scene.motion.as_mut().unwrap().blend = None;
    scene.motion.as_mut().unwrap().playback.seek(15);
    scene.objects[0].selected_bone = Some(0);
    scene.objects[0].bone_rotations_deg.insert(0, [15., 0., 0.]);
    assert!(insert_key(&mut scene).unwrap());
    assert_eq!(scene.motion.as_ref().unwrap().clip.tracks["root"].len(), 2);
    assert!(scene.objects[0].bone_rotations_deg.is_empty());
    assert!(delete_key(&mut scene).unwrap());
    assert_eq!(scene.motion.as_ref().unwrap().clip.tracks["root"].len(), 1);
    scene.objects[0].manual_morphs.insert(0, 0.8);
    assert!(edit_morph_key(&mut scene, 0, 0, true).unwrap());
    evaluate(&mut scene);
    assert_eq!(scene.objects[0].evaluated_morphs[&0], 0.8);
    assert!(edit_morph_key(&mut scene, 0, 0, false).unwrap());
}
