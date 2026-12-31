//! Deformer and keyform-grid section parser for `rig.json`.

use std::collections::HashMap;

use avatar_core::live2d::{
    manifest::{
        Head9AxisDeformer, KeyformInterpolation, KeyformPose, PartBounds, RigKeyforms,
    },
    params::param_default,
};
use serde_json::Value;

use super::mirror::{
    expand_control_pose, fill_self_mirror, keyform_count, mirror_keyforms,
};

const LEGACY_3X3_KEYS: [&str; 9] = [
    "downLeft",
    "down",
    "downRight",
    "left",
    "center",
    "right",
    "upLeft",
    "up",
    "upRight",
];

pub fn f32_val(v: Option<&Value>, fallback: f32) -> f32 {
    v.and_then(|x| x.as_f64()).map(|n| n as f32).unwrap_or(fallback)
}

pub fn pair_f32(v: Option<&Value>) -> Option<[f32; 2]> {
    let arr = v?.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32])
}

pub fn parse_bounds(v: &Value) -> Option<PartBounds> {
    let obj = v.as_object()?;
    let x = obj.get("x")?.as_f64()? as f32;
    let y = obj.get("y")?.as_f64()? as f32;
    let w = obj.get("w")?.as_f64()? as f32;
    let h = obj.get("h")?.as_f64()? as f32;
    if w > 0.0 && h > 0.0 {
        Some(PartBounds { x, y, w, h })
    } else {
        None
    }
}

pub fn read_f32_vec(v: &Value) -> Option<Vec<f32>> {
    let arr = v.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(item.as_f64()? as f32);
    }
    Some(out)
}

pub struct ParsedPose {
    pub pose: KeyformPose,
    pub detail: Option<(Vec<usize>, Vec<f32>, Vec<f32>)>,
}

pub fn read_pose(v: &Value, expected_len: usize, rotation: bool) -> Option<ParsedPose> {
    let obj = v.as_object()?;
    let dx = read_f32_vec(obj.get("dx")?)?;
    let dy = read_f32_vec(obj.get("dy")?)?;
    if dx.len() != expected_len || dy.len() != expected_len {
        return None;
    }
    let angle = if rotation {
        obj.get("angle").and_then(|x| x.as_f64()).map(|n| n as f32)
    } else {
        None
    };
    let scale = if rotation {
        obj.get("scale").and_then(|x| x.as_f64()).map(|n| n as f32)
    } else {
        None
    };
    let detail = obj.get("detail").and_then(|d| {
        let dobj = d.as_object()?;
        let idx_arr = dobj.get("idx")?.as_array()?;
        let idx: Vec<usize> = idx_arr
            .iter()
            .filter_map(|x| x.as_u64().map(|n| n as usize))
            .collect();
        let ddx = read_f32_vec(dobj.get("dx")?)?;
        let ddy = read_f32_vec(dobj.get("dy")?)?;
        if idx.len() == ddx.len() && idx.len() == ddy.len() {
            Some((idx, ddx, ddy))
        } else {
            None
        }
    });
    Some(ParsedPose {
        pose: KeyformPose {
            dx,
            dy,
            angle,
            scale,
        },
        detail,
    })
}

fn parse_keyforms_obj(
    v: &Value,
    point_count: usize,
    rotation: bool,
    cols: usize,
    rows: usize,
    expand_lattice: Option<(usize, usize, usize, usize)>,
) -> Option<RigKeyforms> {
    let obj = v.as_object()?;
    let axes: Vec<String> = obj
        .get("axes")?
        .as_array()?
        .iter()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    if axes.is_empty() {
        return None;
    }
    let keys: Vec<Vec<f32>> = obj
        .get("keys")?
        .as_array()?
        .iter()
        .filter_map(read_f32_vec)
        .collect();
    if keys.len() != axes.len() {
        return None;
    }
    let total = keyform_count(&keys);
    let raw_forms = obj.get("forms")?.as_array()?;
    let mut forms: Vec<Option<KeyformPose>> = Vec::with_capacity(total);
    for i in 0..total {
        let entry = raw_forms.get(i).unwrap_or(&Value::Null);
        if entry.is_null() {
            forms.push(None);
        } else if let Some(parsed) = read_pose(entry, point_count, rotation) {
            let final_pose = if let Some((lcols, lrows, cu, cv)) = expand_lattice {
                let det = parsed
                    .detail
                    .as_ref()
                    .map(|(idx, dx, dy)| (idx.as_slice(), dx.as_slice(), dy.as_slice()));
                expand_control_pose(&parsed.pose, det, lcols, lrows, cu, cv)
            } else {
                parsed.pose
            };
            forms.push(Some(final_pose));
        } else {
            forms.push(None);
        }
    }
    let interpolation = match obj.get("interpolation").and_then(|x| x.as_str()) {
        Some("extended") => KeyformInterpolation::Extended,
        _ => KeyformInterpolation::Linear,
    };
    let defaults = axes.iter().map(|a| param_default(a)).collect();
    let mut kf = RigKeyforms {
        axes,
        keys,
        defaults,
        forms,
        interpolation,
    };
    if obj.get("mirror").and_then(|x| x.as_bool()) == Some(true) {
        let (mc, mr) = if let Some((lcols, lrows, _, _)) = expand_lattice {
            (lcols, lrows)
        } else {
            (cols, rows)
        };
        fill_self_mirror(&mut kf, mc, mr, rotation);
    }
    Some(kf)
}

