use super::HeadVertexCtx;
use crate::live2d::deformer::{kinematics::FrameKinematics, part_deform::RuntimePart};
use crate::live2d::grip_glue::sample_grid;
use crate::live2d::{
    math::{simple_head_layer_depth, smoothstep01},
    roles::PartRole,
};

/// The scalp band shares the face projection. Only the free length receives
/// strand motion, collision correction and the authored foreground depth.
pub(super) fn project(
    ctx: &HeadVertexCtx<'_>,
    role: PartRole,
    index: usize,
    rest: [f32; 2],
) -> Option<([f32; 2], [f32; 2], bool)> {
    // When upstream SkullSurface is active, non-strand hair goes directly through
    // SkullSurface (HAIR_KEYFORMS) in `part_deform_head.rs` so forehead & bangs lock.
    if ctx.kin.skull.is_some() && ctx.strand.is_none() {
        return None;
    }
    let surface = ctx.kin.surface?;
    if !matches!(
        role,
        PartRole::HairBangs
            | PartRole::HairSide
            | PartRole::HairBackStrand
            | PartRole::BackHairWarp
            | PartRole::Ahoge
    ) && !(role == PartRole::FallbackHead
        && ctx.part.meta.group == "hair"
        && ctx.strand.is_some())
    {
        return None;
    }
    let bind = ctx.part.strand_bindings.get(index).copied();
    if role == PartRole::Ahoge && bind.is_none() {
        return None;
    }
    // Overlapping fringe layers (e.g. main bangs + center bangs) must share the
    // exact same world-space release curve from their common scalp contact Y so
    // they never split apart or separate from the forehead at large angles.
    let mut free = if role == PartRole::HairBangs
        && let Some(contact) = ctx.part.fringe_contact_y
    {
        let eye_y = ctx
            .kin
            .contour
            .as_ref()
            .map(|m| m.profile.eye)
            .unwrap_or(ctx.anchors.bangs_top_y + ctx.anchors.bangs_h);
        let span = (eye_y - contact).max(36.0);
        smoothstep01(0.0, span * 0.90 * ctx.kin.root_blend, rest[1] - contact)
    } else {
        let progress = if let Some(bind) = bind {
            bind.seg as f32 + bind.t
        } else if role == PartRole::HairBangs {
            let bounds = ctx.part.meta.bounds;
            (rest[1] - ctx.root_y) / (bounds.y + bounds.h - ctx.root_y).max(1.0) * 3.0
        } else {
            return None;
        };
        // Keep a finite contact band so triangles straddling the anchor
        // interpolate between pinned vertices on both sides.
        smoothstep01(0.25, 1.0, progress / ctx.kin.root_blend)
    };
    if role == PartRole::HairBangs {
        free *= temple_bangs_scale(ctx, rest[0]);
    } else if role == PartRole::HairSide {
        free *= temple_side_scale(ctx, rest[0], rest[1]);
    }

    let scalp = ctx.kin.scalp_depth;
    let raw_depth = ctx
        .kin
        .depth
        .unwrap_or_else(|| simple_head_layer_depth(role));
    // Keep foreground bangs hugging the forehead instead of floating far off
    // the scalp on large yaw/pitch turns.
    let target_depth = if role == PartRole::HairBangs && ctx.kin.contour.is_some() {
        scalp + (raw_depth - scalp).clamp(-0.08, 0.08)
    } else {
        raw_depth
    };
    let depth = scalp + (target_depth - scalp) * free;

    if free == 0.0 {
        let pt = if ctx.kin.skull.is_some() {
            ctx.kin.apply_head_transform(rest[0], rest[1], role)
        } else {
            ctx.kin.place(surface.project(rest, scalp, None))
        };
        return Some((pt, rest, true));
    }
    let mut local = rest;
    if let Some((motion, _, _)) = ctx.strand {
        let mut offset = bind.map_or_else(|| motion.offset(rest), |b| motion.offset_bound(b));
        // Prevent rigid-pendulum arc shortening and vertical compression from
        // pulling forehead bangs upward off the brow line during head motion.
        if role == PartRole::HairBangs && offset[1] < 0.0 {
            offset[1] *= 0.35;
        }
        let lag = 1.0 + ctx.strand_lag * 0.25;
        let moved = [
            rest[0] + offset[0] * lag * free,
            rest[1] + offset[1] * lag * free,
        ];
        local = motion.apply_keep_out(rest, moved);
    } else if role == PartRole::HairBangs {
        let bounds = ctx.anchors;
        let gv = ((rest[1] - bounds.bangs_top_y) / bounds.bangs_h.max(1.0)).clamp(0.0, 1.0);
        let tw = ((gv - 0.18) / 0.82).max(0.0).powf(1.65) * free;
        local[0] += ctx.hair_front * 15.0 * tw * (1.0 + ctx.strand_lag * 0.4);
        local[1] -= ctx.hair_front.abs() * 2.8 * tw;
    }
    let mut point = if ctx.kin.skull.is_some() {
        ctx.kin.apply_head_transform(local[0], local[1], role)
    } else {
        ctx.kin.place(surface.project(local, depth, None))
    };
    if role != PartRole::HairBangs {
        point = ctx.kin.relax_hair(point[0], point[1], rest[1]);
    }
    Some((point, local, true))
}

