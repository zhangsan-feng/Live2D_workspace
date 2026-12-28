//! VMD track binding, cubic interpolation and quaternion pose evaluation.
use avatar_core::{
    motion3d::{BoneKeyframe, BoneMotionPose, MotionBinding3D, MotionClip3D},
    scene3d::Scene3D,
};
use avatar_timeline::external::Playback;
use std::{sync::Arc, time::Instant};

mod ik;
mod keyframes;
pub use keyframes::{delete_key, edit_morph_key, insert_key};
mod builtin;
use avatar_core::{
    motion3d::{BlendMotion3D, MorphKeyframe},
    rig3d::MorphEffect3D,
    scene3d::{SceneObject3D, add},
};
pub use builtin::{BuiltinAction3D, builtin_clip};
use std::collections::HashMap;
fn tracks_for(
    obj: &SceneObject3D,
    clip: &MotionClip3D,
) -> (Vec<(usize, String)>, Vec<(usize, String)>) {
    fn find<T>(map: &HashMap<String, T>, a: &str, b: &str) -> Option<String> {
        if map.contains_key(a) {
            Some(a.to_owned())
        } else if !b.is_empty() && map.contains_key(b) {
            Some(b.to_owned())
        } else {
            None
        }
    }
    (
        obj.model
            .bones
            .iter()
            .enumerate()
            .filter_map(|(i, b)| find(&clip.tracks, &b.name, &b.name_en).map(|n| (i, n)))
            .collect(),
        obj.model
            .morphs
            .iter()
            .enumerate()
            .filter(|(_, m)| !matches!(m.effect, MorphEffect3D::Unsupported))
            .filter_map(|(i, m)| find(&clip.morph_tracks, &m.name, &m.name_en).map(|n| (i, n)))
            .collect(),
    )
}
pub fn bind(scene: &Scene3D, target: usize, clip: MotionClip3D) -> Result<MotionBinding3D, String> {
    let obj = scene.objects.get(target).ok_or("Select a 3D model first")?;
    let (tracks, morph_tracks) = tracks_for(obj, &clip);
    if tracks.is_empty()
        && morph_tracks.is_empty()
        && !obj.model.ik_chains.iter().any(|c| {
            obj.model.bones.get(c.goal).is_some_and(|b| {
                clip.ik_tracks.contains_key(&b.name) || clip.ik_tracks.contains_key(&b.name_en)
            })
        })
        && (!clip.tracks.is_empty() || !clip.morph_tracks.is_empty() || !clip.ik_tracks.is_empty())
    {
        return Err("No VMD tracks match selected model".into());
    }
    let playback = Playback::new(clip.end_frame);
    Ok(MotionBinding3D {
        target,
        clip: Arc::new(clip),
        tracks,
        morph_tracks,
        blend: None,
        playback,
    })
}
pub fn bind_blend(
    scene: &Scene3D,
    target: usize,
    clip: MotionClip3D,
) -> Result<BlendMotion3D, String> {
    let binding = bind(scene, target, clip)?;
    Ok(BlendMotion3D {
        clip: binding.clip,
        tracks: binding.tracks,
        morph_tracks: binding.morph_tracks,
        weight: 0.5,
    })
}
fn bezier([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    fn cubic(a: f32, b: f32, t: f32) -> f32 {
        let u = 1. - t;
        3. * u * u * t * a + 3. * u * t * t * b + t * t * t
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        if cubic(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic(y1, y2, (lo + hi) * 0.5)
}
fn slerp(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    if dot < 0.0 {
        b = b.map(|v| -v);
        dot = -dot;
    }
    let (u, v) = if dot > 0.9995 {
        (1. - t, t)
    } else {
        let theta = dot.clamp(-1., 1.).acos();
        (
            ((1. - t) * theta).sin() / theta.sin(),
            (t * theta).sin() / theta.sin(),
        )
    };
    let q: [f32; 4] = std::array::from_fn(|i| a[i] * u + b[i] * v);
    let norm = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    q.map(|x| x / norm.max(1e-8))
}
fn sample(keys: &[BoneKeyframe], frame: f64) -> BoneMotionPose {
    let next = keys.partition_point(|k| k.frame as f64 <= frame);
    if next == 0 {
        return keys[0].pose;
    }
    if next == keys.len() {
        return keys[next - 1].pose;
    }
    let (a, b) = (&keys[next - 1], &keys[next]);
    let t = ((frame - a.frame as f64) / (b.frame - a.frame) as f64) as f32;
    BoneMotionPose {
        translation: std::array::from_fn(|i| {
            a.pose.translation[i]
                + (b.pose.translation[i] - a.pose.translation[i]) * bezier(b.curves[i], t)
        }),
        rotation: slerp(a.pose.rotation, b.pose.rotation, bezier(b.curves[3], t)),
    }
}
fn sample_morph(keys: &[MorphKeyframe], frame: f64) -> f32 {
    let i = keys.partition_point(|k| k.frame as f64 <= frame);
    if i == 0 {
        return keys[0].weight;
    }
    if i == keys.len() {
        return keys[i - 1].weight;
    }
    let (a, b) = (keys[i - 1], keys[i]);
    let t = ((frame - a.frame as f64) / (b.frame - a.frame) as f64) as f32;
    a.weight + (b.weight - a.weight) * t
}
fn blend_pose(a: BoneMotionPose, b: BoneMotionPose, t: f32) -> BoneMotionPose {
    BoneMotionPose {
        translation: std::array::from_fn(|i| {
            a.translation[i] + (b.translation[i] - a.translation[i]) * t
        }),
        rotation: slerp(a.rotation, b.rotation, t),
    }
}
fn sample_binding(m: &MotionBinding3D) -> (HashMap<usize, BoneMotionPose>, HashMap<usize, f32>) {
    let f = m.playback.frame();
    let mut pose: HashMap<_, _> = m
        .tracks
        .iter()
        .map(|(i, n)| (*i, sample(&m.clip.tracks[n], f)))
        .collect();
    let mut morph: HashMap<_, _> = m
        .morph_tracks
        .iter()
        .map(|(i, n)| (*i, sample_morph(&m.clip.morph_tracks[n], f)))
        .collect();
    if let Some(b) = &m.blend {
        let secondary: HashMap<_, _> = b
            .tracks
            .iter()
            .map(|(i, n)| (*i, sample(&b.clip.tracks[n], f)))
            .collect();
        for (i, a) in &mut pose {
            *a = blend_pose(*a, secondary.get(i).copied().unwrap_or_default(), b.weight);
        }
        for (i, z) in secondary {
            pose.entry(i)
                .or_insert_with(|| blend_pose(Default::default(), z, b.weight));
        }
        let secondary: HashMap<_, _> = b
            .morph_tracks
            .iter()
            .map(|(i, n)| (*i, sample_morph(&b.clip.morph_tracks[n], f)))
            .collect();
        for (i, a) in &mut morph {
            *a = *a * (1. - b.weight) + secondary.get(i).copied().unwrap_or(0.) * b.weight;
        }
        for (i, z) in secondary {
            morph.entry(i).or_insert(z * b.weight);
        }
    }
    (pose, morph)
}
fn expand_morphs(obj: &SceneObject3D, weights: HashMap<usize, f32>) -> HashMap<usize, f32> {
    fn recurse(
        obj: &SceneObject3D,
        i: usize,
        w: f32,
        active: &mut Vec<usize>,
        out: &mut HashMap<usize, f32>,
    ) {
        if w.abs() < 1e-6 || active.len() >= 16 || active.contains(&i) {
            return;
        }
        match obj.model.morphs.get(i).map(|m| &m.effect) {
            Some(MorphEffect3D::Vertex(_)) => *out.entry(i).or_default() += w,
            Some(MorphEffect3D::Group(links)) => {
                active.push(i);
                for &(j, f) in links {
                    recurse(obj, j, (w * f).clamp(-2., 2.), active, out);
                }
                active.pop();
            }
            _ => {}
        }
    }
    let mut out = HashMap::new();
    for (i, w) in weights {
        recurse(obj, i, w, &mut Vec::new(), &mut out);
    }
    out.retain(|_, w| w.abs() > 1e-6);
    out
}
pub fn evaluate_object(scene: &mut Scene3D, target: usize) {
    let (mut pose, mut morph) = scene
        .motion
        .as_ref()
        .filter(|m| m.target == target)
        .map(sample_binding)
        .unwrap_or_default();
    let Some(obj) = scene.objects.get_mut(target) else {
        return;
    };
    for (&i, &offset) in &obj.bone_translations {
        let p = pose.entry(i).or_default();
        p.translation = add(p.translation, offset);
    }
    for (&i, &w) in &obj.manual_morphs {
        morph.insert(i, w);
    }
    let morph = expand_morphs(obj, morph);
    if obj.ik_enabled {
        let motion = scene.motion.as_ref().filter(|m| m.target == target);
        ik::solve(obj, &mut pose, |goal| {
            let Some(m) = motion else { return true };
            let Some(b) = obj.model.bones.get(goal) else {
                return true;
            };
            let keys = m
                .clip
                .ik_tracks
                .get(&b.name)
                .or_else(|| m.clip.ik_tracks.get(&b.name_en));
            keys.and_then(|k| {
                let i = k.partition_point(|k| k.frame as f64 <= m.playback.frame());
                i.checked_sub(1).map(|i| k[i].enabled)
            })
            .unwrap_or(true)
        });
    }
    if obj.motion_pose != pose || obj.evaluated_morphs != morph {
        obj.motion_pose = pose;
        obj.evaluated_morphs = morph;
        scene.bump_revision();
    }
}
pub fn evaluate(scene: &mut Scene3D) {
    if let Some(m) = &scene.motion {
        evaluate_object(scene, m.target);
    }
}
pub fn clear(scene: &mut Scene3D) -> bool {
    let Some(m) = scene.motion.take() else {
        return false;
    };
    evaluate_object(scene, m.target);
    scene.bump_revision();
    true
}
pub fn step(scene: &mut Scene3D) {
    if scene
        .motion
        .as_mut()
        .is_some_and(|m| m.playback.tick(Instant::now()))
    {
        evaluate(scene);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interpolates_translation_and_shortest_quaternion() {
        let a = BoneKeyframe {
            frame: 0,
            pose: BoneMotionPose::default(),
            curves: [[0., 0., 1., 1.]; 4],
        };
        let b = BoneKeyframe {
            frame: 30,
            pose: BoneMotionPose {
                translation: [2., 0., 0.],
                rotation: [0., 0., 1., 0.],
            },
            curves: a.curves,
        };
        let pose = sample(&[a, b], 15.);
        assert!((pose.translation[0] - 1.).abs() < 0.001);
        assert!((pose.rotation[2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.001);
    }
}

#[cfg(test)]
mod advanced_tests;
