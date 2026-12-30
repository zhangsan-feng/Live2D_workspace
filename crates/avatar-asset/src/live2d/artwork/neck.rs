//! Some cutouts retain a copy of the painted chin on the neck underneath.
//! Only repair a matching patch concealed by fully opaque skin at rest.
use crate::live2d::LoadedPartTexture;
use avatar_core::live2d::{
    RigManifest,
    roles::{PartRole, resolve_role},
};

pub(super) fn clear_duplicate(
    rig: &RigManifest,
    textures: &mut [LoadedPartTexture],
    face_index: usize,
    eye: f32,
    chin: f32,
) {
    let skin = &rig.parts[face_index];
    if !skin.visible || skin.opacity < 1. || skin.mesh.is_some() || skin.clip_by.is_some() {
        return;
    }
    let Some(i) = rig.parts[..face_index].iter().position(|p| {
        resolve_role(
            &p.id,
            &p.group,
            p.role.as_deref(),
            p.side.as_deref(),
            p.role_as.as_deref(),
        )
        .role
            == PartRole::BodyInner
    }) else {
        return;
    };
    let (under, above) = textures.split_at_mut(face_index);
    let face = &above[0];
    let neck = &mut under[i];
    let b = rig.parts[i].bounds;
    let f = skin.bounds;
    // Only aligned grids permit exact comparison of the two paintings.
    if [b.w, b.h, f.w, f.h]
        != [
            neck.width as f32,
            neck.height as f32,
            face.width as f32,
            face.height as f32,
        ]
        || rig.parts[i].mesh.is_some()
    {
        return;
    }
    let (dx, dy) = (b.x - f.x, b.y - f.y);
    if dx.fract() != 0. || dy.fract() != 0. {
        return;
    }
    let span = chin - eye;
    let start = (chin - b.y - span * 0.32) as usize;
    let end = (chin - b.y).floor() as usize;
    let below = end + (span * 0.08).ceil() as usize;
    let width = neck.width as usize;
    if below >= neck.height as usize || start + 8 >= end {
        return;
    }
    let offset = |x, y| 4 * (y * width + x);
    let face_pixel = |x: usize, y: usize| {
        let col = x as i32 + dx as i32;
        let row = y as i32 + dy as i32;
        if !(0..face.width as i32).contains(&col) || !(0..face.height as i32).contains(&row) {
            return None;
        }
        let j = (row as usize * face.width as usize + col as usize) * 4;
        let pixel = &face.rgba8_premul[j..j + 4];
        (pixel[3] == 255).then_some(pixel)
    };
    // Require a wide run of matching RGB under the jaw, distinctly
    // brighter than the neck above it. Similar overall skin tone is not enough.
    let mut matched_rows = 0;
    for y in start + 1..end {
        let mut opaque = 0;
        let mut matched = 0;
        for x in 0..width {
            let Some(fg) = face_pixel(x, y) else { continue };
            opaque += 1;
            let bg = &neck.rgba8_premul[offset(x, y)..][..4];
            let prior = &neck.rgba8_premul[offset(x, start)..][..4];
            if bg[3] == 255
                && prior[3] == 255
                && bg[1].saturating_sub(prior[1]) > 24
                && (0..3).all(|k| fg[k].abs_diff(bg[k]) <= 16)
            {
                matched += 1;
            }
        }
        if matched as f32 > span * 0.10 && matched * 4 >= opaque * 3 {
            matched_rows += 1;
        }
    }
    if (matched_rows as f32) < span * 0.09 {
        return;
    }

    for x in 0..width {
        let a = offset(x, start);
        let b = offset(x, below);
        let pixels = &mut neck.rgba8_premul;
        if pixels[a + 3] != 255 || pixels[b + 3] != 255 {
            continue;
        }
        for y in start + 1..=end {
            let j = offset(x, y);
            if pixels[j + 3] != 255 || face_pixel(x, y).is_none() {
                continue;
            }
            let t = (y - start) as f32 / (below - start) as f32;
            for k in 0..3 {
                pixels[j + k] =
                    ((1. - t) * pixels[a + k] as f32 + t * pixels[b + k] as f32).round() as u8;
            }
        }
    }
}