/// Taper strand sway to zero along the outer temple perimeter of wide forehead
/// bangs sheets so they stay anchored to the temple hairline while inner bangs sway freely.
#[inline]
pub(super) fn temple_bangs_scale(ctx: &HeadVertexCtx<'_>, x: f32) -> f32 {
    let Some(fb) = ctx.anchors.face_base_bounds else {
        return 1.0;
    };
    if ctx.part.meta.bounds.w <= fb.w * 0.75 {
        return 1.0;
    }
    let face_cx = fb.x + fb.w * 0.5;
    let face_hw = (fb.w * 0.5).max(24.0);
    1.0 - smoothstep01(face_hw * 0.58, face_hw * 0.90, (x - face_cx).abs())
}

/// Pin foreground side-hair layers (cheek locks and temple curls drawn in front
/// of `face_base`) along their shared vertical temple seam so independent hair
/// chains cannot part and expose the side of the face, while outer wing curls
/// and lower hanging tips keep full secondary motion.
#[inline]
pub(super) fn temple_side_scale(ctx: &HeadVertexCtx<'_>, x: f32, y: f32) -> f32 {
    let Some(fb) = ctx.anchors.face_base_bounds else {
        return 1.0;
    };
    if ctx
        .anchors
        .face_base_z
        .is_some_and(|fz| ctx.part.meta.z_index <= fz)
    {
        return 1.0;
    }
    let face_cx = fb.x + fb.w * 0.5;
    let face_hw = (fb.w * 0.5).max(24.0);
    let seam_r = face_hw * 0.92;
    let dist_x = ((x - face_cx).abs() - seam_r).abs();
    let in_seam_x = 1.0 - smoothstep01(face_hw * 0.12, face_hw * 0.34, dist_x);
    if in_seam_x <= 0.0 {
        return 1.0;
    }
    let eye_y = ctx
        .kin
        .contour
        .as_ref()
        .map(|m| m.profile.eye)
        .unwrap_or(ctx.anchors.eye_center_y);
    let in_seam_y = 1.0 - smoothstep01(eye_y + face_hw * 0.20, eye_y + face_hw * 0.62, y);
    1.0 - in_seam_x * in_seam_y
}

// Overlapping fringe layers can have different chain anchors and grid sizes.
// Keep the deepest shared root and at least one cell below it on the scalp.
pub(in crate::live2d::deformer) fn bind_fringe(parts: &mut [RuntimePart], fringe: &[usize]) {
    for &index in fringe {
        let bounds = parts[index].meta.bounds;
        let mut contact = parts[index].meta.pivot[1];
        for &other in fringe {
            let part = &parts[other];
            let b = part.meta.bounds;
            if b.x < bounds.x + bounds.w
                && b.x + b.w > bounds.x
                && b.y < bounds.y + bounds.h
                && b.y + b.h > bounds.y
            {
                let cell = b.h / part.meta.mesh_rows.max(1) as f32;
                contact = contact.max(part.meta.pivot[1] + cell);
            }
        }
        if contact < bounds.y + bounds.h && contact > bounds.y {
            parts[index].fringe_contact_y = Some(contact);
        }
    }
}

// Sample the actual face triangles so differing tessellations, authored
// residuals and body camera transforms cannot open the root seam.
pub(in crate::live2d::deformer) fn attach_fringe(
    parts: &mut [RuntimePart],
    fringe: &[usize],
    kin: &FrameKinematics,
) {
    let Some(index) = parts
        .iter()
        .position(|p| p.role == PartRole::FaceBase && p.meta.visible)
    else {
        return;
    };
    let (before, tail) = parts.split_at_mut(index);
    let (face, after) = tail.split_first_mut().unwrap();
    let grid = &face.grid;
    if face.meta.turn.legacy || face.base_positions.len() != 2 * (grid.cols + 1) * (grid.rows + 1) {
        return;
    }
    let margin_x = (grid.w * 0.08).max(8.0);
    let margin_y = (grid.h * 0.06).max(8.0);
    for &i in fringe {
        let part = if i < index {
            &mut before[i]
        } else {
            &mut after[i - index - 1]
        };
        let Some(contact) = part.fringe_contact_y else {
            continue;
        };
        if part.meta.turn.legacy || !part.meta.visible {
            continue;
        }
        let cell = part.grid.h / part.grid.rows.max(1) as f32;
        for (rest, out) in part
            .base_positions
            .chunks_exact(2)
            .zip(part.deformed_positions.chunks_exact_mut(2))
        {
            let (x, y) = (rest[0], rest[1]);
            if x < grid.x || x > grid.x + grid.w || y < grid.y || y > contact + cell {
                continue;
            }
            let target = sample_grid(grid, &face.deformed_positions, x, y);
            let w_bottom = 1.0 - smoothstep01(contact, contact + cell, y);
            // Smoothly taper near face_base's outer bounds so outer scalp
            // vertices outside the face box never show a hard crease.
            let w_left = smoothstep01(grid.x, grid.x + margin_x, x);
            let w_right = 1.0 - smoothstep01(grid.x + grid.w - margin_x, grid.x + grid.w, x);
            let w_top = smoothstep01(grid.y, grid.y + margin_y, y);
            let weight = w_bottom * w_left * w_right * w_top;
            if weight <= 0.0 {
                continue;
            }
            let base = kin.apply_head_transform(x, y, PartRole::FaceBase);
            let base = kin.body_shift.project(base[0], base[1], 1.0).0;
            for j in 0..2 {
                out[j] += (target[j] - base[j]) * weight;
            }
        }
    }
}

