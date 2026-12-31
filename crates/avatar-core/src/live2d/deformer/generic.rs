//! Generic SP2D geometry evaluation: authored shapes -> data-driven part rules ->
//! ordered Warp -> skin -> posed node transforms. No character-part role or name controls geometry.
use super::*;
use crate::live2d::{
    keyforms::{blend_segment, eval_blend_scalar, map_deformer_point},
    layer_tree::{LayerTree2D, PhysicsOwnership, ResolvedLeaf, resolve_layer_tree_at},
    skeleton2d::{PartRuleChannel, ShaderEffectTarget},
};

fn map_local_warp(
    defs: &[RuntimeDeformer],
    states: &[DeformerState],
    index: usize,
    x: f32,
    y: f32,
) -> [f32; 2] {
    let def = &defs[index];
    let state = &states[index];
    if def.is_cubic_bezier && !state.resampled && !state.is_rotation && state.bw > 0.0 && state.bh > 0.0 {
        let u = (x - state.bx) / state.bw;
        let v = (y - state.by) / state.bh;
        if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
            if let (Ok(dx), Ok(dy)) = (
                def.live_dx.as_slice().try_into(),
                def.live_dy.as_slice().try_into(),
            ) {
                let delta = eval_cubic_warp_delta(u, v, dx, dy);
                return [x + delta[0], y + delta[1]];
            }
        }
    }
    map_deformer_point(states, index, x, y)
}

impl Live2DDeformState {
    fn evaluate_local_warps(&mut self, params: &Live2DParams, tree: Option<&LayerTree2D>) {
        for (i, def) in self.deformers.iter_mut().enumerate() {
            eval_keyforms_into(&def.keyforms, params, &mut def.live_dx, &mut def.live_dy);
            let mut rot = if def.is_rotation {
                eval_keyforms_rotation(&def.keyforms, params)
            } else {
                [0.0, 1.0]
            };
            for blend in &def.blends {
                if eval_keyforms_into(blend, params, &mut def.blend_dx, &mut def.blend_dy) {
                    for k in 0..def.live_dx.len() {
                        def.live_dx[k] += def.blend_dx[k];
                        def.live_dy[k] += def.blend_dy[k];
                    }
                }
                if def.is_rotation {
                    let r = eval_keyforms_rotation(blend, params);
                    rot[0] += r[0];
                    rot[1] += r[1] - 1.0;
                }
            }
            // Store an independent local mapping. The layer's effective stack
            // explicitly composes ancestors once rather than implicitly twice.
            let parent = self.deformer_states[i].parent.take();
            if warp_subdivision::update(def,&mut self.deformer_states,i,tree.and_then(|tree|tree.warp_subdivision.get(&def.id).copied()),rot) {
                // Retessellated independent local mapping.
            } else if def.is_cubic_bezier && def.live_dx.len() == 16 {
                let dx: [f32; 16] = def.live_dx.as_slice().try_into().unwrap();
                let dy: [f32; 16] = def.live_dy.as_slice().try_into().unwrap();
                for k in 0..16 {
                    let d =
                        eval_cubic_warp_delta((k % 4) as f32 / 3.0, (k / 4) as f32 / 3.0, &dx, &dy);
                    def.sample_dx[k] = d[0];
                    def.sample_dy[k] = d[1];
                }
                update_deformer_state(
                    &mut self.deformer_states,
                    i,
                    &def.sample_dx,
                    &def.sample_dy,
                    rot[0],
                    rot[1],
                );
            } else {
                update_deformer_state(
                    &mut self.deformer_states,
                    i,
                    &def.live_dx,
                    &def.live_dy,
                    rot[0],
                    rot[1],
                );
            }
            self.deformer_states[i].parent = parent;
        }
    }

