//! Editing the active clip's bone keyframes in place, not the rendered pose.
use super::*;
use avatar_core::rotation3d as q;
pub fn insert_key(scene: &mut Scene3D) -> Result<bool, String> {
    let m = scene.motion.as_mut().ok_or("Create an action first")?;
    if m.blend.is_some() {
        return Err("Remove blend before editing primary keys".into());
    }
    let o = scene.objects.get_mut(m.target).ok_or("Missing model")?;
    let i = o.selected_bone.ok_or("Select a bone first")?;
    let b = o.model.bones.get(i).ok_or("Invalid bone")?;
    let frame = m.playback.frame() as u32;
    let existing = m
        .tracks
        .iter()
        .find(|(j, _)| *j == i)
        .map(|(_, n)| n.clone());
    let name = existing.clone().unwrap_or_else(|| b.name.clone());
    let clip = Arc::make_mut(&mut m.clip);
    let keys = clip.tracks.entry(name.clone()).or_default();
    let mut pose = if keys.is_empty() {
        BoneMotionPose::default()
    } else {
        sample(keys, frame as f64)
    };
    pose.rotation = q::mul(
        pose.rotation,
        q::from_euler_deg(o.bone_rotations_deg.remove(&i).unwrap_or_default()),
    );
    pose.translation = add(
        pose.translation,
        o.bone_translations.remove(&i).unwrap_or_default(),
    );
    let key = BoneKeyframe {
        frame,
        pose,
        curves: [[0., 0., 1., 1.]; 4],
    };
    match keys.binary_search_by_key(&frame, |k| k.frame) {
        Ok(j) => keys[j] = key,
        Err(j) => keys.insert(j, key),
    }
    if existing.is_none() {
        m.tracks.push((i, name));
    }
    m.playback.set_playing(false);
    m.playback.seek(frame);
    Ok(true)
}
pub fn delete_key(scene: &mut Scene3D) -> Result<bool, String> {
    let m = scene.motion.as_mut().ok_or("Create an action first")?;
    if m.blend.is_some() {
        return Err("Remove blend before editing primary keys".into());
    }
    let i = scene.objects[m.target]
        .selected_bone
        .ok_or("Select a bone first")?;
    let Some(index) = m.tracks.iter().position(|(j, _)| *j == i) else {
        return Ok(false);
    };
    let name = m.tracks[index].1.clone();
    let frame = m.playback.frame() as u32;
    let clip = Arc::make_mut(&mut m.clip);
    let keys = clip.tracks.get_mut(&name).unwrap();
    let Ok(j) = keys.binary_search_by_key(&frame, |k| k.frame) else {
        return Ok(false);
    };
    keys.remove(j);
    if keys.is_empty() {
        clip.tracks.remove(&name);
        m.tracks.remove(index);
    }
    m.playback.set_playing(false);
    m.playback.seek(frame);
    Ok(true)
}

pub fn edit_morph_key(
    scene: &mut Scene3D,
    target: usize,
    index: usize,
    insert: bool,
) -> Result<bool, String> {
    let m = scene.motion.as_mut().ok_or("Create an action first")?;
    if m.target != target || m.blend.is_some() {
        return Err("Select the active model and remove the blend first".into());
    }
    let o = scene.objects.get_mut(target).ok_or("Invalid model")?;
    let morph = o
        .model
        .morphs
        .get(index)
        .filter(|m| !matches!(m.effect, MorphEffect3D::Unsupported))
        .ok_or("Unsupported morph")?;
    let frame = m.playback.frame() as u32;
    let existing = m.morph_tracks.iter().position(|(i, _)| *i == index);
    let name = existing
        .map(|i| m.morph_tracks[i].1.clone())
        .unwrap_or_else(|| morph.name.clone());
    let clip = Arc::make_mut(&mut m.clip);
    if insert {
        let keys = clip.morph_tracks.entry(name.clone()).or_default();
        let weight = o.manual_morphs.remove(&index).unwrap_or_else(|| {
            if keys.is_empty() {
                0.
            } else {
                sample_morph(keys, frame as f64)
            }
        });
        let key = MorphKeyframe { frame, weight };
        match keys.binary_search_by_key(&frame, |k| k.frame) {
            Ok(i) => keys[i] = key,
            Err(i) => keys.insert(i, key),
        };
        if existing.is_none() {
            m.morph_tracks.push((index, name));
        }
    } else {
        let Some(i) = existing else { return Ok(false) };
        let keys = clip.morph_tracks.get_mut(&name).unwrap();
        let Ok(j) = keys.binary_search_by_key(&frame, |k| k.frame) else {
            return Ok(false);
        };
        keys.remove(j);
        if keys.is_empty() {
            clip.morph_tracks.remove(&name);
            m.morph_tracks.remove(i);
        }
    }
    m.playback.set_playing(false);
    m.playback.seek(frame);
    Ok(true)
}
