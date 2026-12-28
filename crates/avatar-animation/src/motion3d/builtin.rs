//! Small original stationary motions bound by common PMX bone names.
use super::*;
use avatar_core::rotation3d as q;
#[derive(Clone, Copy, Debug)]
pub enum BuiltinAction3D {
    Idle,
    Nod,
    Shake,
    Wave,
}
pub fn builtin_clip(obj: &SceneObject3D, kind: BuiltinAction3D) -> Result<MotionClip3D, String> {
    let (name, names, axis, amp, end) = match kind {
        BuiltinAction3D::Idle => (
            "待机",
            &["上半身", "upper body", "spine", "上半身2"][..],
            1,
            3.,
            120,
        ),
        BuiltinAction3D::Nod => ("点头", &["頭", "头", "head"][..], 0, 14., 60),
        BuiltinAction3D::Shake => ("摇头", &["頭", "头", "head"][..], 2, 18., 90),
        BuiltinAction3D::Wave => (
            "摆手",
            &["右ひじ", "右肘", "elbow_r", "right elbow"][..],
            1,
            27.,
            90,
        ),
    };
    let b = names
        .iter()
        .find_map(|n| {
            obj.model
                .bones
                .iter()
                .find(|b| b.name == *n || b.name_en.eq_ignore_ascii_case(n))
        })
        .ok_or("No compatible bone for this built-in action")?;
    let keys = (0..=4)
        .map(|i| {
            let factor = [0., 1., 0., -1., 0.][i];
            let mut deg = [0.; 3];
            deg[axis] = amp * factor;
            BoneKeyframe {
                frame: end * i as u32 / 4,
                pose: BoneMotionPose {
                    rotation: q::from_euler_deg(deg),
                    ..Default::default()
                },
                curves: [[0.25, 0., 0.75, 1.]; 4],
            }
        })
        .collect();
    Ok(MotionClip3D {
        name: name.into(),
        tracks: HashMap::from([(b.name.clone(), keys)]),
        morph_tracks: HashMap::new(),
        ik_tracks: Default::default(),
        end_frame: end,
    })
}
