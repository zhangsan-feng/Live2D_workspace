//! Blends and glue-seam section parsers for `rig.json`.

use std::collections::HashMap;

use avatar_core::live2d::manifest::{
    GlueStrength, Head9AxisDeformer, KeyformInterpolation, KeyformPose, PartBounds, PartMeta,
    RigBlend, RigBlendDeformerTarget, RigBlendPartTarget, RigGlue, RigKeyforms, VertexBrush,
    VertexOffsets, VertexShape,
};
use serde_json::Value;

use super::{
    mirror::{is_mirror_negate, mirror_brushes, mirror_param, mirror_pose, side_twin},
    parse_deformers::{f32_val, pair_f32, read_f32_vec, read_pose},
};

/// Parses `blends` array (deformer keyform deltas + per-part brushes, raw offsets, opacity).
pub fn parse_blends(
    raw_list: &[Value],
    deformers: &[Head9AxisDeformer],
    parts: &[PartMeta],
    mirror_axis_x: f32,
) -> Vec<RigBlend> {
    let def_index: HashMap<&str, usize> = deformers
        .iter()
        .enumerate()
        .map(|(i, d)| (d.id.as_str(), i))
        .collect();
    let part_exists = |id: &str| parts.iter().any(|p| p.id == id);

    let mut out: Vec<RigBlend> = Vec::new();
    for raw in raw_list {
        let Some(obj) = raw.as_object() else { continue };
        let Some(id) = obj.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            continue;
        };

        if let Some(src_id) = obj.get("mirrorOf").and_then(|v| v.as_str()) {
            if let Some(src) = out.iter().find(|b| b.id == src_id).cloned() {
                let param = mirror_param(&src.param);
                let mut def_targets = Vec::new();
                for t in &src.deformers {
                    let sd = &deformers[t.deformer];
                    let twin_id = side_twin(&sd.id, |cid| def_index.contains_key(cid));
                    if let Some(&ti) = def_index.get(twin_id.as_str()) {
                        let (cols, rows) = sd.lattice.map(|l| (l[0], l[1])).unwrap_or((3, 3));
                        let forms = t
                            .keyforms
                            .forms
                            .iter()
                            .map(|f| f.as_ref().map(|p| mirror_pose(p, cols, rows, sd.is_rotation)))
                            .collect();
                        def_targets.push(RigBlendDeformerTarget {
                            deformer: ti,
                            keyforms: RigKeyforms {
                                axes: vec![param.clone()],
                                keys: t.keyforms.keys.clone(),
                                defaults: t.keyforms.defaults.clone(),
                                forms,
                                interpolation: t.keyforms.interpolation,
                            },
                        });
                    }
                }
                let part_targets = src
                    .parts
                    .iter()
                    .map(|pt| RigBlendPartTarget {
                        part: side_twin(&pt.part, part_exists),
                        opacity: pt.opacity.clone(),
                        shapes: pt.shapes.as_ref().map(|shs| {
                            shs.iter()
                                .map(|s| VertexShape {
                                    brushes: mirror_brushes(&s.brushes, mirror_axis_x),
                                    offsets: None,
                                })
                                .collect()
                        }),
                        mesh_hash: None,
                    })
                    .collect();
                out.push(RigBlend {
                    id: id.to_owned(),
                    param,
                    keys: src.keys,
                    deformers: def_targets,
                    parts: part_targets,
                });
            }
            continue;
        }

        let Some(param) = obj.get("param").and_then(|v| v.as_str()) else { continue };
        let Some(keys) = obj.get("keys").and_then(read_f32_vec) else { continue };
        if keys.len() < 2 {
            continue;
        }

        let mut def_targets = Vec::new();
        if let Some(dmap) = obj.get("deformers").and_then(|v| v.as_object()) {
            for (did, by_key) in dmap {
                let Some(&di) = def_index.get(did.as_str()) else { continue };
                let Some(kobj) = by_key.as_object() else { continue };
                let d = &deformers[di];
                let (cols, rows) = d.lattice.map(|l| (l[0], l[1])).unwrap_or((3, 3));
                let len = if d.is_rotation { 1 } else { (cols + 1) * (rows + 1) };
                let mut forms: Vec<Option<KeyformPose>> = vec![None; keys.len()];
                forms[0] = Some(KeyformPose {
                    dx: vec![0.0; len],
                    dy: vec![0.0; len],
                    angle: None,
                    scale: None,
                });
                for (k_str, fv) in kobj {
                    if let Ok(ki) = k_str.parse::<usize>() {
                        if ki > 0 && ki < keys.len() {
                            if let Some(parsed) = read_pose(fv, len, d.is_rotation) {
                                forms[ki] = Some(parsed.pose);
                            }
                        }
                    }
                }
                def_targets.push(RigBlendDeformerTarget {
                    deformer: di,
                    keyforms: RigKeyforms {
                        axes: vec![param.to_owned()],
                        keys: vec![keys.clone()],
                        defaults: vec![keys[0]],
                        forms,
                        interpolation: KeyformInterpolation::Linear,
                    },
                });
            }
        }

        let mut part_targets = Vec::new();
        if let Some(pmap) = obj.get("parts").and_then(|v| v.as_object()) {
            for (pid, by_key) in pmap {
                if !part_exists(pid) {
                    continue;
                }
                let Some(kobj) = by_key.as_object() else { continue };
                let mut opacity = vec![0.0f32; keys.len()];
                let mut shapes = vec![VertexShape::default(); keys.len()];
                let mut has_shape = false;
                let mesh_hash = kobj.get("mesh").and_then(|v| v.as_str()).map(str::to_owned);
                for (k_str, kv) in kobj {
                    if k_str == "mesh" {
                        continue;
                    }
                    let Ok(ki) = k_str.parse::<usize>() else { continue };
                    if ki == 0 || ki >= keys.len() {
                        continue;
                    }
                    let Some(vobj) = kv.as_object() else { continue };
                    if let Some(op) = vobj.get("opacity").and_then(|x| x.as_f64()) {
                        opacity[ki] = (op as f32).clamp(-1.0, 1.0);
                    }
                    if let Some(brushes_arr) = vobj.get("brushes").and_then(|x| x.as_array()) {
                        let mut brushes = Vec::new();
                        for b in brushes_arr {
                            if let Some(bo) = b.as_object() {
                                let Some(at) = pair_f32(bo.get("at")) else { continue };
                                let Some(mv) = pair_f32(bo.get("move")) else { continue };
                                let r = if let Some(rn) = bo.get("r").and_then(|x| x.as_f64()) {
                                    [rn as f32, rn as f32]
                                } else if let Some(rp) = pair_f32(bo.get("r")) {
                                    rp
                                } else {
                                    continue;
                                };
                                brushes.push(VertexBrush {
                                    at,
                                    r,
                                    move_xy: mv,
                                });
                            }
                        }
                        if !brushes.is_empty() {
                            shapes[ki].brushes = brushes;
                            has_shape = true;
                        }
                    }
                    if let (Some(idx_v), Some(dx_v), Some(dy_v)) =
                        (vobj.get("idx"), vobj.get("dx"), vobj.get("dy"))
                    {
                        if let (Some(idx_a), Some(dx), Some(dy)) =
                            (idx_v.as_array(), read_f32_vec(dx_v), read_f32_vec(dy_v))
                        {
                            let idx: Vec<usize> = idx_a
                                .iter()
                                .filter_map(|x| x.as_u64().map(|n| n as usize))
                                .collect();
                            if idx.len() == dx.len() && idx.len() == dy.len() && !idx.is_empty() {
                                shapes[ki].offsets = Some(VertexOffsets { idx, dx, dy });
                                has_shape = true;
                            }
                        }
                    }
                }
                part_targets.push(RigBlendPartTarget {
                    part: pid.clone(),
                    opacity,
                    shapes: if has_shape { Some(shapes) } else { None },
                    mesh_hash,
                });
            }
        }

        out.push(RigBlend {
            id: id.to_owned(),
            param: param.to_owned(),
            keys,
            deformers: def_targets,
            parts: part_targets,
        });
    }
    out
}

