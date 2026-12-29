//! Top-level `rig.json` parser supporting both Studio schema 1 and schema 2 formats.

use std::collections::{HashMap, HashSet};

use avatar_core::live2d::{
    manifest::{
        AngleFade, AngleFadeAxis, ArmSwingConfig, Head9AxisConfig, HeadRangeConfig, JawMeshConfig,
        PartBlendMode, PartDrape, PartGrip, PartGripMode, PartMesh, PartMeta, RigBlend,
        RigBlendPartTarget, RigManifest, TwintailSwing,
    },
    roles::{moves_with_head, resolve_role},
};
use serde_json::Value;

use super::{
    Live2DAssetError,
    parse_blends_glue::{parse_blends, parse_glue},
    parse_deformers::{f32_val, pair_f32, parse_bounds, parse_deformers},
    parse_physics_motions::{
        detect_capabilities, is_alt_hand_id, parse_bust, parse_motions, parse_mouth_profile,
        parse_physics, parse_render_config,
    },
};

fn to_canvas_px(pair: [f32; 2], width: f32, height: f32, convert_norm: bool) -> [f32; 2] {
    if convert_norm || (pair[0] <= 1.5 && pair[1] <= 1.5) {
        [pair[0] * width, pair[1] * height]
    } else {
        pair
    }
}

fn is_cat_ear_glow_id(id: &str) -> Option<&'static str> {
    if id.starts_with("cat_ear_R_glow") {
        Some("cat_ear_R")
    } else if id.starts_with("cat_ear_L_glow") {
        Some("cat_ear_L")
    } else {
        None
    }
}

fn is_cat_ear_base_id(id: &str) -> Option<&'static str> {
    for (prefix, base) in [("cat_ear_R", "cat_ear_R"), ("cat_ear_L", "cat_ear_L")] {
        if id == prefix {
            return Some(base);
        }
        if let Some(suf) = id.strip_prefix(prefix).and_then(|s| s.strip_prefix('_')) {
            if !suf.is_empty() && suf.bytes().all(|b| b.is_ascii_digit()) {
                return Some(base);
            }
        }
    }
    None
}

fn parse_angle_fade_axis(v: &Value) -> Option<AngleFadeAxis> {
    let o = v.as_object()?;
    Some(AngleFadeAxis {
        min_opacity: f32_val(o.get("minOpacity"), 0.0).clamp(0.0, 1.0),
        max_opacity: f32_val(o.get("maxOpacity"), 1.0).clamp(0.0, 1.0),
        fade_in_start: o
            .get("fadeInStart")
            .and_then(|x| x.as_f64())
            .map(|n| n as f32),
        fade_in_end: o
            .get("fadeInEnd")
            .and_then(|x| x.as_f64())
            .map(|n| n as f32),
        fade_out_start: o
            .get("fadeOutStart")
            .and_then(|x| x.as_f64())
            .map(|n| n as f32),
        fade_out_end: o
            .get("fadeOutEnd")
            .and_then(|x| x.as_f64())
            .map(|n| n as f32),
    })
}

fn parse_part_mesh(v: &Value) -> Option<PartMesh> {
    let o = v.as_object()?;
    let vertices: Vec<f32> = o
        .get("vertices")?
        .as_array()?
        .iter()
        .filter_map(|x| x.as_f64().map(|n| n as f32))
        .collect();
    let triangles: Vec<u16> = o
        .get("triangles")?
        .as_array()?
        .iter()
        .filter_map(|x| x.as_u64().map(|n| n as u16))
        .collect();
    if vertices.len() < 6 || triangles.len() < 3 {
        return None;
    }
    let hash = o
        .get("hash")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_owned();
    Some(PartMesh {
        vertices,
        triangles,
        hash,
    })
}

fn parse_part_drape(v: &Value) -> Option<PartDrape> {
    let o = v.as_object()?;
    let cols = o.get("cols")?.as_u64()? as usize;
    let rows = o.get("rows")?.as_u64()? as usize;
    let weights: Vec<f32> = o
        .get("weights")?
        .as_array()?
        .iter()
        .filter_map(|x| x.as_f64().map(|n| n as f32))
        .collect();
    if cols == 0 || rows == 0 || weights.len() != (cols + 1) * (rows + 1) {
        return None;
    }
    let amp = o.get("amp").and_then(|x| x.as_f64()).map(|n| n as f32);
    Some(PartDrape {
        cols,
        rows,
        weights,
        amp,
    })
}

