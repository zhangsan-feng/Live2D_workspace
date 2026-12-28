//! MCP tools for 3D scene inspection, models, skeleton/morph/IK posing, timeline, camera, and 3D-to-2D rendering.

use avatar_core::scene3d::{
    CameraFraming3D, PreviewBackdrop3D, PreviewCameraSource3D, ShadingStyle3D,
};
use avatar_pipeline::{AppController, BuiltinAction3D};
use serde_json::{Value, json};

pub fn tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "scene3d_get",
            "description": "Read the 3D workspace models, transforms, render options, camera, and timeline snapshot",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "model3d_control",
            "description": "Select, toggle visibility, focus camera, nudge or reset transform of a loaded 3D model",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["select", "toggle_visibility", "nudge_transform", "reset_transform", "focus"]},
                    "index": {"type": "integer", "minimum": 0},
                    "d_position": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "d_rotation_deg": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "d_scale": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "skeleton3d_get",
            "description": "Read bones, morphs, and IK targets for a loaded 3D model",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "model_index": {"type": "integer", "minimum": 0}
                }
            }
        }),
        json!({
            "name": "skeleton3d_pose",
            "description": "Pose a 3D model's bone rotation, morph weight, or IK targets",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["rotate_bone", "reset_pose", "set_morph", "set_ik_enabled", "move_ik"]},
                    "model_index": {"type": "integer", "minimum": 0},
                    "bone": {"type": "integer", "minimum": 0},
                    "rotation_deg": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "morph": {"type": "integer", "minimum": 0},
                    "weight": {"type": ["number", "null"]},
                    "enabled": {"type": "boolean"},
                    "axis": {"type": "integer", "minimum": 0, "maximum": 2},
                    "delta": {"type": "number"}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "timeline3d_control",
            "description": "Control 3D motion timeline playback, seeking, looping, blending, or built-in actions",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["play", "pause", "seek", "set_looping", "builtin_action", "new_action", "set_blend", "clear_blend", "clear"]},
                    "model_index": {"type": "integer", "minimum": 0},
                    "frame": {"type": "integer", "minimum": 0},
                    "looping": {"type": "boolean"},
                    "builtin": {"type": "string", "enum": ["Idle", "Nod", "Shake", "Wave"]},
                    "percent": {"type": "integer", "minimum": 0, "maximum": 100}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "camera3d_set",
            "description": "Adjust the 3D viewport or independent 3D-to-2D render camera framing and source",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "preset": {"type": "string", "enum": ["perspective", "front", "top", "right"]},
                    "framing": {"type": "string", "enum": ["FullBody", "UpperBody", "FaceCloseUp", "SideThreeQuarter"]},
                    "preview_camera_source": {"type": "string", "enum": ["FollowViewport", "CustomCamera"]},
                    "sync_render_from_view": {"type": "boolean"},
                    "d_target": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "d_yaw_deg": {"type": "number"},
                    "d_pitch_deg": {"type": "number"},
                    "dist_steps": {"type": "number"},
                    "toggle_ortho": {"type": "boolean"}
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "render3d_options_set",
            "description": "Configure 3D-to-2D NPR shading, outline, textures, and preview backdrop options",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "shading": {"type": "string", "enum": ["Toon2D", "Standard", "FlatUnlit", "Clay"]},
                    "outline_enabled": {"type": "boolean"},
                    "outline_width": {"type": "number"},
                    "textures_enabled": {"type": "boolean"},
                    "show_bones": {"type": "boolean"},
                    "preview_2d_mode": {"type": "boolean"},
                    "preview_backdrop": {"type": "string", "enum": ["PaperLight", "StudioDark", "ChromaGreen", "Transparent"]}
                },
                "additionalProperties": false
            }
        }),
    ]
}

fn opt_usize(args: &Value, key: &str) -> Result<Option<usize>, String> {
    match args.get(key) {
        Some(v) if !v.is_null() => Ok(Some(
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| format!("Invalid integer: {key}"))?,
        )),
        _ => Ok(None),
    }
}

fn req_usize(args: &Value, key: &str) -> Result<usize, String> {
    opt_usize(args, key)?.ok_or_else(|| format!("Missing integer: {key}"))
}