/// Parses `glue` seams (including `mirrorOf` entries).
pub fn parse_glue(raw_list: &[Value], parts: &[PartMeta], mirror_axis_x: f32) -> Vec<RigGlue> {
    let part_exists = |id: &str| parts.iter().any(|p| p.id == id);
    let mut out: Vec<RigGlue> = Vec::new();
    for raw in raw_list {
        let Some(obj) = raw.as_object() else { continue };
        let Some(id) = obj.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            continue;
        };
        if let Some(src_id) = obj.get("mirrorOf").and_then(|v| v.as_str()) {
            if let Some(src) = out.iter().find(|g| g.id == src_id).cloned() {
                let strength = match src.strength {
                    GlueStrength::Constant(v) => GlueStrength::Constant(v),
                    GlueStrength::Curve {
                        param,
                        keys,
                        values,
                    } => {
                        if is_mirror_negate(&param) {
                            let mut mk: Vec<f32> = keys.into_iter().map(|k| -k).collect();
                            mk.reverse();
                            let mut mv = values;
                            mv.reverse();
                            GlueStrength::Curve {
                                param,
                                keys: mk,
                                values: mv,
                            }
                        } else {
                            GlueStrength::Curve {
                                param: mirror_param(&param),
                                keys,
                                values,
                            }
                        }
                    }
                };
                let within = src.within.map(|w| PartBounds {
                    x: 2.0 * mirror_axis_x - w.x - w.w,
                    y: w.y,
                    w: w.w,
                    h: w.h,
                });
                out.push(RigGlue {
                    id: id.to_owned(),
                    a: side_twin(&src.a, part_exists),
                    b: side_twin(&src.b, part_exists),
                    near: src.near,
                    within,
                    weight: src.weight,
                    strength,
                });
            }
            continue;
        }
        let (Some(a), Some(b)) = (
            obj.get("a").and_then(|v| v.as_str()),
            obj.get("b").and_then(|v| v.as_str()),
        ) else {
            continue;
        };
        if a == b || !part_exists(a) || !part_exists(b) {
            continue;
        }
        let near = f32_val(obj.get("near"), 0.0);
        if !(near > 0.0 && near <= 50.0) {
            continue;
        }
        let weight = f32_val(obj.get("weight"), 0.5).clamp(0.0, 1.0);
        let within = obj.get("within").and_then(|v| v.as_array()).and_then(|a| {
            if a.len() == 4 {
                let w = a[2].as_f64()? as f32;
                let h = a[3].as_f64()? as f32;
                if w > 0.0 && h > 0.0 {
                    Some(PartBounds {
                        x: a[0].as_f64()? as f32,
                        y: a[1].as_f64()? as f32,
                        w,
                        h,
                    })
                } else {
                    None
                }
            } else {
                None
            }
        });
        let strength = if let Some(n) = obj.get("strength").and_then(|v| v.as_f64()) {
            GlueStrength::Constant((n as f32).clamp(0.0, 1.0))
        } else if let Some(so) = obj.get("strength").and_then(|v| v.as_object()) {
            if let (Some(param), Some(keys), Some(values)) = (
                so.get("param").and_then(|v| v.as_str()),
                so.get("keys").and_then(read_f32_vec),
                so.get("values").and_then(read_f32_vec),
            ) {
                GlueStrength::Curve {
                    param: param.to_owned(),
                    keys,
                    values,
                }
            } else {
                GlueStrength::Constant(1.0)
            }
        } else {
            GlueStrength::Constant(1.0)
        };
        out.push(RigGlue {
            id: id.to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            near,
            within,
            weight,
            strength,
        });
    }
    out
}
