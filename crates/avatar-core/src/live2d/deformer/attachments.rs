//! Grip and glue evaluation for the Live2D deformer.
use super::*;

impl Live2DDeformState {
    pub(super) fn apply_grips(&mut self, kin: &FrameKinematics) {
        for &idx in &self.grip_order {
            let Some(grip) = self.parts[idx].meta.grip.clone() else {
                continue;
            };
            if !self.parts[idx].meta.visible {
                continue;
            }
            let (t1_idx, t2_idx) = self.grip_target_indices[idx];
            let t1_vis = t1_idx.is_some_and(|i| self.parts[i].meta.visible);
            let mode =
                resolve_effective_grip_mode(&grip, self.parts[idx].role == PartRole::Pendant);
            let [gx, gy] = grip.at;

            if let Some(at2) = grip.at2 {
                let t2_vis = t2_idx.is_some_and(|i| self.parts[i].meta.visible);
                match (t1_idx.filter(|_| t1_vis), t2_idx.filter(|_| t2_vis)) {
                    (Some(i1), Some(i2)) => {
                        let t1 = sample_grid(
                            &self.parts[i1].grid,
                            &self.parts[i1].deformed_positions,
                            gx,
                            gy,
                        );
                        let t2 = sample_grid(
                            &self.parts[i2].grid,
                            &self.parts[i2].deformed_positions,
                            at2[0],
                            at2[1],
                        );
                        let part = &mut self.parts[idx];
                        apply_similarity_grip_from_rest(
                            &mut part.deformed_positions,
                            &part.base_positions,
                            gx,
                            gy,
                            at2[0],
                            at2[1],
                            t1[0],
                            t1[1],
                            t2[0],
                            t2[1],
                        );
                    }
                    (Some(i1), None) => {
                        let f = sample_grid_rigid_frame(
                            &self.parts[i1].grid,
                            &self.parts[i1].deformed_positions,
                            gx,
                            gy,
                        );
                        let part = &mut self.parts[idx];
                        apply_rigid_se2_grip_from_rest(
                            &mut part.deformed_positions,
                            &part.base_positions,
                            gx,
                            gy,
                            f[0],
                            f[1],
                            f[2],
                            f[3],
                            1.0,
                        );
                    }
                    (None, Some(i2)) => {
                        let f = sample_grid_rigid_frame(
                            &self.parts[i2].grid,
                            &self.parts[i2].deformed_positions,
                            at2[0],
                            at2[1],
                        );
                        let part = &mut self.parts[idx];
                        apply_rigid_se2_grip_from_rest(
                            &mut part.deformed_positions,
                            &part.base_positions,
                            at2[0],
                            at2[1],
                            f[0],
                            f[1],
                            f[2],
                            f[3],
                            1.0,
                        );
                    }
                    (None, None) => {}
                }
                continue;
            }

            let Some(i1) = t1_idx.filter(|_| t1_vis) else {
                continue;
            };
            match mode {
                PartGripMode::Pendulum => {
                    let target = sample_grid(
                        &self.parts[i1].grid,
                        &self.parts[i1].deformed_positions,
                        gx,
                        gy,
                    );
                    let part = &mut self.parts[idx];
                    if part.meta.turn.strand.is_some() {
                        let root = sample_grid(&part.grid,&part.deformed_positions,gx,gy);
                        for xy in part.deformed_positions.chunks_exact_mut(2) {
                            xy[0] += target[0]-root[0];
                            xy[1] += target[1]-root[1];
                        }
                        continue;
                    }
                    deform_pendant_rest_in_place(
                        &part.base_positions,
                        &mut part.deformed_positions,
                        gx,
                        gy,
                        kin.pendant_swing,
                    );
                    apply_rigid_grip_offset_in_place(
                        &mut part.deformed_positions,
                        target[0] - gx,
                        target[1] - gy,
                    );
                }
                PartGripMode::Rigid => {
                    if self.parts[idx].role == PartRole::Pendant {
                        let target = sample_grid(
                            &self.parts[i1].grid,
                            &self.parts[i1].deformed_positions,
                            gx,
                            gy,
                        );
                        let part = &mut self.parts[idx];
                        let self_pt = sample_grid(&part.grid, &part.deformed_positions, gx, gy);
                        apply_rigid_grip_offset_in_place(
                            &mut part.deformed_positions,
                            target[0] - self_pt[0],
                            target[1] - self_pt[1],
                        );
                    } else {
                        let f = sample_grid_rigid_frame(
                            &self.parts[i1].grid,
                            &self.parts[i1].deformed_positions,
                            gx,
                            gy,
                        );
                        let part = &mut self.parts[idx];
                        apply_rigid_se2_grip_from_rest(
                            &mut part.deformed_positions,
                            &part.base_positions,
                            gx,
                            gy,
                            f[0],
                            f[1],
                            f[2],
                            f[3],
                            1.0,
                        );
                    }
                }
                PartGripMode::Blend => {
                    let target = sample_grid(
                        &self.parts[i1].grid,
                        &self.parts[i1].deformed_positions,
                        gx,
                        gy,
                    );
                    let part = &mut self.parts[idx];
                    let self_pt = sample_grid(&part.grid, &part.deformed_positions, gx, gy);
                    apply_grip_offset_in_place(
                        &mut part.deformed_positions,
                        &part.base_positions,
                        part.meta.pivot[0],
                        part.meta.pivot[1],
                        gx,
                        gy,
                        target[0] - self_pt[0],
                        target[1] - self_pt[1],
                    );
                }
            }
        }
    }

    pub(super) fn apply_glues(&mut self, params: &Live2DParams) {
        if self.glues.is_empty() {
            return;
        }
        for glue in &self.glues {
            if !self.parts[glue.a_idx].meta.visible || !self.parts[glue.b_idx].meta.visible {
                continue;
            }
            let s = glue_strength_at(&glue.spec.strength, params);
            if s <= 0.0 {
                continue;
            }
            let w = glue.spec.weight;
            for &(ia, ib) in &glue.pairs {
                let dax = self.parts[glue.a_idx].deformed_positions[2 * ia]
                    - self.parts[glue.a_idx].base_positions[2 * ia];
                let day = self.parts[glue.a_idx].deformed_positions[2 * ia + 1]
                    - self.parts[glue.a_idx].base_positions[2 * ia + 1];
                let dbx = self.parts[glue.b_idx].deformed_positions[2 * ib]
                    - self.parts[glue.b_idx].base_positions[2 * ib];
                let dby = self.parts[glue.b_idx].deformed_positions[2 * ib + 1]
                    - self.parts[glue.b_idx].base_positions[2 * ib + 1];
                let mx = w * dax + (1.0 - w) * dbx;
                let my = w * day + (1.0 - w) * dby;
                self.parts[glue.a_idx].deformed_positions[2 * ia] += (mx - dax) * s;
                self.parts[glue.a_idx].deformed_positions[2 * ia + 1] += (my - day) * s;
                self.parts[glue.b_idx].deformed_positions[2 * ib] += (mx - dbx) * s;
                self.parts[glue.b_idx].deformed_positions[2 * ib + 1] += (my - dby) * s;
            }
        }
    }
}
