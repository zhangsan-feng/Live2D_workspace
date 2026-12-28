//! MCP tools for unified 2D/3D output channels (Desktop Pet and OBS Broadcast).

use avatar_core::{ChannelOutputSource, ObsBackdropMode};
use avatar_pipeline::AppController;
use serde_json::{Value, json};

pub fn tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "output_channels_get",
            "description": "Read the workspace dimension and live status of both Desktop Pet and OBS output channels (2D & 3D)",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "pet_channel_set",
            "description": "Control the universal transparent Desktop Pet channel (start/stop and switch between FollowWorkspace, Live2D, and Scene3DAs2D)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "active": {"type": "boolean"},
                    "source": {"type": "string", "enum": ["FollowWorkspace", "Live2D", "Scene3DAs2D"]}
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "obs_channel_set",
            "description": "Control the dedicated OBS broadcast output channel (start/stop, 2D/3D source, Transparent/ChromaGreen backdrop, and resolution)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "active": {"type": "boolean"},
                    "source": {"type": "string", "enum": ["FollowWorkspace", "Live2D", "Scene3DAs2D"]},
                    "backdrop": {"type": "string", "enum": ["Transparent", "ChromaGreen"]},
                    "width": {"type": "integer", "minimum": 320, "maximum": 3840},
                    "height": {"type": "integer", "minimum": 240, "maximum": 2160}
                },
                "additionalProperties": false
            }
        }),
    ]
}

fn channel_snapshot(controller: &AppController) -> Value {
    let scene = controller.session_scene();
    let (pet_has, pet_ready, pet_dim) = controller.pet_content_status();
    let obs = controller.obs_channel();
    let (obs_has, obs_ready, obs_dim) = controller.obs_content_status();
    json!({
        "workspace_dimension": scene.dimension,
        "pet": {
            "active": controller.desktop_pet_active(),
            "source": controller.pet_output_source(),
            "effective_dimension": pet_dim,
            "has_content": pet_has,
            "ready": pet_ready,
        },
        "obs": {
            "active": obs.active,
            "source": obs.source,
            "effective_dimension": obs_dim,
            "backdrop": obs.backdrop,
            "width": obs.width,
            "height": obs.height,
            "has_content": obs_has,
            "ready": obs_ready,
            "window_title": "Live2D Studio - OBS Output",
        }
    })
}

pub fn dispatch(
    controller: &AppController,
    name: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    match name {
        "output_channels_get" => Some(Ok(channel_snapshot(controller))),
        "pet_channel_set" => Some((|| {
            if let Some(src_val) = args.get("source") {
                let source: ChannelOutputSource =
                    serde_json::from_value(src_val.clone()).map_err(|e| e.to_string())?;
                controller.set_pet_output_source(source);
            }
            if let Some(active_val) = args.get("active") {
                let active = active_val
                    .as_bool()
                    .ok_or("active must be a boolean")?;
                controller.set_desktop_pet_active(active);
            }
            Ok(channel_snapshot(controller))
        })()),
        "obs_channel_set" => Some((|| {
            let mut next = controller.obs_channel();
            if let Some(active_val) = args.get("active") {
                next.active = active_val.as_bool().ok_or("active must be a boolean")?;
            }
            if let Some(src_val) = args.get("source") {
                next.source =
                    serde_json::from_value(src_val.clone()).map_err(|e| e.to_string())?;
            }
            if let Some(bg_val) = args.get("backdrop") {
                next.backdrop =
                    serde_json::from_value::<ObsBackdropMode>(bg_val.clone())
                        .map_err(|e| e.to_string())?;
            }
            if let Some(w_val) = args.get("width") {
                let w = w_val.as_u64().ok_or("width must be a positive integer")?;
                next.width = u32::try_from(w).map_err(|_| "width out of range")?;
            }
            if let Some(h_val) = args.get("height") {
                let h = h_val.as_u64().ok_or("height must be a positive integer")?;
                next.height = u32::try_from(h).map_err(|_| "height out of range")?;
            }
            controller.update_obs_channel(next);
            Ok(channel_snapshot(controller))
        })()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_pipeline::PipelineTopic;

    #[test]
    fn mcp_channels_control_both_2d_and_3d_for_pet_and_obs() {
        let controller = AppController::new();
        let mut events =
            controller.subscribe_events(&[PipelineTopic::InputOwner, PipelineTopic::ObsOutput]);

        let pet = dispatch(
            &controller,
            "pet_channel_set",
            &json!({"active": true, "source": "Scene3DAs2D"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(pet["pet"]["active"], json!(true));
        assert_eq!(pet["pet"]["effective_dimension"], json!("Mode3D"));

        let obs = dispatch(
            &controller,
            "obs_channel_set",
            &json!({
                "active": true,
                "source": "Live2D",
                "backdrop": "ChromaGreen",
                "width": 1920,
                "height": 1080
            }),
        )
        .unwrap()
        .unwrap();
        assert_eq!(obs["obs"]["active"], json!(true));
        assert_eq!(obs["obs"]["effective_dimension"], json!("Mode2D"));
        assert_eq!(obs["obs"]["backdrop"], json!("ChromaGreen"));
        assert_eq!(obs["obs"]["width"], json!(1920));
        assert_eq!(obs["obs"]["height"], json!(1080));

        assert_eq!(
            events.try_take(),
            [PipelineTopic::InputOwner, PipelineTopic::ObsOutput]
                .into_iter()
                .collect()
        );
    }
}