fn opt_vec3(args: &Value, key: &str) -> Result<[f32; 3], String> {
    let Some(val) = args.get(key) else {
        return Ok([0.0; 3]);
    };
    let arr = val
        .as_array()
        .ok_or_else(|| format!("{key} must be a 3-number array"))?;
    if arr.len() != 3 {
        return Err(format!("{key} must have 3 elements"));
    }
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        let v = arr[i]
            .as_f64()
            .ok_or_else(|| format!("Invalid {key}[{i}]"))? as f32;
        if !v.is_finite() {
            return Err(format!("Non-finite value in {key}"));
        }
        out[i] = v;
    }
    Ok(out)
}

fn resolve_model_index(controller: &AppController, args: &Value, key: &str) -> Result<usize, String> {
    let count = controller.objects_3d().len();
    if count == 0 {
        return Err("No 3D model loaded".into());
    }
    let idx = opt_usize(args, key)?
        .or_else(|| controller.selected_model_3d())
        .unwrap_or(0);
    if idx >= count {
        return Err(format!("3D model index out of range: {idx}"));
    }
    Ok(idx)
}

fn timeline_json(t: &avatar_pipeline::TimelineSnapshot3D) -> Value {
    json!({
        "name": t.name,
        "target": t.target,
        "frame": t.frame,
        "end": t.end,
        "playing": t.playing,
        "looping": t.looping,
        "matched_tracks": t.matched_tracks,
        "total_tracks": t.total_tracks,
        "morph_tracks": t.morph_tracks,
        "blend_name": t.blend_name,
        "blend_percent": t.blend_percent,
    })
}

fn scene3d_snapshot(controller: &AppController) -> Value {
    let objects: Vec<Value> = controller
        .objects_3d()
        .into_iter()
        .enumerate()
        .map(|(i, (name, triangles, visible))| {
            let t = controller.model_transform_3d(i);
            json!({
                "index": i,
                "name": name,
                "triangles": triangles,
                "visible": visible,
                "transform": {
                    "position": t.position,
                    "rotation_deg": t.rotation_deg,
                    "scale": t.scale,
                }
            })
        })
        .collect();
    let cam = controller.render_camera_3d();
    json!({
        "objects": objects,
        "selected_object": controller.selected_model_3d(),
        "render_options": controller.render_options_3d(),
        "render_camera": {
            "target": cam.target,
            "yaw": cam.yaw,
            "pitch": cam.pitch,
            "distance": cam.distance,
            "orthographic": cam.orthographic,
        },
        "timeline": timeline_json(&controller.timeline_3d()),
    })
}