    pub(super) fn evaluate_generic(
        &mut self,
        params: &Live2DParams,
        time: f32,
        hidden: &[String],
        tree: Option<&LayerTree2D>,
        animation_time: Option<f32>,
        out: &mut Live2DFrameOutput,
    ) {
        if params.reset_layers
            || self
                .last_eval_time
                .is_some_and(|t| time < t || time - t > 0.1)
        {
            self.reset_layers();
        }
        self.last_eval_time = Some(time);
        self.evaluate_local_warps(params,tree);
        let rig = self.shared_skin_cache.rig.clone();
        let eval = &rig.evaluation;

        let resolved = tree.filter(|t| !t.is_empty()).map(|t| {
            resolve_layer_tree_at(t, Some(params), &mut self.layer_tree_flip, animation_time)
        });
        out.isolated_groups = self.parts.iter().map(|p|resolved.as_ref().and_then(|r|r.for_part(&p.meta.id)).map_or_else(Vec::new,|l|l.isolated_groups.clone())).collect();
        self.last_node_animation.clear();
        self.last_node_animation_z.clear();
        self.last_node_physics_deformer.clear();
        let by_id: HashMap<_, _> = self
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.meta.id.clone(), i))
            .collect();
        let def_ids: HashMap<_, _> = self
            .deformers
            .iter()
            .enumerate()
            .map(|(i, d)| (d.id.as_str(), i))
            .collect();
        let mut clips = Vec::with_capacity(self.parts.len());

        // Precompute per-part rule contributions in a single pass.
        let n_parts = self.parts.len();
        let mut rule_vis = vec![true; n_parts];
        let mut rule_opacity_mul = vec![1.0f32; n_parts];
        let mut rule_opacity_set: Vec<Option<f32>> = vec![None; n_parts];
        let mut rule_scale = vec![[1.0f32, 1.0f32]; n_parts];
        let mut rule_pivot: Vec<Option<[f32; 2]>> = vec![None; n_parts];
        let mut rule_translate = vec![[0.0f32, 0.0f32]; n_parts];

        for rule in &eval.part_rules {
            match rule.channel {
                PartRuleChannel::VisibilityRange => {
                    let matched = rule.matches_range(params);
                    if !matched {
                        for pid in &rule.parts {
                            if let Some(&idx) = by_id.get(pid) {
                                rule_vis[idx] = false;
                            }
                        }
                    }
                }
                PartRuleChannel::OpacityMul => {
                    let v = rule.eval_scalar(params).clamp(0.0, 1.0);
                    for pid in &rule.parts {
                        if let Some(&idx) = by_id.get(pid) {
                            rule_opacity_mul[idx] *= v;
                        }
                    }
                }
                PartRuleChannel::OpacitySet => {
                    let v = rule.eval_scalar(params).clamp(0.0, 1.0);
                    for pid in &rule.parts {
                        if let Some(&idx) = by_id.get(pid) {
                            rule_opacity_set[idx] = Some(v);
                        }
                    }
                }
                PartRuleChannel::ScaleX => {
                    let v = rule.eval_scalar(params).clamp(0.02, 3.0);
                    for pid in &rule.parts {
                        if let Some(&idx) = by_id.get(pid) {
                            rule_scale[idx][0] *= v;
                            if rule.pivot.is_some() {
                                rule_pivot[idx] = rule.pivot;
                            }
                        }
                    }
                }
                PartRuleChannel::ScaleY => {
                    let v = rule.eval_scalar(params).clamp(0.02, 3.0);
                    for pid in &rule.parts {
                        if let Some(&idx) = by_id.get(pid) {
                            rule_scale[idx][1] *= v;
                            if rule.pivot.is_some() {
                                rule_pivot[idx] = rule.pivot;
                            }
                        }
                    }
                }
                PartRuleChannel::TranslateX => {
                    let v = rule.eval_scalar(params);
                    for pid in &rule.parts {
                        if let Some(&idx) = by_id.get(pid) {
                            rule_translate[idx][0] += v;
                        }
                    }
                }
                PartRuleChannel::TranslateY => {
                    let v = rule.eval_scalar(params);
                    for pid in &rule.parts {
                        if let Some(&idx) = by_id.get(pid) {
                            rule_translate[idx][1] += v;
                        }
                    }
                }
            }
        }

        let mut led_glows = vec![0.0f32; n_parts];
        let mut cheek_blushes = vec![0.0f32; n_parts];
        for eff in &eval.effect_rules {
            let val = (params.get(&eff.parameter) * eff.scale).clamp(0.0, 1.5);
            for pid in &eff.parts {
                if let Some(&idx) = by_id.get(pid) {
                    match eff.target {
                        ShaderEffectTarget::LedGlow => led_glows[idx] = led_glows[idx].max(val),
                        ShaderEffectTarget::CheekBlush => {
                            cheek_blushes[idx] = cheek_blushes[idx].max(val.clamp(0.0, 1.0));
                        }
                    }
                }
            }
        }

        for (i, part) in self.parts.iter_mut().enumerate() {
            let leaf = resolved.as_ref().and_then(|r| r.for_part(&part.meta.id));
            let authored = &self.manifest.parts[i];
            let forced_show = rule_opacity_set[i].is_some_and(|v| v > 0.004);
            let base_vis = if forced_show {
                true
            } else {
                leaf.map_or(authored.visible, |l| l.visible)
            };
            part.meta.visible =
                base_vis && leaf.is_none_or(|l|!l.archived) && rule_vis[i] && !hidden.iter().any(|id| id == &part.meta.id);
            let opacity_scale = leaf.map_or(1.0, |l| l.opacity_scale);
            part.meta.opacity = authored.opacity * opacity_scale;
            clips.push(leaf.map_or(part.clip_by_index, |l| {
                l.clip_by.as_ref().and_then(|id| by_id.get(id).copied())
            }));
            self.last_node_animation_z
                .push(leaf.map_or(authored.z_index, |l| l.effective_z));
            self.last_node_physics_deformer
                .push(leaf.is_some_and(|l| l.physics_owner == PhysicsOwnership::Deformer));
            let mut sample = leaf.map(|l| l.animation.clone());
            let stack = warp_stack(part, leaf, &def_ids, &self.deformers);
            let strength = leaf.map_or(1.0, |l| {
                if l.head25d_enabled {
                    l.warp_strength
                } else {
                    0.0
                }
            });
            let use_blend = |id: &str| leaf.is_none_or(|l| l.deformer_ids.iter().any(|b| b == id));
            part.deformed_positions.clone_from(&part.base_positions);
            for blend in part.vertex_blends.iter().filter(|b| use_blend(&b.source)) {
                if blend.keys.is_empty() {
                    continue;
                }
                let (a, b, t) = blend_segment(&blend.keys, params.get(&blend.param));
                if let (Some(a), Some(b)) = (blend.forms.get(a), blend.forms.get(b)) {
                    for ((p, x), y) in part.deformed_positions.iter_mut().zip(a).zip(b) {
                        *p += x + (y - x) * t;
                    }
                }
            }
            let sc = rule_scale[i];
            let tr = rule_translate[i];
            let has_rule_xform = (sc[0] - 1.0).abs() > 1e-5
                || (sc[1] - 1.0).abs() > 1e-5
                || tr[0].abs() > 1e-5
                || tr[1].abs() > 1e-5;
            let pivot = rule_pivot[i].unwrap_or([
                part.meta.bounds.x + part.meta.bounds.w * 0.5,
                part.meta.bounds.y + part.meta.bounds.h * 0.5,
            ]);
            for (index, (p, uv)) in part
                .deformed_positions
                .chunks_exact_mut(2)
                .zip(part.uvs.chunks_exact(2))
                .enumerate()
            {
                if has_rule_xform {
                    p[0] = pivot[0] + (p[0] - pivot[0]) * sc[0] + tr[0];
                    p[1] = pivot[1] + (p[1] - pivot[1]) * sc[1] + tr[1];
                }
                if let Some(s) = &sample {
                    let offset = s
                        .bind_offsets
                        .get(&(index as u32))
                        .copied()
                        .unwrap_or_default();
                    p[0] += offset[0] + s.bend[0] * uv[1] * uv[1];
                    p[1] += offset[1] + s.bend[1] * uv[0] * uv[0];
                }
                for &di in &stack {
                    let mapped =
                        map_local_warp(&self.deformers, &self.deformer_states, di, p[0], p[1]);
                    p[0] += (mapped[0] - p[0]) * strength;
                    p[1] += (mapped[1] - p[1]) * strength;
                }
            }
            // Generic bend was applied in bind space; posed vertex keys and
            // node affine remain after skinning in the common animation stage.
            if let Some(s) = &mut sample {
                s.bend = [0.0; 2];
            }
            self.last_node_animation.push(sample);
            let mut opacity = rule_opacity_set[i].unwrap_or(authored.opacity);
            for blend in part.opacity_blends.iter().filter(|b| use_blend(&b.source)) {
                opacity += eval_blend_scalar(&blend.keys, &blend.values, params.get(&blend.param));
            }
            opacity *= rule_opacity_mul[i];
            part.live_opacity = if part.meta.visible {
                (opacity.clamp(0.0, 1.0) * opacity_scale).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        out.canvas_width = self.manifest.canvas_width;
        out.canvas_height = self.manifest.canvas_height;
        out.vertices.clear();
        out.vertices.reserve(self.total_vertices);
        out.draw_items.clear();
        out.mask_sources.clear();
        out.hand3d = [None, None];
        out.arm_shadow = Default::default();
        out.fringe_indices.clear();
        out.lash_through_indices.clear();
        out.brow_indices.clear();
        out.bangs_shadow_alpha = 0.0;
        out.bangs_shadow_offset = [0.0; 2];
        for (i, part) in self.parts.iter().enumerate() {
            for (p, uv) in part
                .deformed_positions
                .chunks_exact(2)
                .zip(part.uvs.chunks_exact(2))
            {
                out.vertices.push(Live2DVertex {
                    position: [p[0], p[1]],
                    uv: [uv[0], uv[1]],
                });
            }
            if part.live_opacity <= 0.004 {
                continue;
            }
            let leaf = resolved.as_ref().and_then(|r|r.for_part(&part.meta.id));
            let invert = leaf.map_or(part.meta.clip_invert, |l| l.clip_invert);
            let mask_only = leaf.map_or(part.meta.mask_only, |l| l.mask_only);
            let clip = clips[i].filter(|&mask| self.parts[mask].live_opacity > 0.004);
            if clips[i].is_some() && clip.is_none() && !invert {
                continue;
            }
            let item = Live2DDrawItem {
                part_index: i,
                index_start: part.index_start,
                index_count: part.index_count,
                wire_index_start: part.wire_index_start,
                wire_index_count: part.wire_index_count,
                clip_by_index: clip,
                clip_invert: invert,
                blend: part.meta.blend,
                opacity: part.live_opacity,
                color: resolved.as_ref().and_then(|r|r.for_part(&part.meta.id)).map_or(Default::default(),|l|l.color),
                led_glow: led_glows[i],
                cheek_blush: cheek_blushes[i],
                sparkle_boost: 0.0,
                v_clip: [-1.0, 0.0],
                is_face_base: false,
                is_fringe_last: false,
                is_main_fringe: false,
                hand3d_side: None,
                hand3d_replace: false,
                arm_shadow_role: 0,
            };
            if mask_only {
                out.mask_sources.push(item);
            } else {
                out.draw_items.push(item);
            }
        }
        out.draw_items.sort_by(|a, b| {
            self.last_node_animation_z[a.part_index]
                .total_cmp(&self.last_node_animation_z[b.part_index])
                .then_with(|| a.part_index.cmp(&b.part_index))
        });
    }
}

fn warp_stack(
    part: &RuntimePart,
    leaf: Option<&ResolvedLeaf>,
    ids: &HashMap<&str, usize>,
    defs: &[RuntimeDeformer],
) -> Vec<usize> {
    let mut order = Vec::new();
    let indices = leaf.map_or_else(
        || {
            part.deformer_chain
                .first()
                .copied()
                .into_iter()
                .collect::<Vec<_>>()
        },
        |l| {
            l.deformer_ids
                .iter()
                .filter_map(|id| ids.get(id.as_str()).copied())
                .collect()
        },
    );
    for i in indices {
        let mut current = Some(i);
        for _ in 0..defs.len() {
            let Some(i) = current else {
                break;
            };
            // Shared parent follows all its selected children, not once per child.
            order.retain(|&prior| prior != i);
            order.push(i);
            current = defs[i].authored_parent;
        }
    }
    order
}
