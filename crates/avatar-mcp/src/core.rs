use avatar_core::{
    DisplayMode, Live2DTrackingMode, RenderDimension,
    live2d::{EXPRESSION_PRESETS, param_def},
};
use avatar_pipeline::AppController;
use avatar_tracking::OpenPoseFrame;
use serde_json::{Value, json};

pub fn tools() -> Value {
    let mut list = vec![
        json!({"name":"scene_get","description":"Read the active scene and tracking settings","inputSchema":{"type":"object","properties":{}}}),
        json!({"name":"scene_dimension_set","description":"Switch the shared scene between 2D and 3D","inputSchema":{"type":"object","properties":{"dimension":{"type":"string","enum":["Mode2D","Mode3D"]}},"required":["dimension"]}}),
        json!({"name":"display_mode_set","description":"Set Studio, Broadcast or DesktopPet mode","inputSchema":{"type":"object","properties":{"mode":{"type":"string","enum":["Studio","Broadcast","DesktopPet"]}},"required":["mode"]}}),
        json!({"name":"camera_zoom","description":"Change zoom in the active 2D or 3D scene","inputSchema":{"type":"object","properties":{"steps":{"type":"number","minimum":-20,"maximum":20}},"required":["steps"]}}),
        json!({"name":"tracking_set","description":"Select the shared Live2D input mode","inputSchema":{"type":"object","properties":{"mode":{"type":"string","enum":["Cursor","SystemInput","Pose","Demo","Manual"]}},"required":["mode"]}}),
        json!({"name":"parameter_set","description":"Set a Live2D parameter and switch to manual tracking","inputSchema":{"type":"object","properties":{"id":{"type":"string"},"value":{"type":"number"},"model_revision":{"type":"integer","minimum":0}},"required":["id","value"]}}),
        json!({"name":"expression_set","description":"Apply a Live2D expression preset","inputSchema":{"type":"object","properties":{"id":{"type":"string"},"model_revision":{"type":"integer","minimum":0}},"required":["id"]}}),
        json!({"name":"motion_set","description":"Select a motion for the active model","inputSchema":{"type":"object","properties":{"index":{"type":"integer","minimum":0},"model_revision":{"type":"integer","minimum":0}},"required":["index"]}}),
        json!({"name":"tracking_settings_set","description":"Update pose hold, mirror, eye compensation, smoothing and sensitivity settings","inputSchema":{"type":"object","properties":{"hold_pose":{"type":"boolean"},"mirror":{"type":"boolean"},"eye_compensation":{"type":"boolean"},"smoothing":{"type":"number"},"pose_fps_limit":{"type":"integer","minimum":5,"maximum":120},"head_sensitivity":{"type":"number"},"eye_sensitivity":{"type":"number"},"mouth_sensitivity":{"type":"number"}},"additionalProperties":false}}),
        json!({"name":"tracking_calibrate","description":"Calibrate the current live pose or reset calibration","inputSchema":{"type":"object","properties":{"reset":{"type":"boolean"}}}}),
        json!({"name":"parameter_undo","description":"Undo one parameter editing transaction","inputSchema":{"type":"object","properties":{}}}),
        json!({"name":"parameter_redo","description":"Redo one parameter editing transaction","inputSchema":{"type":"object","properties":{}}}),
        json!({"name":"pose_submit","description":"Submit OpenPose BODY_25/Face70 JSON or normalized Live2D parameters while in Pose mode","inputSchema":{"type":"object","properties":{"openpose":{"type":"object"},"parameters":{"type":"object","additionalProperties":{"type":"number"}},"model_revision":{"type":"integer","minimum":0}},"oneOf":[{"required":["openpose"]},{"required":["parameters"]}]}}),
    ];
    list.extend(crate::skeleton2d::tool_schemas());
    list.extend(crate::scene3d::tool_schemas());
    list.extend(crate::channels::tool_schemas());
    Value::Array(list)
}