pub fn dispatch(
    controller: &AppController,
    name: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    match name {
        "scene3d_get" => Some(Ok(scene3d_snapshot(controller))),
        "model3d_control" => Some((|| {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .ok_or("Missing string: action")?;
            let idx = resolve_model_index(controller, args, "index")?;
            match action {
                "select" => controller.select_model_3d(Some(idx)),
                "toggle_visibility" => controller.toggle_model_3d(idx),
                "nudge_transform" => controller.nudge_model_transform_3d(
                    idx,
                    opt_vec3(args, "d_position")?,
                    opt_vec3(args, "d_rotation_deg")?,
                    opt_vec3(args, "d_scale")?,
                ),
                "reset_transform" => controller.reset_model_transform_3d(idx),
                "focus" => controller.focus_model_3d(idx),
                _ => return Err(format!("Unknown model3d action: {action}")),
            }
            Ok(scene3d_snapshot(controller))
        })()),
        "skeleton3d_get" => Some((|| {
            let idx = resolve_model_index(controller, args, "model_index")?;
            let bones: Vec<Value> = controller
                .model_bones_3d(idx)
                .into_iter()
                .map(|b| {
                    json!({
                        "index": b.index,
                        "name": b.name,
                        "name_en": b.name_en,
                        "parent": b.parent,
                        "rotation_deg": b.rotation_deg,
                    })
                })
                .collect();
            let morphs: Vec<Value> = controller
                .morphs_3d(idx)
                .into_iter()
                .map(|m| json!({"index": m.index, "name": m.name, "manual": m.manual}))
                .collect();
            let (ik_enabled, iks) = controller.ik_3d(idx);
            let ik_targets: Vec<Value> = iks
                .into_iter()
                .map(|k| json!({"index": k.index, "name": k.name, "translation": k.translation}))
                .collect();
            Ok(json!({
                "model_index": idx,
                "selected_bone": controller.selected_bone_3d(idx),
                "bones": bones,
                "morphs": morphs,
                "ik_enabled": ik_enabled,
                "ik_targets": ik_targets,
            }))
        })()),
        "skeleton3d_pose" => Some((|| {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .ok_or("Missing string: action")?;
            let idx = resolve_model_index(controller, args, "model_index")?;
            match action {
                "rotate_bone" => {
                    let bone = req_usize(args, "bone")?;
                    let rot = opt_vec3(args, "rotation_deg")?;
                    controller.set_bone_rotation_3d(idx, bone, rot);
                }
                "reset_pose" => controller.reset_bone_pose_3d(idx),
                "set_morph" => {
                    let morph = req_usize(args, "morph")?;
                    let weight = match args.get("weight") {
                        Some(Value::Null) | None => None,
                        Some(v) => Some(v.as_f64().ok_or("Invalid weight")? as f32),
                    };
                    controller.set_morph_3d(idx, morph, weight)?;
                }
                "set_ik_enabled" => {
                    let enabled = args
                        .get("enabled")
                        .and_then(|v| v.as_bool())
                        .ok_or("Missing boolean: enabled")?;
                    controller.set_ik_3d(idx, enabled)?;
                }
                "move_ik" => {
                    let bone = req_usize(args, "bone")?;
                    let axis = req_usize(args, "axis")?;
                    let delta = args
                        .get("delta")
                        .and_then(|v| v.as_f64())
                        .ok_or("Missing number: delta")? as f32;
                    controller.move_ik_target_3d(idx, bone, axis, delta)?;
                }
                _ => return Err(format!("Unknown skeleton3d action: {action}")),
            }
            Ok(json!({"ok": true, "model_index": idx}))
        })()),
        "timeline3d_control" => Some((|| {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .ok_or("Missing string: action")?;
            let snap = match action {
                "play" => controller.set_timeline_playing_3d(true)?,
                "pause" => controller.set_timeline_playing_3d(false)?,
                "seek" => {
                    let frame = args
                        .get("frame")
                        .and_then(|v| v.as_u64())
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or("Missing integer: frame")?;
                    controller.seek_timeline_3d(frame)?
                }
                "set_looping" => {
                    let looping = args
                        .get("looping")
                        .and_then(|v| v.as_bool())
                        .ok_or("Missing boolean: looping")?;
                    controller.set_timeline_looping_3d(looping)?
                }
                "builtin_action" => {
                    let idx = resolve_model_index(controller, args, "model_index")?;
                    let kind = match args.get("builtin").and_then(|v| v.as_str()) {
                        Some("Idle") => BuiltinAction3D::Idle,
                        Some("Nod") => BuiltinAction3D::Nod,
                        Some("Shake") => BuiltinAction3D::Shake,
                        Some("Wave") => BuiltinAction3D::Wave,
                        _ => return Err("builtin must be one of Idle, Nod, Shake, Wave".into()),
                    };
                    controller.builtin_action_3d(idx, kind)?
                }
                "new_action" => {
                    let idx = resolve_model_index(controller, args, "model_index")?;
                    controller.new_action_3d(idx)?
                }
                "set_blend" => {
                    let pct = args
                        .get("percent")
                        .and_then(|v| v.as_u64())
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or("Missing integer: percent")?;
                    controller.set_blend_3d(pct)?
                }
                "clear_blend" => controller.clear_blend_3d()?,
                "clear" => controller.clear_timeline_3d()?,
                _ => return Err(format!("Unknown timeline3d action: {action}")),
            };
            Ok(timeline_json(&snap))
        })()),
        "camera3d_set" => Some((|| {
            if let Some(p) = args.get("preset").and_then(|v| v.as_str()) {
                match p {
                    "perspective" => controller.camera_preset_3d(-0.95, 0.32, false),
                    "front" => controller.camera_preset_3d(-std::f32::consts::FRAC_PI_2, 0.0, true),
                    "top" => controller.camera_preset_3d(-std::f32::consts::FRAC_PI_2, 1.569, true),
                    "right" => controller.camera_preset_3d(0.0, 0.0, true),
                    _ => return Err(format!("Unknown camera preset: {p}")),
                }
            }
            if let Some(f) = args.get("framing") {
                let framing: CameraFraming3D =
                    serde_json::from_value(f.clone()).map_err(|e| e.to_string())?;
                controller.apply_render_camera_framing_3d(framing);
            }
            if let Some(src) = args.get("preview_camera_source") {
                let source: PreviewCameraSource3D =
                    serde_json::from_value(src.clone()).map_err(|e| e.to_string())?;
                controller.set_preview_camera_source_3d(source);
            }
            if args
                .get("sync_render_from_view")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                controller.set_render_camera_from_view_3d();
            }
            if args.get("d_target").is_some()
                || args.get("d_yaw_deg").is_some()
                || args.get("d_pitch_deg").is_some()
                || args.get("dist_steps").is_some()
                || args.get("toggle_ortho").is_some()
            {
                let d_target = opt_vec3(args, "d_target")?;
                let d_yaw = args.get("d_yaw_deg").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let d_pitch =
                    args.get("d_pitch_deg").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let dist = args.get("dist_steps").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let ortho = args
                    .get("toggle_ortho")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if !d_yaw.is_finite() || !d_pitch.is_finite() || !dist.is_finite() {
                    return Err("Camera deltas must be finite".into());
                }
                controller.nudge_render_camera_3d(d_target, d_yaw, d_pitch, dist, ortho);
            }
            Ok(scene3d_snapshot(controller))
        })()),
        "render3d_options_set" => Some((|| {
            let shading = match args.get("shading") {
                Some(v) => Some(
                    serde_json::from_value::<ShadingStyle3D>(v.clone())
                        .map_err(|e| e.to_string())?,
                ),
                None => None,
            };
            let backdrop = match args.get("preview_backdrop") {
                Some(v) => Some(
                    serde_json::from_value::<PreviewBackdrop3D>(v.clone())
                        .map_err(|e| e.to_string())?,
                ),
                None => None,
            };
            let outline_w = match args.get("outline_width") {
                Some(v) => {
                    let w = v.as_f64().ok_or("outline_width must be numeric")? as f32;
                    if !w.is_finite() {
                        return Err("outline_width must be finite".into());
                    }
                    Some(w.clamp(0.0, 10.0))
                }
                None => None,
            };
            let opts = controller.update_render_options_3d(|o| {
                if let Some(s) = shading {
                    o.shading = s;
                }
                if let Some(b) = backdrop {
                    o.preview_backdrop = b;
                }
                if let Some(w) = outline_w {
                    o.outline_width = w;
                }
                if let Some(v) = args.get("outline_enabled").and_then(|v| v.as_bool()) {
                    o.outline_enabled = v;
                }
                if let Some(v) = args.get("textures_enabled").and_then(|v| v.as_bool()) {
                    o.textures_enabled = v;
                }
                if let Some(v) = args.get("show_bones").and_then(|v| v.as_bool()) {
                    o.show_bones = v;
                }
                if let Some(v) = args.get("preview_2d_mode").and_then(|v| v.as_bool()) {
                    o.preview_2d_mode = v;
                }
            });
            Ok(json!(opts))
        })()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_pipeline::PipelineTopic;

    #[test]
    fn mcp_3d_tools_inspect_configure_and_reject_when_no_model_loaded() {
        let controller = AppController::new();
        let mut sub = controller.subscribe_events(&[PipelineTopic::RenderOptions, PipelineTopic::Camera]);

        let snap = dispatch(&controller, "scene3d_get", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(snap["objects"].as_array().unwrap().len(), 0);

        let opts = dispatch(
            &controller,
            "render3d_options_set",
            &json!({"shading": "FlatUnlit", "outline_enabled": false, "preview_2d_mode": true}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(opts["shading"], json!("FlatUnlit"));
        assert_eq!(opts["outline_enabled"], json!(false));
        assert_eq!(opts["preview_2d_mode"], json!(true));

        dispatch(
            &controller,
            "camera3d_set",
            &json!({"preset": "front", "preview_camera_source": "CustomCamera"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            sub.try_take(),
            [PipelineTopic::RenderOptions, PipelineTopic::Camera]
                .into_iter()
                .collect()
        );

        assert!(
            dispatch(
                &controller,
                "skeleton3d_get",
                &json!({"model_index": 0})
            )
            .unwrap()
            .is_err()
        );
    }
}
