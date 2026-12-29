//! Physics chain, motion clip, render config, and capability parsers for `rig.json`.

use std::collections::HashMap;

use avatar_core::live2d::{
    manifest::{
        BangsShadowConfig, EyeGazeConfig, HairPhysicsTuning, MouthProfile, PartMeta,
        PhysicsChainSpec, PhysicsIntensity, PhysicsNode, PhysicsOutput, PhysicsSignal, PhysicsTerm,
        RenderConfig, RigBustConfig, RigCapabilities,
    },
    motion::{MotionBeat, MotionClip, MotionEase, MotionKeyframe},
    roles::{PartRole, resolve_role},
};
use serde_json::Value;

use super::parse_deformers::{f32_val, pair_f32};

pub fn is_alt_hand_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("hand_") else {
        return false;
    };
    let rest = rest
        .strip_prefix("L_")
        .or_else(|| rest.strip_prefix("R_"));
    let Some(tail) = rest else { return false };
    for gesture in ["open", "point", "fist", "peace", "heart"] {
        if tail == gesture {
            return true;
        }
        if let Some(suffix) = tail.strip_prefix(gesture).and_then(|s| s.strip_prefix('_')) {
            if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

/// Parses `physics: { fps?, chains: [...] }` from `rig.json`.
pub fn parse_physics(raw: &Value) -> (Option<Vec<PhysicsChainSpec>>, Option<f32>) {
    let Some(obj) = raw.as_object() else {
        return (None, None);
    };
    let fps = obj
        .get("fps")
        .and_then(|v| v.as_f64())
        .map(|f| (f as f32).clamp(30.0, 120.0));
    let Some(chains_arr) = obj.get("chains").and_then(|v| v.as_array()) else {
        return (None, fps);
    };
    let mut chains = Vec::with_capacity(chains_arr.len());
    for raw_c in chains_arr {
        let Some(co) = raw_c.as_object() else { continue };
        let Some(id) = co.get("id").and_then(|v| v.as_str()) else { continue };
        if co.get("solver").or_else(|| obj.get("solver")).and_then(Value::as_str) == Some("pendulum2d") {
            if let Some(chain) = super::strand::parse(raw_c, id) {
                chains.push(chain);
            }
            continue;
        }
        let nodes: Vec<PhysicsNode> = co
            .get("nodes")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|n| {
                        let no = n.as_object()?;
                        Some(PhysicsNode {
                            length: f32_val(no.get("length"), 1.0).max(0.05),
                            reaction: f32_val(no.get("reaction"), 1.0),
                            damping: f32_val(no.get("damping"), 4.0).max(0.0),
                            stiffness: f32_val(no.get("stiffness"), 40.0).max(0.1),
                            scale: f32_val(no.get("scale"), 1.0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if nodes.is_empty() {
            continue;
        }
        let parse_terms = |key: &str| -> Vec<PhysicsTerm> {
            co.get(key)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| {
                            let to = t.as_object()?;
                            let param = to.get("param").and_then(|v| v.as_str()).map(str::to_owned);
                            let signal = to
                                .get("signal")
                                .and_then(|v| v.as_str())
                                .and_then(PhysicsSignal::from_str);
                            if param.is_none() && signal.is_none() {
                                return None;
                            }
                            Some(PhysicsTerm {
                                param,
                                signal,
                                weight: f32_val(to.get("weight"), 0.0),
                                center: to.get("center").and_then(|v| v.as_f64()).map(|n| n as f32),
                                clamp: to.get("clamp").and_then(|v| v.as_f64()).map(|n| n as f32),
                                abs: to.get("abs").and_then(|v| v.as_bool()).unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let outputs: Vec<PhysicsOutput> = co
            .get("outputs")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|o| {
                        let oo = o.as_object()?;
                        let param = oo.get("param")?.as_str()?.to_owned();
                        let node = oo.get("node")?.as_u64()? as usize;
                        if node >= nodes.len() {
                            return None;
                        }
                        Some(PhysicsOutput {
                            param,
                            node,
                            clamp: oo.get("clamp").and_then(|v| v.as_f64()).map(|n| n as f32),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let intensity = match co.get("intensity").and_then(|v| v.as_str()) {
            Some("cloth") => PhysicsIntensity::Cloth,
            Some("jelly") => PhysicsIntensity::Jelly,
            Some("ear") => PhysicsIntensity::Ear,
            _ => PhysicsIntensity::None,
        };
        chains.push(PhysicsChainSpec {
            strand: None,
            id: id.to_owned(),
            nodes,
            angle: parse_terms("angle"),
            r#move: parse_terms("move"),
            user_springs: co.get("springs").and_then(|v| v.as_str()) != Some("fixed"),
            stiffness: f32_val(co.get("stiffness"), 1.0).max(0.01),
            damping: f32_val(co.get("damping"), 1.0).max(0.01),
            intensity,
            hair_tuning: co.get("tuning").and_then(|v| v.as_str()) == Some("hair"),
            limit: co.get("limit").and_then(|v| v.as_f64()).map(|n| n as f32),
            mix: f32_val(co.get("mix"), 1.0).clamp(0.0, 1.0),
            outputs,
        });
    }
    (Some(chains), fps)
}

/// Parses `motions` array from `rig.json` (or `studio.motions`).
pub fn parse_motions(raw_list: &[Value]) -> Vec<MotionClip> {
    let mut clips = Vec::new();
    for raw in raw_list {
        let Some(obj) = raw.as_object() else { continue };
        let Some(id) = obj.get("id").and_then(|v| v.as_str()) else { continue };
        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(id)
            .to_owned();
        let name_zh = obj
            .get("nameZh")
            .and_then(|v| v.as_str())
            .unwrap_or(&name)
            .to_owned();
        let description = obj
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let duration = f32_val(obj.get("duration"), 4.0).max(0.1);
        let looping = obj.get("loop").and_then(|v| v.as_bool()).unwrap_or(true);
        let mut tracks: HashMap<String, Vec<MotionKeyframe>> = HashMap::new();
        if let Some(tmap) = obj.get("tracks").and_then(|v| v.as_object()) {
            for (param_id, kfs_val) in tmap {
                let Some(arr) = kfs_val.as_array() else { continue };
                let mut kfs = Vec::with_capacity(arr.len());
                for kf in arr {
                    let Some(ko) = kf.as_object() else { continue };
                    let t = f32_val(ko.get("t"), 0.0);
                    let v = f32_val(ko.get("v"), 0.0);
                    let ease = ko
                        .get("ease")
                        .and_then(|e| e.as_str())
                        .map(MotionEase::from_str)
                        .unwrap_or(MotionEase::EaseInOut);
                    let bezier = ko
                        .get("bezier")
                        .or_else(|| ko.get("ease").filter(|e| e.is_array()))
                        .and_then(|e| e.as_array())
                        .and_then(|a| {
                            if a.len() == 4 {
                                Some([
                                    a[0].as_f64()? as f32,
                                    a[1].as_f64()? as f32,
                                    a[2].as_f64()? as f32,
                                    a[3].as_f64()? as f32,
                                ])
                            } else {
                                None
                            }
                        });
                    kfs.push(MotionKeyframe { t, v, ease, bezier });
                }
                if !kfs.is_empty() {
                    tracks.insert(param_id.clone(), kfs);
                }
            }
        }
        let beats: Vec<MotionBeat> = obj
            .get("beats")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|b| {
                        let bo = b.as_object()?;
                        Some(MotionBeat {
                            t: f32_val(bo.get("t"), 0.0),
                            label: bo.get("label")?.as_str()?.to_owned(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        clips.push(MotionClip {
            id: id.to_owned(),
            name,
            name_zh,
            description,
            duration,
            looping,
            beats,
            tracks,
        });
    }
    clips
}

pub fn parse_bust(
    raw: Option<&Value>,
    convert_norm: bool,
    canvas_width: f32,
    canvas_height: f32,
    neck_pivot: [f32; 2],
    eye_l_center: [f32; 2],
    eye_r_center: [f32; 2],
    parts: &[PartMeta],
) -> Option<RigBustConfig> {
    if matches!(raw, Some(Value::Bool(false)) | Some(Value::Null)) {
        return None;
    }
    let has_torso = parts.iter().any(|p| {
        p.id == "body_inner"
            || p.id.starts_with("body_")
            || p.id.starts_with("jacket_torso")
            || p.id.starts_with("bodice_")
    });
    if !has_torso {
        return None;
    }
    if let Some(o) = raw.and_then(|v| v.as_object()) {
        let left = pair_f32(o.get("left"))?;
        let right = pair_f32(o.get("right"))?;
        let radius = pair_f32(o.get("radius"))?;
        let norm = convert_norm && left[0] <= 1.5 && left[1] <= 1.5 && right[0] <= 1.5;
        let sx = if norm { canvas_width } else { 1.0 };
        let sy = if norm { canvas_height } else { 1.0 };
        let r_norm = norm && radius[0] <= 1.5 && radius[1] <= 1.5;
        return Some(RigBustConfig {
            left: [left[0] * sx, left[1] * sy],
            right: [right[0] * sx, right[1] * sy],
            radius: [
                (radius[0] * if r_norm { canvas_width } else { 1.0 }).max(4.0),
                (radius[1] * if r_norm { canvas_height } else { 1.0 }).max(4.0),
            ],
            amount: f32_val(o.get("amount"), 1.0).clamp(0.0, 2.0),
        });
    }
    let eye_y = (eye_l_center[1] + eye_r_center[1]) * 0.5;
    let head_unit = (neck_pivot[1] - eye_y).max(24.0);
    let eye_half = ((eye_l_center[0] - eye_r_center[0]).abs() * 0.5).max(12.0);
    let left_sign = if eye_l_center[0] >= eye_r_center[0] { 1.0 } else { -1.0 };
    let half_sep = eye_half * 1.2;
    let cy = neck_pivot[1] + head_unit * 1.05;
    let rx = half_sep * 0.95;
    Some(RigBustConfig {
        left: [neck_pivot[0] + left_sign * half_sep, cy],
        right: [neck_pivot[0] - left_sign * half_sep, cy],
        radius: [rx, rx * 0.92],
        amount: 0.6,
    })
}

pub fn parse_mouth_profile(raw: Option<&Value>) -> MouthProfile {
    let mut mp = MouthProfile::default();
    let Some(o) = raw.and_then(|v| v.as_object()) else {
        return mp;
    };
    mp.hinge_v = f32_val(o.get("hingeV"), mp.hinge_v).clamp(0.0, 0.95);
    mp.open_gain = f32_val(o.get("openGain"), mp.open_gain).clamp(0.1, 3.0);
    mp.form_gain = f32_val(o.get("formGain"), mp.form_gain).clamp(0.1, 3.0);
    mp.round_gain = f32_val(o.get("roundGain"), mp.round_gain).clamp(0.1, 3.0);
    mp.press_gain = f32_val(o.get("pressGain"), mp.press_gain).clamp(0.1, 3.0);
    mp.shift_gain = f32_val(o.get("shiftGain"), mp.shift_gain).clamp(0.1, 3.0);
    mp.px_scale = f32_val(o.get("pxScale"), mp.px_scale).clamp(0.25, 3.0);
    mp.fallback_jaw_gain = f32_val(o.get("fallbackJawGain"), mp.fallback_jaw_gain).clamp(0.0, 3.0);
    mp
}

pub fn parse_render_config(root: &serde_json::Map<String, Value>) -> RenderConfig {
    let mut cfg = RenderConfig::default();
    if let Some(bs) = root
        .get("appearance")
        .and_then(|a| a.get("bangsShadow"))
        .and_then(|v| v.as_f64())
    {
        cfg.bangs_shadow.alpha = (bs as f32).clamp(0.0, 1.0);
        cfg.bangs_shadow.offset_y = 6.0;
    }
    let Some(r) = root.get("render").and_then(|v| v.as_object()) else {
        return cfg;
    };
    if let Some(bs) = r.get("bangsShadow").and_then(|v| v.as_object()) {
        let mut color = BangsShadowConfig::default().color;
        if let Some(arr) = bs.get("color").and_then(|v| v.as_array()) {
            if arr.len() == 3 {
                color = [
                    arr[0].as_f64().unwrap_or(color[0] as f64) as f32,
                    arr[1].as_f64().unwrap_or(color[1] as f64) as f32,
                    arr[2].as_f64().unwrap_or(color[2] as f64) as f32,
                ];
            }
        }
        cfg.bangs_shadow = BangsShadowConfig {
            alpha: f32_val(bs.get("alpha"), cfg.bangs_shadow.alpha).clamp(0.0, 1.0),
            offset_y: f32_val(bs.get("offsetY"), cfg.bangs_shadow.offset_y),
            color,
        };
    }
    if let Some(eg) = r.get("eyeGaze").and_then(|v| v.as_object()) {
        cfg.eye_gaze = Some(EyeGazeConfig {
            iris_x: f32_val(eg.get("irisX"), 13.0),
            iris_up_y: f32_val(eg.get("irisUpY"), 8.5),
            iris_down_y: f32_val(eg.get("irisDownY"), 6.5),
            pupil_x: f32_val(eg.get("pupilX"), 15.5),
            pupil_up_y: f32_val(eg.get("pupilUpY"), 10.0),
            pupil_down_y: f32_val(eg.get("pupilDownY"), 7.5),
            highlight_main_x: f32_val(eg.get("highlightMainX"), 11.5),
            highlight_main_y: f32_val(eg.get("highlightMainY"), 7.0),
            highlight_sub_x: f32_val(eg.get("highlightSubX"), 14.0),
            highlight_sub_y: f32_val(eg.get("highlightSubY"), 8.5),
        });
    }
    if let Some(hp) = r.get("hairPhysics").and_then(|v| v.as_object()) {
        cfg.hair_physics = HairPhysicsTuning {
            damping: f32_val(hp.get("damping"), 1.0).clamp(0.2, 3.0),
            impulse: f32_val(hp.get("impulse"), 1.0).clamp(0.2, 3.0),
        };
    }
    cfg.collar_top = r.get("collarTop").and_then(|v| v.as_f64()).map(|n| n as f32);
    cfg.shoulder_lift = f32_val(r.get("shoulderLift"), 1.0);
    cfg.front_hair_unified = r
        .get("frontHairUnified")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    cfg.hair_hang = r.get("hairHang").and_then(|v| v.as_f64()).map(|n| n as f32);
    cfg.eye_jelly_gain = f32_val(r.get("eyeJellyGain"), 1.0);
    cfg.lash_wiggle = f32_val(r.get("lashWiggle"), 1.0);
    cfg.cheek_curve = r.get("cheekCurve").and_then(|v| v.as_f64()).map(|n| n as f32);
    cfg
}

pub fn detect_capabilities(
    parts: &[PartMeta],
    has_bust: bool,
    has_head9axis: bool,
) -> RigCapabilities {
    let mut caps = RigCapabilities {
        bust: has_bust,
        head9axis: has_head9axis,
        ..Default::default()
    };
    for p in parts {
        let role = resolve_role(
            &p.id,
            &p.group,
            p.role.as_deref(),
            p.side.as_deref(),
            p.role_as.as_deref(),
        )
        .role;
        if p.led_glow == Some(true)
            || (p.led_glow.is_none() && matches!(role, PartRole::CatEar | PartRole::HeadFin))
        {
            caps.led_glow = true;
        }
        if role == PartRole::WhaleTail {
            caps.whale_tail = true;
        }
        if role == PartRole::HeadFin {
            caps.head_fins = true;
        }
        if role == PartRole::CatEar {
            caps.cat_ears = true;
        }
        if role == PartRole::EyeStarry {
            caps.starry_eyes = true;
        }
        if is_alt_hand_id(&p.id) {
            if p.id.starts_with("hand_R_") {
                caps.hand_gestures_r = true;
            }
            if p.id.starts_with("hand_L_") {
                caps.hand_gestures_l = true;
            }
            if p.id.contains("_peace") {
                caps.has_hand_peace = true;
            }
        }
    }
    avatar_core::live2d::deformer::populate_arm_pose_capabilities(parts, &mut caps);
    caps
}