/// Parses either top-level `deformers` (schema 2 keyforms) or legacy `head9Axis.deformers`.
pub fn parse_deformers(
    raw_list: &[Value],
    legacy_mode: bool,
    mirror_axis_x: f32,
    mesh_source_children: &HashMap<String, Vec<String>>,
) -> Vec<Head9AxisDeformer> {
    let mut deformers: Vec<Head9AxisDeformer> = Vec::with_capacity(raw_list.len());
    let mut by_id: HashMap<String, usize> = HashMap::new();

    for raw in raw_list {
        let Some(obj) = raw.as_object() else { continue };
        let Some(id) = obj.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let parent = obj.get("parent").and_then(|v| v.as_str()).map(str::to_owned);
        let mut parts: Vec<String> = obj
            .get("parts")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let orig_parts = parts.clone();
        for pid in &orig_parts {
            if let Some(children) = mesh_source_children.get(pid) {
                for ch in children {
                    if !parts.contains(ch) {
                        parts.push(ch.clone());
                    }
                }
            }
        }

        if !legacy_mode {
            if let Some(src_id) = obj.get("mirrorOf").and_then(|v| v.as_str()) {
                if let Some(&src_idx) = by_id.get(src_id) {
                    let src = deformers[src_idx].clone();
                    let bounds = obj
                        .get("bounds")
                        .and_then(parse_bounds)
                        .unwrap_or(PartBounds {
                            x: 2.0 * mirror_axis_x - src.bounds.x - src.bounds.w,
                            y: src.bounds.y,
                            w: src.bounds.w,
                            h: src.bounds.h,
                        });
                    let origin = if src.is_rotation {
                        obj.get("origin")
                            .and_then(|v| pair_f32(Some(v)))
                            .or_else(|| src.origin.map(|o| [2.0 * mirror_axis_x - o[0], o[1]]))
                    } else {
                        None
                    };
                    let (cols, rows) = src.lattice.map(|l| (l[0], l[1])).unwrap_or((3, 3));
                    let mut kf = mirror_keyforms(&src.keyforms, cols, rows, src.is_rotation);
                    let expected_len = if src.is_rotation { 1 } else { (cols + 1) * (rows + 1) };
                    if let Some(ov) = obj.get("overrides").and_then(|v| v.as_object()) {
                        for (k, fv) in ov {
                            if let Ok(fi) = k.parse::<usize>() {
                                if fi < kf.forms.len() {
                                    kf.forms[fi] = if fv.is_null() {
                                        None
                                    } else {
                                        read_pose(fv, expected_len, src.is_rotation).map(|p| p.pose)
                                    };
                                }
                            }
                        }
                    }
                    by_id.insert(id.to_owned(), deformers.len());
                    deformers.push(Head9AxisDeformer {
            turn: super::head_turn::part(raw),
                        id: id.to_owned(),
                        parent,
                        parts,
                        bounds,
                        lattice: src.lattice,
                        author_control: src.author_control,
                        is_rotation: src.is_rotation,
                        origin,
                        keyforms: kf,
                    });
                }
                continue;
            }
        }

        let Some(bounds) = obj.get("bounds").and_then(parse_bounds) else {
            continue;
        };
        let is_rotation = obj.get("type").and_then(|v| v.as_str()) == Some("rotation");
        let lattice = if !is_rotation {
            obj.get("lattice").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 2 {
                    let c = a[0].as_u64()? as usize;
                    let r = a[1].as_u64()? as usize;
                    if c >= 1 && r >= 1 { Some([c, r]) } else { None }
                } else {
                    None
                }
            })
        } else {
            None
        };
        let origin = if is_rotation {
            pair_f32(obj.get("origin"))
        } else {
            None
        };
        let control = if !is_rotation {
            obj.get("control").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 2 {
                    let cu = a[0].as_u64()? as usize;
                    let cv = a[1].as_u64()? as usize;
                    if cu >= 1 && cv >= 1 { Some([cu, cv]) } else { None }
                } else {
                    None
                }
            })
        } else {
            None
        };

        let (cols, rows) = lattice.map(|l| (l[0], l[1])).unwrap_or((3, 3));
        let len = if is_rotation { 1 } else { (cols + 1) * (rows + 1) };

        let keyforms = if legacy_mode {
            let mut forms = Vec::with_capacity(9);
            for key in LEGACY_3X3_KEYS {
                let p = obj
                    .get(key)
                    .and_then(|v| read_pose(v, len, is_rotation))
                    .map(|p| p.pose);
                forms.push(p);
            }
            RigKeyforms {
                axes: vec!["ParamAngleX".to_owned(), "ParamAngleY".to_owned()],
                keys: vec![vec![-30.0, 0.0, 30.0], vec![-30.0, 0.0, 30.0]],
                defaults: vec![0.0, 0.0],
                forms,
                interpolation: KeyformInterpolation::Linear,
            }
        } else {
            let Some(kf_val) = obj.get("keyforms") else { continue };
            let (author_len, expand) = if let (Some([cu, cv]), Some([lc, lr])) = (control, lattice) {
                ((cu + 1) * (cv + 1), Some((lc, lr, cu, cv)))
            } else {
                (len, None)
            };
            let Some(kf) = parse_keyforms_obj(
                kf_val,
                author_len,
                is_rotation,
                control.map(|c| c[0]).unwrap_or(cols),
                control.map(|c| c[1]).unwrap_or(rows),
                expand,
            ) else {
                continue;
            };
            kf
        };

        by_id.insert(id.to_owned(), deformers.len());
        deformers.push(Head9AxisDeformer {
            turn: super::head_turn::part(raw),
            id: id.to_owned(),
            parent,
            parts,
            bounds,
            lattice,
            author_control: control,
            is_rotation,
            origin,
            keyforms,
        });
    }

    deformers
}
