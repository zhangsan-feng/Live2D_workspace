use crate::live2d::LoadedPartTexture;
use avatar_core::live2d::{
    RigManifest,
    head_turn::contour::Profile,
    roles::{PartRole, resolve_role},
};
use std::sync::Arc;

pub fn cache(rig: &mut RigManifest, textures: &mut [LoadedPartTexture]) {
    if !rig.face_turn.contour.enabled {
        return;
    }
    let Some((index, part)) = rig.parts.iter().enumerate().find(|(_, p)| {
        !p.turn.legacy
            && resolve_role(
                &p.id,
                &p.group,
                p.role.as_deref(),
                p.side.as_deref(),
                p.role_as.as_deref(),
            )
            .role
                == PartRole::FaceBase
    }) else {
        return;
    };
    let tex = &textures[index];
    let b = part.bounds;
    let (w, h) = (tex.width as usize, tex.height as usize);
    if w < 8 || h < 8 || b.w <= 0. || b.h <= 0. {
        return;
    }
    let step = b.h / h as f32;
    let mut rows = Vec::new();
    let mut first = 0;
    for (i, row) in tex.rgba8_premul.chunks_exact(4 * w).enumerate() {
        let mut pixels = row.chunks_exact(4);
        let Some(l) = pixels.position(|p| p[3] >= 128) else {
            continue;
        };
        let r = pixels
            .rposition(|p| p[3] >= 128)
            .map_or(l + 1, |j| j + l + 2);
        if rows.is_empty() {
            first = i;
        }
        if i - first > rows.len() + h / 12 {
            return;
        }
        let edge = [
            b.x + b.w * l as f32 / w as f32,
            b.x + b.w * r as f32 / w as f32,
        ];
        rows.resize(i - first, rows.last().copied().unwrap_or(edge));
        rows.push(edge);
    }
    if rows.len() < h / 3 {
        return;
    }
    let top = b.y + (first as f32 + 0.5) * step;
    let chin = top + step * (rows.len() - 1) as f32;
    let eye = (rig.eye_l_center[1] + rig.eye_r_center[1]) * 0.5;
    if !(top < eye && eye < chin && chin - eye > step * 5.) {
        return;
    }
    // Limit abrupt edge changes from stray opaque pixels in both directions.
    let max_delta = step * 2.5;
    for forward in [true, false] {
        for j in 1..rows.len() {
            let i = if forward { j } else { rows.len() - 1 - j };
            let previous = rows[if forward { i - 1 } else { i + 1 }];
            for side in 0..2 {
                rows[i][side] =
                    rows[i][side].clamp(previous[side] - max_delta, previous[side] + max_delta);
            }
        }
    }
    let raw = rows.clone();
    for (i, row) in rows.iter_mut().enumerate() {
        let radius = 2.min(i).min(raw.len() - 1 - i);
        for side in 0..2 {
            row[side] = raw[i - radius..=i + radius]
                .iter()
                .map(|p| p[side])
                .sum::<f32>()
                / (2 * radius + 1) as f32;
        }
    }
    let width = rows.iter().map(|p| p[1] - p[0]).fold(0., f32::max);
    if width < b.w * 0.25 || rows.last().unwrap()[1] - rows.last().unwrap()[0] > width * 0.6 {
        return;
    }
    let jaw = (eye + 0.54 * (chin - eye))
        .max(rig.mouth_center[1] - 0.08 * (chin - eye))
        .min(eye + 0.75 * (chin - eye));
    super::neck::clear_duplicate(rig, textures, index, eye, chin);
    let face = &mut rig.face_turn;
    let eye_mid = (rig.eye_l_center[0] + rig.eye_r_center[0]) * 0.5;
    let center = eye_mid.clamp(b.x + 0.4 * b.w, b.x + 0.6 * b.w);
    face.center.get_or_insert([center, (top + chin) * 0.5]);
    face.radius.get_or_insert([width * 0.5, (chin - top) * 0.5]);
    if face.version == 1 {
        face.version = 2;
        face.inheritance[2] = 1.;
    }
    face.profile = Some(Arc::new(Profile {
        rows,
        top,
        step,
        eye,
        jaw,
        chin,
        width,
    }));
    // The last ten percent of a painted jaw can fit inside a single
    // authored cell. Sample it at several heights, keeping explicit meshes.
    let part = &mut rig.parts[index];
    if part.mesh.is_none() && part.grip.is_none() {
        let cols = part.mesh_cols.max(32);
        let rows = part
            .mesh_rows
            .max((b.h * 20. / (chin - eye)).ceil().clamp(32., 72.) as usize);
        if (cols + 1).saturating_mul(rows + 1) <= u16::MAX as usize {
            part.mesh_cols = cols;
            part.mesh_rows = rows;
        }
    }
    rig.capabilities.head9axis = true;
}