/// Parses a `rig.json` string (schema 1 or schema 2) into a validated pixel-space [`RigManifest`].
pub fn parse_rig_manifest_str(
    json_text: &str,
    fallback_name: &str,
) -> Result<RigManifest, Live2DAssetError> {
    let root: Value = serde_json::from_str(json_text)
        .map_err(|err| Live2DAssetError::Parse(format!("rig.json JSON 语法错误: {err}")))?;
    let obj = root
        .as_object()
        .ok_or_else(|| Live2DAssetError::Parse("rig.json 根节点必须是 JSON 对象".to_owned()))?;

    let canvas_width = f32_val(obj.get("canvasWidth"), 0.0);
    let canvas_height = f32_val(obj.get("canvasHeight"), 0.0);
    if !(canvas_width > 0.0 && canvas_height > 0.0) {
        return Err(Live2DAssetError::Parse(
            "rig.json 缺少有效的 canvasWidth / canvasHeight".to_owned(),
        ));
    }
    let schema = obj.get("schema").and_then(|v| v.as_u64()).unwrap_or(1);
    let convert_norm = schema != 2;

    let model_name = obj
        .get("modelName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name)
        .to_owned();
    let display_name = obj
        .get("displayName")
        .and_then(|v| v.as_str())
        .or_else(|| {
            obj.get("studio")
                .and_then(|s| s.get("displayName"))
                .and_then(|v| v.as_str())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or(&model_name)
        .to_owned();

    let head_pivot = pair_f32(obj.get("headPivot"))
        .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))
        .unwrap_or([canvas_width * 0.5, canvas_height * 0.25]);
    let neck_pivot = pair_f32(obj.get("neckPivot"))
        .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))
        .unwrap_or([head_pivot[0], head_pivot[1] + canvas_height * 0.06]);
    let eye_l_center = pair_f32(obj.get("eyeLCenter"))
        .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))
        .unwrap_or([
            head_pivot[0] + canvas_width * 0.06,
            head_pivot[1] - canvas_height * 0.02,
        ]);
    let eye_r_center = pair_f32(obj.get("eyeRCenter"))
        .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))
        .unwrap_or([
            head_pivot[0] - canvas_width * 0.06,
            head_pivot[1] - canvas_height * 0.02,
        ]);
    let mouth_center = pair_f32(obj.get("mouthCenter"))
        .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))
        .unwrap_or([head_pivot[0], head_pivot[1] + canvas_height * 0.03]);

    let raw_parts = obj
        .get("parts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| Live2DAssetError::Parse("rig.json 缺少 parts 数组".to_owned()))?;

    let mut part_ids: HashSet<String> = HashSet::with_capacity(raw_parts.len());
    let mut paired_cat_ear_glow: HashSet<&'static str> = HashSet::new();
    for rp in raw_parts {
        if let Some(po) = rp.as_object() {
            if let Some(id) = po.get("id").and_then(|v| v.as_str()) {
                if !part_ids.insert(id.to_owned()) {
                    return Err(Live2DAssetError::Parse(format!("Duplicate part id: {id}")));
                }
                let is_glow = po.get("glowOverlay").and_then(|v| v.as_bool()) == Some(true)
                    || po.get("ledGlow").and_then(|v| v.as_bool()) == Some(true);
                if is_glow {
                    if let Some(base) = is_cat_ear_glow_id(id) {
                        paired_cat_ear_glow.insert(base);
                    }
                }
            }
        }
    }

    let mut parts: Vec<PartMeta> = Vec::with_capacity(raw_parts.len());
    let mut z_anchors: Vec<(usize, String, f32)> = Vec::new();
    let mut glow_fade_parts: Vec<String> = Vec::new();
    let mut mesh_source_children: HashMap<String, Vec<String>> = HashMap::new();
    let mut mesh_source_parents: Vec<(usize, String)> = Vec::new();

    for (idx, rp) in raw_parts.iter().enumerate() {
        let Some(po) = rp.as_object() else { continue };
        let Some(id) = po.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(bounds) = po.get("bounds").and_then(parse_bounds) else {
            continue;
        };
        let src = po
            .get("src")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let pivot = pair_f32(po.get("pivot"))
            .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))
            .unwrap_or([bounds.x + bounds.w * 0.5, bounds.y + bounds.h * 0.5]);

        let base_id = po.get("meshSource").and_then(|v| v.as_str()).unwrap_or(id);
        if let Some(ms) = po.get("meshSource").and_then(|v| v.as_str()) {
            mesh_source_children
                .entry(ms.to_owned())
                .or_default()
                .push(id.to_owned());
            mesh_source_parents.push((parts.len(), ms.to_owned()));
        }

        let arm_pose = po
            .get("armPose")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        let is_alt_arm = avatar_core::live2d::deformer::classify_arm_pose_part(
            id,
            arm_pose.as_deref(),
        )
        .is_some_and(|(_, slot)| slot != avatar_core::live2d::deformer::ArmPoseSlot::Down);
        let mut visible = po.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
        if (is_alt_hand_id(id) || is_alt_arm) && po.get("visible").is_none() {
            visible = false;
        }
        let mut opacity = f32_val(po.get("opacity"), 1.0).clamp(0.0, 1.0);
        let mut led_glow = po.get("ledGlow").and_then(|v| v.as_bool());
        if po.get("glowOverlay").and_then(|v| v.as_bool()) == Some(true) {
            led_glow = Some(true);
            opacity = 0.0;
            glow_fade_parts.push(id.to_owned());
        } else if let Some(base) = is_cat_ear_base_id(id) {
            if paired_cat_ear_glow.contains(base) && led_glow.is_none() {
                led_glow = Some(false);
            }
        }

        let mut role = po.get("role").and_then(|v| v.as_str()).map(str::to_owned);
        let mut grip = po.get("grip").and_then(|g| {
            let go = g.as_object()?;
            let target = go.get("part")?.as_str()?.to_owned();
            let at = pair_f32(go.get("at"))
                .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm))?;
            let part2 = go.get("part2").and_then(|v| v.as_str()).map(str::to_owned);
            let at2 = pair_f32(go.get("at2"))
                .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm));
            let mode = match go.get("mode").and_then(|v| v.as_str()) {
                Some("blend") => Some(PartGripMode::Blend),
                Some("rigid") => Some(PartGripMode::Rigid),
                Some("pendulum") => Some(PartGripMode::Pendulum),
                _ => None,
            };
            Some(PartGrip {
                part: target,
                at,
                part2,
                at2,
                mode,
            })
        });

        if role.is_none() {
            if base_id == "blush_fx" {
                role = Some("blush".to_owned());
            } else if base_id == "face_gloom" {
                role = Some("face_extra".to_owned());
            } else if base_id.starts_with("eye_L_tear")
                || base_id.starts_with("eye_R_tear")
                || base_id.starts_with("eye_L_heart")
                || base_id.starts_with("eye_R_heart")
            {
                role = Some("eye_generic".to_owned());
            } else if base_id == "fx_sweat" || base_id == "fx_anger" {
                role = Some("prop_head".to_owned());
            } else if base_id == "hair_cheek_L"
                || base_id == "hair_cheek_R"
                || base_id == "hair_temple_L"
                || base_id == "hair_temple_R"
            {
                role = Some("hair_side".to_owned());
            } else if let Some(side) = base_id.strip_prefix("hairpin_ribbon_") {
                let target = format!("butterfly_{side}");
                if part_ids.contains(&target) {
                    role = Some("pendant".to_owned());
                    if grip.is_none() {
                        grip = Some(PartGrip {
                            part: target,
                            at: pivot,
                            part2: None,
                            at2: None,
                            mode: Some(PartGripMode::Pendulum),
                        });
                    }
                }
            } else if let Some(side) = base_id.strip_prefix("earring_") {
                let target = format!("ear_{side}");
                if part_ids.contains(&target) {
                    role = Some("pendant".to_owned());
                    if grip.is_none() {
                        grip = Some(PartGrip {
                            part: target,
                            at: pivot,
                            part2: None,
                            at2: None,
                            mode: Some(PartGripMode::Pendulum),
                        });
                    }
                }
            }
        }

        let mut z_index = f32_val(po.get("zIndex"), idx as f32);
        if let Some(za) = po.get("zAnchor").and_then(|v| v.as_object()) {
            if let Some(target_id) = za.get("part").and_then(|v| v.as_str()) {
                let delta = f32_val(za.get("delta"), 0.1);
                z_anchors.push((parts.len(), target_id.to_owned(), delta));
                z_index = f32_val(po.get("zIndex"), 0.0);
            }
        }

        let blend = match po.get("blend").and_then(|v| v.as_str()) {
            Some("multiply") => PartBlendMode::Multiply,
            _ => PartBlendMode::Normal,
        };
        let angle_opacity = po.get("angleOpacity").and_then(|ao| {
            let o = ao.as_object()?;
            let x = o.get("x").and_then(parse_angle_fade_axis);
            let y = o.get("y").and_then(parse_angle_fade_axis);
            if x.is_some() || y.is_some() {
                Some(AngleFade { x, y })
            } else {
                None
            }
        });
        let swing = po.get("swing").and_then(|sw| {
            let o = sw.as_object()?;
            Some(TwintailSwing {
                amp: f32_val(o.get("amp"), 1.0),
                follow: o.get("follow").and_then(|x| x.as_f64()).map(|n| n as f32),
                bend: o.get("bend").and_then(|x| x.as_f64()).map(|n| n as f32),
            })
        });

        let mut part = PartMeta {
            id: id.to_owned(),
            name: po
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(id)
                .to_owned(),
            name_zh: po
                .get("nameZh")
                .and_then(|v| v.as_str())
                .unwrap_or(id)
                .to_owned(),
            group: po
                .get("group")
                .and_then(|v| v.as_str())
                .unwrap_or("body")
                .to_owned(),
            z_index,
            pivot,
            mesh_cols: po
                .get("meshCols")
                .and_then(|v| v.as_u64())
                .unwrap_or(4)
                .max(1) as usize,
            mesh_rows: po
                .get("meshRows")
                .and_then(|v| v.as_u64())
                .unwrap_or(4)
                .max(1) as usize,
            src,
            bounds,
            visible,
            opacity,
            clip_by: po.get("clipBy").and_then(|v| v.as_str()).map(str::to_owned),
            clip_invert: po
                .get("clipInvert")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            mask_only: po
                .get("maskOnly")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            led_glow,
            blend,
            role,
            side: po.get("side").and_then(|v| v.as_str()).map(str::to_owned),
            role_as: po.get("roleAs").and_then(|v| v.as_str()).map(str::to_owned),
            grip,
            angle_opacity,
            mesh: po.get("mesh").and_then(parse_part_mesh),
            drape: po.get("drape").and_then(parse_part_drape),
            follow_body: f32_val(po.get("followBody"), 0.0).clamp(0.0, 1.0),
            turn: super::head_turn::part(rp),
            hair_mode: po
                .get("hairMode")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            swing,
            arm_pose,
            wrist_anchor: pair_f32(po.get("wrist"))
                .map(|p| to_canvas_px(p, canvas_width, canvas_height, convert_norm)),
            wrist_dir: pair_f32(po.get("wristDir")),
        };

        if po.get("attach").and_then(|v| v.as_str()) == Some("head") && part.role.is_none() {
            let resolved = resolve_role(
                &part.id,
                &part.group,
                part.role.as_deref(),
                part.side.as_deref(),
                part.role_as.as_deref(),
            );
            if !moves_with_head(resolved.role) {
                part.role = Some("prop_head".to_owned());
            }
        }

        parts.push(part);
    }

    for (child_idx, parent_id) in mesh_source_parents {
        if parts[child_idx].role.is_none() {
            if let Some(parent_role) = parts
                .iter()
                .find(|p| p.id == parent_id)
                .and_then(|p| p.role.clone())
            {
                parts[child_idx].role = Some(parent_role);
            }
        }
    }

    let z_map: HashMap<String, f32> = parts.iter().map(|p| (p.id.clone(), p.z_index)).collect();
    for (pidx, target_id, delta) in z_anchors {
        if let Some(&tz) = z_map.get(&target_id) {
            parts[pidx].z_index = tz + delta;
        }
    }
    parts.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));

    let bust = parse_bust(
        obj.get("bust"),
        convert_norm,
        canvas_width,
        canvas_height,
        neck_pivot,
        eye_l_center,
        eye_r_center,
        &parts,
    );
    let head_range = obj
        .get("headRange")
        .and_then(|v| v.as_object())
        .map(|o| HeadRangeConfig {
            x: f32_val(o.get("x"), 1.0).clamp(0.1, 3.0),
            y: f32_val(o.get("y"), 1.0).clamp(0.1, 3.0),
            z: f32_val(o.get("z"), 1.0).clamp(0.1, 3.0),
        });
    let jaw_mesh = obj
        .get("jawMesh")
        .and_then(|v| v.as_object())
        .map(|o| JawMeshConfig {
            drop_px: f32_val(o.get("dropPx"), 16.0),
            pivot_y: f32_val(o.get("pivotY"), mouth_center[1]),
            width: f32_val(o.get("width"), 180.0).max(20.0),
            bottom_y: o.get("bottomY").and_then(|x| x.as_f64()).map(|n| n as f32),
        });
    let mouth = parse_mouth_profile(obj.get("mouth"));
    let arm_swing = obj
        .get("armSwing")
        .and_then(|v| v.as_object())
        .map(|o| ArmSwingConfig {
            inward: f32_val(o.get("in"), 0.25).clamp(0.0, 1.2),
            outward: f32_val(o.get("out"), 0.25).clamp(0.0, 1.2),
            keep_in_frame: o
                .get("keepInFrame")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
        })
        .unwrap_or_default();

    let mirror_axis_x = f32_val(obj.get("mirrorAxisX"), head_pivot[0]);
    let parallax_scale = obj
        .get("head9Axis")
        .and_then(|v| v.get("parallaxScale"))
        .and_then(|v| v.as_f64())
        .map(|n| n as f32)
        .unwrap_or(1.0);

    let deformers = if let Some(arr) = obj.get("deformers").and_then(|v| v.as_array()) {
        parse_deformers(arr, false, mirror_axis_x, &mesh_source_children)
    } else if let Some(arr) = obj
        .get("head9Axis")
        .and_then(|h| h.get("deformers"))
        .and_then(|v| v.as_array())
    {
        parse_deformers(arr, true, mirror_axis_x, &mesh_source_children)
    } else {
        Vec::new()
    };

    let head9axis = if !deformers.is_empty() || (parallax_scale - 1.0).abs() > 1e-4 {
        Some(Head9AxisConfig {
            parallax_scale,
            deformers,
        })
    } else {
        None
    };

    let deformer_slice = head9axis
        .as_ref()
        .map(|h| h.deformers.as_slice())
        .unwrap_or(&[]);
    let mut blends = obj
        .get("blends")
        .and_then(|v| v.as_array())
        .map(|arr| parse_blends(arr, deformer_slice, &parts, mirror_axis_x))
        .unwrap_or_default();

    if !glow_fade_parts.is_empty() && !blends.iter().any(|b| b.id == "cat_ear_glow_fade") {
        blends.push(RigBlend {
            id: "cat_ear_glow_fade".to_owned(),
            param: "ParamCatEarGlow".to_owned(),
            keys: vec![0.0, 1.0],
            deformers: Vec::new(),
            parts: glow_fade_parts
                .into_iter()
                .map(|part| RigBlendPartTarget {
                    part,
                    opacity: vec![0.0, 1.0],
                    shapes: None,
                    mesh_hash: None,
                })
                .collect(),
        });
    }

    let glue = obj
        .get("glue")
        .and_then(|v| v.as_array())
        .map(|arr| parse_glue(arr, &parts, mirror_axis_x))
        .unwrap_or_default();

    let (physics, physics_fps) = obj
        .get("physics")
        .map(parse_physics)
        .unwrap_or((None, None));
    let mut render = parse_render_config(obj);
    let setting = |key: &str| obj.get(key).or_else(|| root.get("render")?.get(key));
    if let Some(value) = setting("reboundProfile") {
        render.rebound_profile = serde_json::from_value(value.clone())
            .map_err(|e| Live2DAssetError::Parse(format!("reboundProfile: {e}")))?;
    }
    if let Some(value) = setting("eyeLids") {
        let lids: avatar_core::live2d::manifest::EyeLids = serde_json::from_value(value.clone())
            .map_err(|e| Live2DAssetError::Parse(format!("eyeLids: {e}")))?;
        if !lids.valid() {
            return Err(Live2DAssetError::Parse("Invalid eyeLids geometry".into()));
        }
        render.eye_lids = Some(lids);
    }
    let hair_hang = obj
        .get("hairHang")
        .and_then(|v| v.as_f64())
        .map(|n| n as f32)
        .or(render.hair_hang);
    let motions = obj
        .get("motions")
        .or_else(|| obj.get("studio").and_then(|s| s.get("motions")))
        .and_then(|v| v.as_array())
        .map(|arr| parse_motions(arr))
        .unwrap_or_default();
    let yaw_limit = obj
        .get("studio")
        .and_then(|s| s.get("yawLimit"))
        .or_else(|| obj.get("faceTurn").and_then(|f| f.get("yawLimit")))
        .and_then(|v| v.as_f64())
        .map(|n| (n as f32).clamp(10.0, 40.0))
        .unwrap_or(30.0);
    let face_turn = super::head_turn::parse(&root);
    let capabilities = detect_capabilities(&parts, bust.is_some(), head9axis.is_some() || face_turn.version == 2);

    Ok(RigManifest {
        model_name,
        display_name,
        canvas_width,
        canvas_height,
        head_pivot,
        neck_pivot,
        eye_l_center,
        eye_r_center,
        mouth_center,
        parts,
        bust,
        head_range,
        hair_hang,
        jaw_mesh,
        mouth,
        head9axis,
        blends,
        glue,
        arm_swing,
        physics,
        physics_fps,
        render,
        motions,
        yaw_limit,
        face_turn,
        capabilities,
    })
}