pub fn dispatch(controller: &AppController, name: &str, args: Value) -> Result<Value, String> {
    fn string<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
        args[key]
            .as_str()
            .ok_or_else(|| format!("Missing string: {key}"))
    }
    if let Some(res) = crate::skeleton2d::dispatch(controller, name, &args) {
        return res;
    }
    if let Some(res) = crate::scene3d::dispatch(controller, name, &args) {
        return res;
    }
    if let Some(res) = crate::channels::dispatch(controller, name, &args) {
        return res;
    }
    let revision = match args.get("model_revision") {
        Some(value) => Some(value.as_u64().ok_or("Invalid model_revision")?),
        None => Some(controller.model_revision()),
    };
    match name {
        "scene_get" => {
            let (scene, evaluated, revision, active) =
                controller.operation_snapshot().ok_or("Scene unavailable")?;
            Ok(
                json!({"scene":scene,"evaluated_live2d":evaluated,"pose_active":active,"model_revision":revision}),
            )
        }
        "scene_dimension_set" => {
            let dimension: RenderDimension =
                serde_json::from_value(args["dimension"].clone()).map_err(|e| e.to_string())?;
            controller.set_dimension(dimension);
            Ok(json!({"dimension":dimension}))
        }
        "display_mode_set" => {
            let mode: DisplayMode =
                serde_json::from_value(args["mode"].clone()).map_err(|e| e.to_string())?;
            controller.set_display_mode(mode);
            Ok(json!({"mode":mode}))
        }
        "camera_zoom" => {
            let steps = args["steps"].as_f64().ok_or("Missing numeric steps")?;
            if !steps.is_finite() || !(-20.0..=20.0).contains(&steps) {
                return Err("Steps must be between -20 and 20".into());
            }
            let value = controller.nudge_zoom(steps as f32);
            Ok(json!({"value":value}))
        }
        "tracking_set" => {
            let mode: Live2DTrackingMode =
                serde_json::from_value(args["mode"].clone()).map_err(|e| e.to_string())?;
            controller.set_live2d_tracking_mode(mode);
            Ok(json!({"mode":mode}))
        }
        "parameter_set" => {
            let id = string(&args, "id")?;
            let def = param_def(id).ok_or_else(|| format!("Unknown parameter: {id}"))?;
            let value = args["value"].as_f64().ok_or("Missing numeric value")? as f32;
            if !value.is_finite() || def.read_only_physics {
                return Err("Invalid or read-only parameter".into());
            }
            if !controller.set_parameter_for_revision(revision, id, value) {
                return Err("Stale model revision or invalid parameter".into());
            }
            Ok(json!({"id":id,"value":controller.get_live2d_param(id)}))
        }
        "expression_set" => {
            let id = string(&args, "id")?;
            if !EXPRESSION_PRESETS.iter().any(|p| p.id == id) {
                return Err(format!("Unknown expression: {id}"));
            }
            if !controller.apply_expression_for_revision(revision, id) {
                return Err("Stale model revision or invalid expression".into());
            }
            Ok(json!({"expression":id}))
        }
        "motion_set" => {
            let index = args["index"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("Invalid motion index")?;
            if !controller.select_motion_for_revision(revision, index) {
                return Err("Stale model revision or invalid motion".into());
            }
            Ok(json!({"index":index}))
        }
        "tracking_settings_set" => {
            let mut settings =
                serde_json::to_value(controller.tracking_settings()).map_err(|e| e.to_string())?;
            let patch = args.as_object().ok_or("Expected settings object")?;
            for (key, value) in patch {
                let target = settings
                    .get_mut(key)
                    .ok_or_else(|| format!("Unknown tracking setting: {key}"))?;
                *target = value.clone();
            }
            controller.set_tracking_settings(
                serde_json::from_value(settings).map_err(|e| e.to_string())?,
            );
            Ok(json!(controller.tracking_settings()))
        }
        "tracking_calibrate" => {
            if args["reset"].as_bool().unwrap_or(false) {
                controller.reset_pose_calibration();
            } else {
                controller.calibrate_pose()?;
            }
            Ok(json!({"ok":true}))
        }
        "parameter_undo" => Ok(json!({"changed":controller.undo_parameter_edit()})),
        "parameter_redo" => Ok(json!({"changed":controller.redo_parameter_edit()})),
        "pose_submit" => {
            let params = match (args.get("openpose"), args.get("parameters")) {
                (Some(frame), None) => serde_json::from_value::<OpenPoseFrame>(frame.clone())
                    .map_err(|e| e.to_string())?
                    .parameters(),
                (None, Some(params)) => {
                    serde_json::from_value(params.clone()).map_err(|e| e.to_string())?
                }
                _ => return Err("Provide exactly one of openpose or parameters".into()),
            };
            let count = params.len();
            controller.submit_pose_for_revision(revision, params)?;
            Ok(json!({"channels":count}))
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tools_operate_on_the_same_controller_and_reject_invalid_input() {
        let controller = AppController::new();
        use avatar_pipeline::PipelineTopic::*;
        let mut subscriber =
            controller.subscribe_events(&[Scene, Parameters, Tracking, PoseActivity]);
        assert!(
            dispatch(
                &controller,
                "pose_submit",
                json!({"parameters":{"ParamAngleZ":10}})
            )
            .is_err()
        );
        dispatch(&controller, "tracking_set", json!({"mode":"Pose"})).unwrap();
        dispatch(
            &controller,
            "pose_submit",
            json!({"parameters":{"ParamAngleZ":10}}),
        )
        .unwrap();
        assert!(controller.pose_active());
        assert!(dispatch(&controller, "parameter_set", json!({"id":"bad","value":1})).is_err());
        dispatch(
            &controller,
            "parameter_set",
            json!({"id":"ParamAngleZ","value":16}),
        )
        .unwrap();
        assert_eq!(controller.get_live2d_param("ParamAngleZ"), 16.0);
        assert_eq!(controller.tracking_mode(), Live2DTrackingMode::Manual);
        assert!(!controller.pose_active());
        dispatch(
            &controller,
            "scene_dimension_set",
            json!({"dimension":"Mode3D"}),
        )
        .unwrap();
        assert_eq!(
            controller.session_scene().dimension,
            RenderDimension::Mode3D
        );
        assert_eq!(
            subscriber.try_take(),
            [Scene, Parameters, Tracking, PoseActivity]
                .into_iter()
                .collect()
        );
        let revision = controller.model_revision();
        controller.unload_live2d_rig();
        assert!(
            dispatch(
                &controller,
                "parameter_set",
                json!({"id":"ParamAngleX","value":10,"model_revision":revision})
            )
            .is_err()
        );
        assert!(
            dispatch(
                &controller,
                "expression_set",
                json!({"id":"default","model_revision":revision})
            )
            .is_err()
        );
        dispatch(
            &controller,
            "tracking_settings_set",
            json!({"mirror":true,"pose_fps_limit":30}),
        )
        .unwrap();
        assert!(controller.tracking_settings().mirror);
        assert_eq!(
            controller
                .session_scene()
                .live2d
                .tracking_settings
                .pose_fps_limit,
            30
        );
    }
}