// Keep foreground cheek/temple side-hair roots stitched to the overlapping
// main bangs mesh so independent physics strands never split open a horizontal
// forehead seam during head or hair motion.
pub(in crate::live2d::deformer) fn attach_side_to_fringe(
    parts: &mut [RuntimePart],
    fringe: &[usize],
) {
    let Some(fringe_idx) = fringe
        .iter()
        .copied()
        .filter(|&i| {
            let p = &parts[i];
            p.meta.visible
                && !p.meta.turn.legacy
                && p.base_positions.len() == 2 * (p.grid.cols + 1) * (p.grid.rows + 1)
        })
        .max_by(|&a, &b| parts[a].meta.bounds.w.total_cmp(&parts[b].meta.bounds.w))
    else {
        return;
    };
    let face_z = parts
        .iter()
        .find(|p| p.role == PartRole::FaceBase && p.meta.visible)
        .map(|p| p.meta.z_index);

    let (before, tail) = parts.split_at_mut(fringe_idx);
    let (main_fringe, after) = tail.split_first_mut().unwrap();
    let fg = &main_fringe.grid;
    let margin_x = (fg.w * 0.06).max(8.0);

    for part in before.iter_mut().chain(after.iter_mut()) {
        if part.role != PartRole::HairSide
            || !part.meta.visible
            || part.meta.turn.legacy
            || face_z.is_some_and(|fz| part.meta.z_index <= fz)
        {
            continue;
        }
        let b = part.meta.bounds;
        if b.x >= fg.x + fg.w || b.x + b.w <= fg.x || b.y < fg.y || b.y >= fg.y + fg.h {
            continue;
        }
        let seam_hi = (fg.y + fg.h).min(b.y + b.h * 0.55);
        let seam_lo = (b.y + b.h * 0.15).min(seam_hi);
        let seam_y = part.meta.pivot[1].clamp(seam_lo, seam_hi);
        let transition = (b.y + b.h - seam_y).min(120.0).max(24.0);
        let is_grid =
            part.base_positions.len() == 2 * (part.grid.cols + 1) * (part.grid.rows + 1);
        let original = is_grid.then(|| part.deformed_positions.clone());

        for (rest, out) in part
            .base_positions
            .chunks_exact(2)
            .zip(part.deformed_positions.chunks_exact_mut(2))
        {
            let (x, y) = (rest[0], rest[1]);
            if x < fg.x || x > fg.x + fg.w {
                continue;
            }
            let w_x = smoothstep01(fg.x, fg.x + margin_x, x)
                * (1.0 - smoothstep01(fg.x + fg.w - margin_x, fg.x + fg.w, x));
            if w_x <= 0.0 {
                continue;
            }
            // Sample the *displacement* at the same height throughout the
            // overlapping region, then fade the seam gradually into the tip.
            // Never clamp a vertex position to an edge of the fringe: that
            // collapses adjacent rows and stretches the hair texture.
            let sample_y = y.min(seam_hi);
            let w_y = 1.0 - smoothstep01(0.0, transition, (y - seam_y).max(0.0));
            let w = w_x * w_y;
            if w <= 0.0 {
                continue;
            }
            let target = sample_grid(fg, &main_fringe.deformed_positions, x, sample_y);
            if let Some(orig) = original.as_deref() {
                let source = sample_grid(&part.grid, orig, x, sample_y);
                out[0] += (target[0] - source[0]) * w;
                out[1] += (target[1] - source[1]) * w;
            } else if y <= seam_y {
                out[0] += (target[0] - out[0]) * w;
                out[1] += (target[1] - out[1]) * w;
            }
        }
    }
}
