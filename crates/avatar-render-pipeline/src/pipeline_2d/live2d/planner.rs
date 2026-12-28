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

    for item in &frame.draw_items {
        if item.index_count == 0 {
            continue;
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
                item.opacity,
                item.led_glow,
                item.sparkle_boost,
                item.cheek_blush,
            ],
            shadow_col: [0.0; 4],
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
            let off = draw_pool.push(DrawUniform {
                offset_and_clip: [0.0; 4],
                fx0: [0.42, 0.0, 0.0, 0.0],
                shadow_col: [0.22, 0.85, 1.0, 0.0],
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
        .map(|di| &frame.draw_items[di])?;
    let layer_index = mask_layers.len() as u32;
    let off = draw_pool.push(DrawUniform {
        offset_and_clip: [0.0; 4],
        fx0: [1.0, 0.0, 0.0, 0.0],
        shadow_col: [0.0, 0.0, 0.0, cutoff],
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
