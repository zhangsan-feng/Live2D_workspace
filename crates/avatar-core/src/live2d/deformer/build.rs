use super::*;

impl Live2DDeformState {
    pub fn new(mut manifest: RigManifest) -> Self {
        let anchors = compute_unified_anchors(&manifest);
        let mut by_id = HashMap::with_capacity(manifest.parts.len());
        for (i, p) in manifest.parts.iter().enumerate() {
            by_id.insert(p.id.as_str(), i);
        }

        let mut grip_targets = vec![false; manifest.parts.len()];
        for p in &manifest.parts {
            if let Some(g) = &p.grip {
                if let Some(&idx) = by_id.get(g.part.as_str()) {
                    grip_targets[idx] = true;
                }
                if let Some(p2) = &g.part2
                    && let Some(&idx) = by_id.get(p2.as_str())
                {
                    grip_targets[idx] = true;
                }
            }
        }

        let mut parts = Vec::with_capacity(manifest.parts.len());
        let mut static_indices = Vec::new();
        let mut static_wire_indices = Vec::new();
        let mut total_vertices = 0usize;
        let mut fringe_indices = Vec::new();
        let mut lash_through_indices = Vec::new();
        let mut brow_indices = Vec::new();

        for (idx, meta) in manifest.parts.iter().enumerate() {
            let mut resolved = resolve_role(
                &meta.id,
                &meta.group,
                meta.role.as_deref(),
                meta.side.as_deref(),
                meta.role_as.as_deref(),
            );
            // If `back_hair` is sliced into same-bounds numeric tiles (`back_hair_2..N`),
            // keep tile 1 on the same `HairBackStrand` deformation path as its siblings.
            if resolved.role == PartRole::BackHairWarp
                && manifest.parts.iter().any(|other| {
                    other.bounds == meta.bounds
                        && other
                            .id
                            .strip_prefix(&meta.id)
                            .and_then(|s| s.strip_prefix('_'))
                            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                })
            {
                resolved.role = PartRole::HairBackStrand;
            }
            let bust_mode = classify_bust_mode(resolved.role, meta, manifest.bust);
            // Low-resolution grids need enough samples to resolve individual fingers.
            let mut refined;
            let single_arm = match meta.id.as_str() {
                "arm_R" => !manifest.parts.iter().any(|p| p.id.starts_with("hand_R")),
                "arm_L" => !manifest.parts.iter().any(|p| p.id.starts_with("hand_L")),
                _ => false,
            };
            let rows = meta.mesh_rows.max(if single_arm { 24 } else { 10 });
            let mesh_meta = if manifest.render.eye_lids.is_some()
                && matches!(
                    resolved.role,
                    PartRole::EyeLashesUpper | PartRole::EyeClosed
                )
                && meta.mesh.is_none()
                && meta.grip.is_none()
                && meta.mesh_rows <= 64
            {
                refined = meta.clone();
                refined.mesh_cols = meta.bounds.w.ceil().clamp(8., 256.) as usize;
                &refined
            } else if (single_arm || classify_hand_part(&meta.id).is_some())
                && meta.mesh.is_none()
                && meta.grip.is_none()
                && (meta.mesh_cols < 10 || meta.mesh_rows < rows)
                && meta.mesh_cols.max(10).saturating_mul(rows) < 60_000
            {
                refined = meta.clone();
                refined.mesh_cols = meta.mesh_cols.max(10);
                refined.mesh_rows = rows;
                &refined
            } else {
                meta
            };
            let built = if resolved.role == PartRole::HairBangs
                && manifest.face_turn.version == 2 && !meta.turn.legacy
                && manifest.face_turn.hair_model != "legacy"
                && !grip_targets[idx] && bust_mode == anchors::BustMode::None
            {
                anchors::build_fringe_mesh(mesh_meta)
            } else {
                build_part_mesh(mesh_meta, resolved.role, bust_mode, manifest.bust, grip_targets[idx])
            };
            let v_count = built.base_positions.len() / 2;
            let base_v = total_vertices as u32;
            total_vertices += v_count;

            let index_start = static_indices.len() as u32;
            for &i in &built.indices {
                static_indices.push(base_v + u32::from(i));
            }
            let index_count = built.indices.len() as u32;

            let wire_index_start = static_wire_indices.len() as u32;
            for &i in &built.wire_indices {
                static_wire_indices.push(base_v + u32::from(i));
            }
            let wire_index_count = built.wire_indices.len() as u32;

            let mut vertex_blends = Vec::new();
            let mut opacity_blends = Vec::new();
            for blend in &manifest.blends {
                for pt in &blend.parts {
                    if pt.part != meta.id {
                        continue;
                    }
                    if pt.opacity.iter().any(|&o| o.abs() > 1e-5) {
                        opacity_blends.push(OpacityBlend {
                            param: blend.param.clone(),
                            keys: blend.keys.clone(),
                            values: pt.opacity.clone(),
                        });
                    }
                    if let Some(shapes) = &pt.shapes {
                        let forms: Vec<Vec<f32>> = shapes
                            .iter()
                            .map(|sh| {
                                let mut f = vec![0.0f32; built.base_positions.len()];
                                add_vertex_shape_into(sh, &built.base_positions, &mut f);
                                f
                            })
                            .collect();
                        vertex_blends.push(BakedVertexBlend {
                            param: blend.param.clone(),
                            keys: blend.keys.clone(),
                            forms,
                        });
                    }
                }
            }

            if resolved.role == PartRole::HairBangs {
                fringe_indices.push(idx);
            }
            if matches!(
                resolved.role,
                PartRole::EyeLashesUpper | PartRole::EyeCrease | PartRole::EyeClosed
            ) {
                lash_through_indices.push(idx);
            }
            if resolved.role == PartRole::Brow {
                brow_indices.push(idx);
            }
            let clip_by_index = meta
                .clip_by
                .as_deref()
                .and_then(|cid| by_id.get(cid).copied());

            let mut runtime_meta = meta.clone();
            // Drop authored raw mesh vectors from runtime metadata once baked into flat buffers.
            runtime_meta.mesh = None;

            let strand_bindings = meta
                .turn
                .strand
                .as_deref()
                .and_then(|sid| {
                    manifest.physics.as_deref()?.iter().find_map(|c| {
                        (c.id == sid)
                            .then(|| c.strand.as_ref())
                            .flatten()
                            .map(|spec| spec.bind_vertices(&built.base_positions))
                    })
                })
                .unwrap_or_default();

            parts.push(RuntimePart {
                meta: runtime_meta,
                role: resolved.role,
                side_sign: resolved.side,
                bust_mode,
                bust_anchor: [
                    meta.bounds.x + meta.bounds.w * 0.5,
                    meta.bounds.y + meta.bounds.h * 0.75,
                ],
                hash_phase: if matches!(resolved.role, PartRole::Twintail | PartRole::PropHand) {
                    0.0
                } else {
                    hash_id_to_phase(&meta.id)
                },
                is_back_layer: meta.id.ends_with("_back"),
                is_bow_head: meta.id.starts_with("bow_head_"),
                is_neck_sub_part: meta.id.contains("neck"),
                is_iris_glow: meta.id.contains("iris_glow"),
                is_tail_glow: meta.id.contains("whale_tail_glow"),
                is_skirt_panel: meta.id.starts_with("skirt_panel_"),
                is_skirt_ribbon: meta.id.starts_with("skirt_ribbon_"),
                deformed_positions: built.base_positions.clone(),
                vertex_offset_scratch: vec![0.0; built.base_positions.len()],
                base_positions: built.base_positions,
                uvs: built.uvs,
                grid: built.grid,
                vertex_blends,
                opacity_blends,
                deformer_chain: Vec::new(),
                fringe_contact_y: None,
                strand_bindings,
                clip_by_index,
                iris_margin: [0.; 2],
                live_opacity: meta.opacity,
                live_led_glow: 0.0,
                live_cheek_blush: 0.0,
                live_sparkle_boost: 0.0,
                live_v_clip: [-1.0, 0.0],
                base_vertex_offset: base_v,
                index_start,
                index_count,
                wire_index_start,
                wire_index_count,
            });
        }

        // Compile head9Axis / top-level deformers.
        let mut deformers = Vec::new();
        let mut deformer_states = Vec::new();
        if let Some(h9) = &manifest.head9axis {
            let mut def_by_id = HashMap::new();
            let mut parent_indices = Vec::new();
            for def in &h9.deformers {
                let di = deformers.len();
                def_by_id.insert(def.id.as_str(), di);
                let parent = def
                    .parent
                    .as_deref()
                    .and_then(|pid| def_by_id.get(pid).copied());
                parent_indices.push(parent);
                let n = if def.is_rotation {
                    1
                } else if let Some([c, r]) = def.lattice {
                    (c + 1) * (r + 1)
                } else {
                    16
                };
                // A local residual must not inherit a full legacy head turn.
                let local = manifest.face_turn.profile.is_some() && manifest.face_turn.contour.enabled
                    && def.turn.local_shape.is_some();
                let parent = parent.filter(|&i| !local || h9.deformers[i].turn.local_shape.is_some());
                deformer_states.push(DeformerState::from_deformer(def, parent));
                deformers.push(RuntimeDeformer {
                    is_rotation: def.is_rotation,
                    is_cubic_bezier: !def.is_rotation && def.lattice.is_none(),
                    keyforms: compile_keyforms(&def.keyforms, n),
                    blends: Vec::new(),
                    live_dx: vec![0.0; n],
                    live_dy: vec![0.0; n],
                    blend_dx: vec![0.0; n],
                    blend_dy: vec![0.0; n],
                    sample_dx: [0.0; 16],
                    sample_dy: [0.0; 16],
                });
            }
            for blend in &manifest.blends {
                for dt in &blend.deformers {
                    if let Some(target) = deformers.get_mut(dt.deformer) {
                        let n = target.live_dx.len();
                        target.blends.push(compile_keyforms(&dt.keyforms, n));
                    }
                }
            }
            for (di, def) in h9.deformers.iter().enumerate() {
                for pid in &def.parts {
                    if let Some(&pidx) = by_id.get(pid.as_str()) {
                        let mut chain = Vec::new();
                        let mut cur = Some(di);
                        while let Some(k) = cur {
                            if chain.len() >= 32 {
                                break;
                            }
                            chain.push(k);
                            cur = parent_indices[k];
                        }
                        let turn = &mut parts[pidx].meta.turn;
                        for &index in &chain {
                            let group = &h9.deformers[index];
                            turn.legacy |= group.turn.legacy;
                            if index == di {
                                turn.local_shape = turn.local_shape.or(group.turn.local_shape);
                            }
                            turn.depth = turn.depth.or(group.turn.depth);
                            if turn.layer.is_none() {
                                turn.layer = group.turn.layer.clone();
                                if let Some(layer) = &mut turn.layer {
                                    layer.group.get_or_insert_with(|| group.id.clone());
                                }
                            }
                        }
                        parts[pidx].deformer_chain = chain;
                    }
                }
            }
        }

        let grip_order = resolve_grip_order(&manifest.parts);
        let grip_target_indices: Vec<(Option<usize>, Option<usize>)> = manifest
            .parts
            .iter()
            .map(|p| {
                let Some(g) = &p.grip else {
                    return (None, None);
                };
                let t1 = by_id.get(g.part.as_str()).copied();
                let t2 = g
                    .part2
                    .as_deref()
                    .and_then(|id| by_id.get(id).copied())
                    .or(t1);
                (t1, t2)
            })
            .collect();

        let mut glues = Vec::new();
        for g in &manifest.glue {
            if let (Some(&ai), Some(&bi)) = (by_id.get(g.a.as_str()), by_id.get(g.b.as_str())) {
                let pairs = build_glue_pairs(
                    &parts[ai].base_positions,
                    &parts[bi].base_positions,
                    g.near,
                    g.within,
                );
                if !pairs.is_empty() {
                    glues.push(RuntimeGlue {
                        spec: g.clone(),
                        a_idx: ai,
                        b_idx: bi,
                        pairs,
                    });
                }
            }
        }

        // Free authored raw PartMesh buffers from manifest now that meshes are baked.
        for p in &mut manifest.parts {
            p.mesh = None;
        }
        if manifest.render.eye_lids.is_some() {
            for side in [-1, 1] {
                let Some(iris) = parts
                    .iter()
                    .find(|p| p.side_sign == side && p.role == PartRole::EyeIris)
                    .map(|p| p.meta.bounds)
                else {
                    continue;
                };
                for part in parts.iter_mut().filter(|p| {
                    p.side_sign == side
                        && matches!(
                            p.role,
                            PartRole::EyeHighlightMain
                                | PartRole::EyeHighlightSub
                                | PartRole::EyeStarry
                        )
                }) {
                    let b = part.meta.bounds;
                    part.iris_margin = [
                        (b.y - iris.y).max(0.),
                        (iris.y + iris.h - b.y - b.h).max(0.),
                    ];
                }
            }
        }
        // Free raw blends & head9axis JSON payloads already compiled into RuntimeDeformer/RuntimePart.
        manifest.blends.clear();
        manifest.blends.shrink_to_fit();
        manifest.head9axis = None;

        let arm_pose = arm_pose::ArmPoseSwapState::from_parts(&manifest.parts);
        let hands = hand2d::Hands::new(&parts);
        for part in &mut parts {
            let turn = &mut part.meta.turn;
            if manifest.face_turn.version == 2 && manifest.face_turn.hair_model == "legacy"
                && matches!(part.role, PartRole::HairSide|PartRole::HairBangs|PartRole::HairBackStrand|PartRole::BackHairWarp|PartRole::Twintail|PartRole::Ahoge) {
                turn.legacy = true;
            }
            let strand = turn.strand.as_ref().and_then(|id| {
                manifest.physics.as_ref()?.iter().find(|chain| &chain.id == id)?.strand.as_ref()
            });
            turn.depth = turn.depth.or_else(|| manifest.face_turn.depths.get(&part.meta.id).copied())
                .or_else(|| strand.map(|s|s.depth));
        }
        // All layers of an eye use the sclera's projection, including the blink handoff.
        for side in [-1,1] {
            let socket = parts.iter().find(|p| p.role == PartRole::EyeSclera && p.side_sign == side)
                .map(|p| (p.meta.turn.depth,p.meta.turn.legacy));
            if let Some((depth,legacy)) = socket {
                for part in &mut parts {
                    if part.side_sign == side && crate::live2d::roles::is_eye_role(part.role) {
                        part.meta.turn.depth = depth;
                        part.meta.turn.legacy = legacy;
                    }
                }
            }
        }
        super::part_deform_head::hair_root::bind_fringe(&mut parts, &fringe_indices);
        let layers = super::layers::Layers::new(&parts);
        Self {
            manifest,
            anchors,
            parts,
            deformers,
            deformer_states,
            grip_order,
            grip_target_indices,
            glues,
            fringe_indices,
            lash_through_indices,
            brow_indices,
            hands,
            hand3d_enabled: false,
            static_indices,
            static_wire_indices,
            total_vertices,
            shared_skin_cache: Default::default(),
            last_anchor_frames: Default::default(),
            last_hand_drive: [(0.0, 0.0, 0.0); 2],
            hand3d_blend: [0.0, 0.0],
            arm_pose,
            eye_motion: Default::default(),
            layers,
            last_eval_time: None,
            last_eval_dt: 1.0 / 60.0,
        }
    }
}
