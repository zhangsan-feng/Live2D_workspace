//! Single-pass Live2D frame planner: deduplicates all clip masks into R8Unorm 2D array
//! layers rendered upfront, then emits ONE flat main draw list with zero render-pass breaks.

use avatar_core::live2d::{Live2DDrawItem, Live2DFrameOutput, PartBlendMode};

use super::gpu_types::{DrawUniform, DrawUniformPool};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawKind {
    Normal,
    Multiply,
    Shadow,
    Wireframe,
    Hand3D(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaskKind {
    AntiAliased,
    SoftAlpha,
}

#[derive(Clone, Copy)]
pub(crate) struct PlannedDraw {
    pub kind: DrawKind,
    pub part_index: usize,
    pub index_start: u32,
    pub index_count: u32,
    pub uniform_offset: u32,
}

pub(crate) struct MaskLayerPlan {
    pub layer_index: u32,
    pub kind: MaskKind,
    pub draws: Vec<PlannedDraw>,
}

pub(crate) struct FramePlan {
    pub mask_layers: Vec<MaskLayerPlan>,
    pub main_draws: Vec<PlannedDraw>,
}

/// Plans all deduplicated mask layers and ONE single main-pass draw sequence for a frame.
pub(crate) fn plan_frame(
    draw_pool: &mut DrawUniformPool,
    frame: &Live2DFrameOutput,
    item_by_part: &[Option<usize>],
    show_wireframe: bool,
    has_wire_indices: bool,
) -> FramePlan {
    let mut mask_layers: Vec<MaskLayerPlan> = Vec::with_capacity(8);
    let mut main_draws: Vec<PlannedDraw> = Vec::with_capacity(frame.draw_items.len() + 32);
    // Maps `(part_index, alpha_cutoff_bits)` -> assigned array layer index.
    let mut mask_slot_by_part: Vec<(usize, u32, u32)> = Vec::with_capacity(8);
    let mut hand3d_emitted = [false; 2];
    let mut last_hand_slot = [None::<usize>; 2];
    for (idx, item) in frame.draw_items.iter().enumerate() {
        if item.index_count > 0
            && let Some(side) = item.hand3d_side
            && (side as usize) < 2
        {
            last_hand_slot[side as usize] = Some(idx);
        }
    }

    for (item_idx, item) in frame.draw_items.iter().enumerate() {
        if item.index_count == 0 {
            continue;
        }
        // When fully switched to 3D (`blend >= 0.995`), split 2D `hand_*` strips are hidden
        // and replaced in-place by the 16-bone 3D hand at their exact Z slot.
        // During the ~150ms crossfade (`blend < 0.995`), 2D strips fade out underneath and
        // the 3D hand composites cleanly on top right after the final strip of that hand.
        let mut draw_opacity = item.opacity;
        if item.hand3d_replace
            && let Some(side) = item.hand3d_side
        {
            let s = side as usize;
            if let Some(h3d) = frame.hand3d.get(s).and_then(|o| *o) {
                if h3d.blend >= 0.995 {
                    if !hand3d_emitted[s] {
                        hand3d_emitted[s] = true;
                        main_draws.push(PlannedDraw {
                            kind: DrawKind::Hand3D(s),
                            part_index: item.part_index,
                            index_start: 0,
                            index_count: 0,
                            uniform_offset: 0,
                        });
                    }
                    continue;
                }
                draw_opacity *= (1.0 - h3d.blend * h3d.blend).clamp(0.0, 1.0);
            }
        }
        let (use_clip, mask_layer) = if let Some(mask_part_idx) = item.clip_by_index {
            if let Some(layer) = get_or_add_part_mask(
                &mut mask_layers,
                &mut mask_slot_by_part,
                draw_pool,
                frame,
                item_by_part,
                mask_part_idx,
                0.22,
            ) {
                (if item.clip_invert { 2 } else { 1 }, layer)
            } else {
                (0, 0)
            }
        } else {
            (0, 0)
        };

        let off = draw_pool.push(DrawUniform {
            offset_and_clip: [0.0, 0.0, item.v_clip[0], item.v_clip[1]],
            fx0: [
                draw_opacity,
                item.led_glow,
                item.sparkle_boost,
                item.cheek_blush,
            ],
            shadow_col: [0.0; 4],
            multiply: item.color.multiply_uniform(),
            screen: item.color.screen_uniform(),
            flags: [0, use_clip, mask_layer, 0],
        });
        main_draws.push(PlannedDraw {
            kind: match item.blend {
                PartBlendMode::Normal => DrawKind::Normal,
                PartBlendMode::Multiply => DrawKind::Multiply,
            },
            part_index: item.part_index,
            index_start: item.index_start,
            index_count: item.index_count,
            uniform_offset: off,
        });

        // Unsplit wrist-clipped `arm_*` layers or crossfading 2D hand strips draw all 2D strips
        // first, then composite the 16-bone 3D hand immediately after the final strip at that Z slot.
        if let Some(side) = item.hand3d_side {
            let s = side as usize;
            if s < 2
                && last_hand_slot[s] == Some(item_idx)
                && frame.hand3d[s].is_some()
                && !hand3d_emitted[s]
            {
                hand3d_emitted[s] = true;
                main_draws.push(PlannedDraw {
                    kind: DrawKind::Hand3D(s),
                    part_index: item.part_index,
                    index_start: 0,
                    index_count: 0,
                    uniform_offset: 0,
                });
            }
        }

        // Soft 2.5D forearm-over-upper-arm depth shadow clipped strictly to the upper arm mask
        // (zero background bleed, zero extra render passes).
        if matches!(item.arm_shadow_role, 1 | 2) {
            let side = (item.arm_shadow_role - 1) as usize;
            let sh_base = frame.arm_shadow.alpha[side];
            let caster_role = item.arm_shadow_role + 2;
            if sh_base > 0.006
                && frame
                    .draw_items
                    .iter()
                    .any(|c| c.arm_shadow_role == caster_role && c.opacity > 0.02)
                && let Some(arm_layer) = get_or_add_part_mask(
                    &mut mask_layers,
                    &mut mask_slot_by_part,
                    draw_pool,
                    frame,
                    item_by_part,
                    item.part_index,
                    0.20,
                )
            {
                let sh_off = frame.arm_shadow.offset[side];
                for caster in &frame.draw_items {
                    if caster.arm_shadow_role != caster_role || caster.index_count == 0 {
                        continue;
                    }
                    let sh_alpha = (sh_base * caster.opacity * draw_opacity).clamp(0.0, 0.30);
                    if sh_alpha <= 0.004 {
                        continue;
                    }
                    let off = draw_pool.push(DrawUniform {
                        offset_and_clip: [sh_off[0], sh_off[1], 0.0, 0.0],
                        fx0: [sh_alpha, 0.0, 0.0, 0.0],
                        shadow_col: [0.56, 0.36, 0.42, 0.0],
                        multiply: [1.0;4],
                        screen: [0.0;4],
                        flags: [3, 1, arm_layer, 0],
                    });
                    main_draws.push(PlannedDraw {
                        kind: DrawKind::Shadow,
                        part_index: caster.part_index,
                        index_start: caster.index_start,
                        index_count: caster.index_count,
                        uniform_offset: off,
                    });
                }
            }
        }

        // Bangs shadow right after face_base, clipped to face_base's deduplicated mask layer.
        if item.is_face_base && frame.bangs_shadow_alpha > 0.005 && !frame.fringe_indices.is_empty()
        {
            let casters = collect_fringe_casters(frame, item_by_part);
            if !casters.is_empty()
                && let Some(face_layer) = get_or_add_part_mask(
                    &mut mask_layers,
                    &mut mask_slot_by_part,
                    draw_pool,
                    frame,
                    item_by_part,
                    item.part_index,
                    0.2,
                )
            {
                for caster in casters {
                    let sh_alpha = (frame.bangs_shadow_alpha * caster.opacity).clamp(0.0, 1.0);
                    if sh_alpha <= 0.004 {
                        continue;
                    }
                    let off = draw_pool.push(DrawUniform {
                        offset_and_clip: [
                            frame.bangs_shadow_offset[0],
                            frame.bangs_shadow_offset[1],
                            0.0,
                            0.0,
                        ],
                        fx0: [sh_alpha, 0.0, 0.0, 0.0],
                        shadow_col: [
                            frame.bangs_shadow_color[0],
                            frame.bangs_shadow_color[1],
                            frame.bangs_shadow_color[2],
                            0.0,
                        ],
                        multiply: [1.0;4],
                        screen: [0.0;4],
                        flags: [3, 1, face_layer, 0],
                    });
                    main_draws.push(PlannedDraw {
                        kind: DrawKind::Shadow,
                        part_index: caster.part_index,
                        index_start: caster.index_start,
                        index_count: caster.index_count,
                        uniform_offset: off,
                    });
                }
            }
        }

        // Lash & brow subtle visibility through bangs right after the last drawn fringe layer.
        if item.is_fringe_last
            && (!frame.lash_through_indices.is_empty() || !frame.brow_indices.is_empty())
        {
            let mut fringe_draws = Vec::new();
            for &fidx in &frame.fringe_indices {
                if let Some(fi) = item_by_part
                    .get(fidx)
                    .and_then(|o| *o)
                    .map(|di| &frame.draw_items[di])
                    && fi.opacity > 0.02
                {
                    let off = draw_pool.push(DrawUniform {
                        offset_and_clip: [0.0; 4],
                        fx0: [fi.opacity, 0.0, 0.0, 0.0],
                        shadow_col: [0.0; 4],
                        multiply: [1.0;4],
                        screen: [0.0;4],
                        flags: [6, 0, 0, 0],
                    });
                    fringe_draws.push(PlannedDraw {
                        kind: DrawKind::Normal,
                        part_index: fi.part_index,
                        index_start: fi.index_start,
                        index_count: fi.index_count,
                        uniform_offset: off,
                    });
                }
            }
            if !fringe_draws.is_empty() {
                let fringe_layer = mask_layers.len() as u32;
                mask_layers.push(MaskLayerPlan {
                    layer_index: fringe_layer,
                    kind: MaskKind::SoftAlpha,
                    draws: fringe_draws,
                });

                push_over_fringe_draws(
                    draw_pool,
                    frame,
                    item_by_part,
                    &frame.lash_through_indices,
                    0.28,
                    fringe_layer,
                    &mut main_draws,
                );
                push_over_fringe_draws(
                    draw_pool,
                    frame,
                    item_by_part,
                    &frame.brow_indices,
                    0.68,
                    fringe_layer,
                    &mut main_draws,
                );
            }
        }
    }

    if show_wireframe && has_wire_indices {
        for item in &frame.draw_items {
            if item.wire_index_count == 0 || item.opacity < 0.05 {
                continue;
            }
            if item.hand3d_replace
                && let Some(side) = item.hand3d_side
                && frame
                    .hand3d
                    .get(side as usize)
                    .and_then(|o| *o)
                    .is_some_and(|h| h.blend >= 0.995)
            {
                continue;
            }
            let off = draw_pool.push(DrawUniform {
                offset_and_clip: [0.0; 4],
                fx0: [0.42, 0.0, 0.0, 0.0],
                shadow_col: [0.22, 0.85, 1.0, 0.0],
                multiply: [1.0;4],
                screen: [0.0;4],
                flags: [1, 0, 0, 0],
            });
            main_draws.push(PlannedDraw {
                kind: DrawKind::Wireframe,
                part_index: item.part_index,
                index_start: item.wire_index_start,
                index_count: item.wire_index_count,
                uniform_offset: off,
            });
        }
    }

    FramePlan {
        mask_layers,
        main_draws,
    }
}

#[allow(clippy::too_many_arguments)]
fn get_or_add_part_mask(
    mask_layers: &mut Vec<MaskLayerPlan>,
    mask_slot_by_part: &mut Vec<(usize, u32, u32)>,
    draw_pool: &mut DrawUniformPool,
    frame: &Live2DFrameOutput,
    item_by_part: &[Option<usize>],
    part_idx: usize,
    cutoff: f32,
) -> Option<u32> {
    let cutoff_bits = cutoff.to_bits();
    if let Some(&(_, _, layer)) = mask_slot_by_part
        .iter()
        .find(|&&(p, c, _)| p == part_idx && c == cutoff_bits)
    {
        return Some(layer);
    }
    let mask_item = item_by_part
        .get(part_idx)
        .and_then(|o| *o)
        .map(|di| &frame.draw_items[di])
        .or_else(|| frame.mask_sources.iter().find(|item| item.part_index == part_idx))?;
    let layer_index = mask_layers.len() as u32;
    let off = draw_pool.push(DrawUniform {
        offset_and_clip: [0.0; 4],
        fx0: [1.0, 0.0, 0.0, 0.0],
        shadow_col: [0.0, 0.0, 0.0, cutoff],
        multiply: [1.0;4],
        screen: [0.0;4],
        flags: [4, 0, 0, 0],
    });
    mask_layers.push(MaskLayerPlan {
        layer_index,
        kind: MaskKind::AntiAliased,
        draws: vec![PlannedDraw {
            kind: DrawKind::Normal,
            part_index: mask_item.part_index,
            index_start: mask_item.index_start,
            index_count: mask_item.index_count,
            uniform_offset: off,
        }],
    });
    mask_slot_by_part.push((part_idx, cutoff_bits, layer_index));
    Some(layer_index)
}

fn push_over_fringe_draws(
    draw_pool: &mut DrawUniformPool,
    frame: &Live2DFrameOutput,
    item_by_part: &[Option<usize>],
    indices: &[usize],
    alpha_scale: f32,
    mask_layer: u32,
    main_draws: &mut Vec<PlannedDraw>,
) {
    for &pidx in indices {
        if let Some(it) = item_by_part
            .get(pidx)
            .and_then(|o| *o)
            .map(|di| &frame.draw_items[di])
        {
            let a = it.opacity * alpha_scale;
            if a > 0.005 {
                let off = draw_pool.push(DrawUniform {
                    offset_and_clip: [0.0; 4],
                    fx0: [a, 0.0, 0.0, 0.0],
                    shadow_col: [0.0; 4],
                    multiply: it.color.multiply_uniform(),
                    screen: it.color.screen_uniform(),
                    flags: [0, 1, mask_layer, 0],
                });
                main_draws.push(PlannedDraw {
                    kind: DrawKind::Normal,
                    part_index: it.part_index,
                    index_start: it.index_start,
                    index_count: it.index_count,
                    uniform_offset: off,
                });
            }
        }
    }
}

fn collect_fringe_casters(
    frame: &Live2DFrameOutput,
    item_by_part: &[Option<usize>],
) -> Vec<Live2DDrawItem> {
    let mut main_casters = Vec::new();
    let mut all_casters = Vec::new();
    for &fidx in &frame.fringe_indices {
        if let Some(fi) = item_by_part
            .get(fidx)
            .and_then(|o| *o)
            .map(|di| frame.draw_items[di])
            && fi.opacity > 0.02
        {
            if fi.is_main_fringe {
                main_casters.push(fi);
            }
            all_casters.push(fi);
        }
    }
    if !main_casters.is_empty() {
        main_casters
    } else {
        all_casters
    }
}
