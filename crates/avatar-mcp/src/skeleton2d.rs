//! MCP tool definitions and dispatcher for shared 2D skeleton operations.
use avatar_core::live2d::skeleton2d::{BoneAnchor, BoneSpringParams, CircleCollider, IkTarget};
use avatar_pipeline::{AppController, SkeletonEdit, SkeletonEditorSnapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "skeleton2d_get",
            "description": "Read the active Live2D character's shared 2D skeleton tree, IK targets, colliders, and bound layer summary",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_weights": {"type": "boolean", "description": "Include full 16x16 UV weight grids per bound layer (default false)"}
                }
            }
        }),
        json!({
            "name": "skeleton2d_generate_template",
            "description": "Generate and install an anchor-derived default 2D shared skeleton with automatic layer bindings for the loaded character",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "model_revision": {"type": "integer", "minimum": 0},
                    "tree_revision": {"type": "integer", "minimum": 0}
                }
            }
        }),
        json!({
            "name": "skeleton2d_edit",
            "description": "Apply a validated shared 2D skeleton edit (bones, anchors, spring physics, IK, colliders, single/batch layer binding, auto-weights)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "add_bone", "remove_leaf", "reparent", "rename", "endpoints",
                            "rotate", "limits", "dynamics", "set_anchor", "set_spring",
                            "set_driver", "set_suppress_physics3", "bind", "unbind", "auto_weight",
                            "batch_bind", "batch_unbind", "set_ik", "remove_ik",
                            "add_collider", "set_collider", "remove_collider"
                        ]
                    },
                    "model_revision": {"type": "integer", "minimum": 0},
                    "tree_revision": {"type": "integer", "minimum": 0}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "skeleton2d_save",
            "description": "Persist the current shared 2D skeleton to the user sidecar (data/bones2d/*.json) or export a portable skeleton2d.json into the model package",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {"type": "string", "enum": ["sidecar", "package"], "default": "sidecar"},
                    "model_revision": {"type": "integer", "minimum": 0}
                }
            }
        }),
    ]
}

fn opt_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        Some(v) if !v.is_null() => Ok(Some(v.as_u64().ok_or_else(|| format!("Invalid {key}"))?)),
        _ => Ok(None),
    }
}

fn req_usize(args: &Value, key: &str) -> Result<usize, String> {
    args.get(key)
        .and_then(|v| v.as_u64())
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("Missing or invalid integer: {key}"))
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

fn req_f32(args: &Value, key: &str) -> Result<f32, String> {
    let v = args
        .get(key)
        .and_then(|v| v.as_f64())
        .ok_or_else(|| format!("Missing number: {key}"))? as f32;
    if !v.is_finite() {
        return Err(format!("Non-finite number: {key}"));
    }
    Ok(v)
}

fn opt_f32(args: &Value, key: &str, default: f32) -> Result<f32, String> {
    match args.get(key) {
        Some(v) if !v.is_null() => {
            let n = v.as_f64().ok_or_else(|| format!("Invalid number: {key}"))? as f32;
            if !n.is_finite() {
                return Err(format!("Non-finite number: {key}"));
            }
            Ok(n)
        }
        _ => Ok(default),
    }
}

fn req_point(args: &Value, key: &str) -> Result<[f32; 2], String> {
    let arr = args
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("Missing 2D point array: {key}"))?;
    if arr.len() != 2 {
        return Err(format!("Expected 2-element point for {key}"));
    }
    let x = arr[0].as_f64().ok_or_else(|| format!("Invalid {key}[0]"))? as f32;
    let y = arr[1].as_f64().ok_or_else(|| format!("Invalid {key}[1]"))? as f32;
    if !x.is_finite() || !y.is_finite() {
        return Err(format!("Non-finite point: {key}"));
    }
    Ok([x, y])
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Missing string: {key}"))
}

fn parse_anchor(s: &str) -> Result<BoneAnchor, String> {
    match s {
        "None" | "none" => Ok(BoneAnchor::None),
        "Head" | "head" => Ok(BoneAnchor::Head),
        "Neck" | "neck" => Ok(BoneAnchor::Neck),
        "Body" | "body" => Ok(BoneAnchor::Body),
        _ => Err(format!("Unknown anchor: {s}")),
    }
}

fn resolve_target_layers(
    snap: &SkeletonEditorSnapshot,
    args: &Value,
) -> Result<Vec<(String, [f32; 4])>, String> {
    if let Some(arr) = args.get("layers").and_then(|v| v.as_array()) {
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            let id = item.as_str().ok_or("Each entry in layers must be a string")?;
            let bounds = snap
                .layers
                .iter()
                .find(|l| l.id == id)
                .map(|l| l.bounds)
                .ok_or_else(|| format!("Unknown layer: {id}"))?;
            out.push((id.to_owned(), bounds));
        }
        return Ok(out);
    }
    if let Some(group) = args.get("group").and_then(|v| v.as_str()) {
        let out: Vec<_> = snap
            .layers
            .iter()
            .filter(|l| group == "all" || l.group == group)
            .map(|l| (l.id.clone(), l.bounds))
            .collect();
        if out.is_empty() {
            return Err(format!("No layers in group: {group}"));
        }
        return Ok(out);
    }
    Err("Provide either layers array or group name".into())
}

fn build_edit(snap: &SkeletonEditorSnapshot, args: &Value) -> Result<SkeletonEdit, String> {
    let action = req_str(args, "action")?;
    match action {
        "add_bone" => Ok(SkeletonEdit::AddBone {
            parent: opt_usize(args, "parent")?,
            head: req_point(args, "head")?,
            tail: req_point(args, "tail")?,
        }),
        "remove_leaf" => Ok(SkeletonEdit::RemoveLeaf(req_usize(args, "bone")?)),
        "reparent" => Ok(SkeletonEdit::Reparent {
            bone: req_usize(args, "bone")?,
            parent: opt_usize(args, "parent")?,
        }),
        "rename" => Ok(SkeletonEdit::Rename {
            bone: req_usize(args, "bone")?,
            name: req_str(args, "name")?.to_owned(),
        }),
        "endpoints" => Ok(SkeletonEdit::Endpoints {
            bone: req_usize(args, "bone")?,
            head: req_point(args, "head")?,
            tail: req_point(args, "tail")?,
        }),
        "rotate" => Ok(SkeletonEdit::Rotate {
            bone: req_usize(args, "bone")?,
            angle: req_f32(args, "angle")?,
        }),
        "limits" => Ok(SkeletonEdit::Limits {
            bone: req_usize(args, "bone")?,
            min: req_f32(args, "min")?,
            max: req_f32(args, "max")?,
        }),
        "dynamics" => {
            let bone = req_usize(args, "bone")?;
            let current_radius = snap.rig.bones.get(bone).map_or(4.0, |b| b.radius);
            let enabled = args
                .get("enabled")
                .and_then(|v| v.as_bool())
                .ok_or("Missing boolean: enabled")?;
            let radius = opt_f32(args, "radius", current_radius)?;
            Ok(SkeletonEdit::Dynamics {
                bone,
                enabled,
                radius,
            })
        }
        "set_anchor" => Ok(SkeletonEdit::SetAnchor {
            bone: req_usize(args, "bone")?,
            anchor: parse_anchor(req_str(args, "anchor")?)?,
        }),
        "set_spring" => {
            let bone = req_usize(args, "bone")?;
            let base = snap
                .rig
                .bones
                .get(bone)
                .map(|b| b.spring)
                .unwrap_or_default();
            Ok(SkeletonEdit::SetSpring {
                bone,
                spring: BoneSpringParams {
                    stiffness: opt_f32(args, "stiffness", base.stiffness)?,
                    damping: opt_f32(args, "damping", base.damping)?,
                    wind: opt_f32(args, "wind", base.wind)?,
                    gravity: opt_f32(args, "gravity", base.gravity)?,
                    inertia: opt_f32(args, "inertia", base.inertia)?,
                    coupling: opt_f32(args, "coupling", base.coupling)?,
                    stretch: opt_f32(args, "stretch", base.stretch)?,
                    stretch_stiffness: opt_f32(args, "stretch_stiffness", base.stretch_stiffness)?,
                    stretch_damping: opt_f32(args, "stretch_damping", base.stretch_damping)?,
                    jelly_radius: opt_f32(args, "jelly_radius", base.jelly_radius)?,
                },
            })
        }
        "set_driver" => {
            let bone = req_usize(args, "bone")?;
            let driver = match args.get("param").and_then(|v| v.as_str()) {
                Some(param) if !param.is_empty() => {
                    let pos = req_f32(args, "positive_rad")?;
                    let neg = opt_f32(args, "negative_rad", -pos)?;
                    Some(avatar_core::live2d::skeleton2d::BoneParamDriver::new(
                        param, pos, neg,
                    ))
                }
                _ => None,
            };
            Ok(SkeletonEdit::SetDriver { bone, driver })
        }
        "set_suppress_physics3" => Ok(SkeletonEdit::SetSuppressPhysics3(
            args.get("enabled")
                .and_then(|v| v.as_bool())
                .ok_or("Missing boolean: enabled")?,
        )),
        "bind" => Ok(SkeletonEdit::Bind {
            layer: req_str(args, "layer")?.to_owned(),
            bone: req_usize(args, "bone")?,
        }),
        "unbind" => Ok(SkeletonEdit::Unbind {
            layer: req_str(args, "layer")?.to_owned(),
        }),
        "auto_weight" => {
            let layer = req_str(args, "layer")?;
            let bounds = snap
                .layers
                .iter()
                .find(|l| l.id == layer)
                .map(|l| l.bounds)
                .ok_or_else(|| format!("Unknown layer: {layer}"))?;
            let bones = match args.get("bones") {
                Some(Value::Array(arr)) => arr
                    .iter()
                    .map(|v| {
                        v.as_u64()
                            .and_then(|n| usize::try_from(n).ok())
                            .ok_or_else(|| "Invalid bone index in bones".to_owned())
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                None | Some(Value::Null) => Vec::new(),
                _ => return Err("bones must be an array of bone indices".into()),
            };
            Ok(SkeletonEdit::AutoWeight {
                layer: layer.to_owned(),
                bounds,
                bones,
            })
        }
        "batch_bind" => Ok(SkeletonEdit::BatchBind {
            layers: resolve_target_layers(snap, args)?,
            bone: req_usize(args, "bone")?,
            auto_weight: args
                .get("auto_weight")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            include_descendants: args
                .get("include_descendants")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
        }),
        "batch_unbind" => {
            let layers = resolve_target_layers(snap, args)?
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            Ok(SkeletonEdit::BatchUnbind { layers })
        }
        "set_ik" => Ok(SkeletonEdit::SetIk(IkTarget {
            effector: req_usize(args, "effector")?,
            target: req_point(args, "target")?,
            chain_len: req_usize(args, "chain_len")?,
        })),
        "remove_ik" => Ok(SkeletonEdit::RemoveIk(req_usize(args, "effector")?)),
        "add_collider" => Ok(SkeletonEdit::AddCollider(CircleCollider {
            bone: opt_usize(args, "bone")?,
            center: req_point(args, "center")?,
            radius: req_f32(args, "radius")?,
        })),
        "set_collider" => Ok(SkeletonEdit::SetCollider {
            index: req_usize(args, "index")?,
            collider: CircleCollider {
                bone: opt_usize(args, "bone")?,
                center: req_point(args, "center")?,
                radius: req_f32(args, "radius")?,
            },
        }),
        "remove_collider" => Ok(SkeletonEdit::RemoveCollider(req_usize(args, "index")?)),
        _ => Err(format!("Unknown skeleton2d action: {action}")),
    }
}

pub fn dispatch(
    controller: &AppController,
    name: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    match name {
        "skeleton2d_get" => {
            let snap = controller.skeleton_editor_snapshot();
            let include_weights = args
                .get("include_weights")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut groups: BTreeMap<&str, usize> = BTreeMap::new();
            for l in &snap.layers {
                *groups.entry(l.group.as_str()).or_default() += 1;
            }
            let bones: Vec<Value> = snap
                .rig
                .bones
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    json!({
                        "index": i,
                        "name": b.name,
                        "parent": b.parent,
                        "head": b.head,
                        "tail": b.tail,
                        "rotation": b.rotation,
                        "min_angle": b.min_angle,
                        "max_angle": b.max_angle,
                        "dynamic": b.dynamic,
                        "radius": b.radius,
                        "anchor": b.anchor,
                        "effective_anchor": snap.rig.effective_anchor(i),
                        "spring": b.spring,
                        "driver": b.driver,
                    })
                })
                .collect();
            let bound_layers: Vec<&String> = snap.rig.layers.keys().collect();
            let mut resp = json!({
                "model_revision": snap.revision,
                "tree_revision": snap.tree_revision,
                "canvas": snap.canvas,
                "suppress_overlapping_physics3": snap.rig.suppress_overlapping_physics3,
                "bones": bones,
                "ik": snap.rig.ik,
                "colliders": snap.rig.colliders,
                "bound_layers": bound_layers,
                "layer_count": snap.layers.len(),
                "groups": groups,
            });
            if include_weights {
                resp["weights"] = serde_json::to_value(&snap.rig.layers).unwrap_or(Value::Null);
            }
            Some(Ok(resp))
        }
        "skeleton2d_generate_template" => {
            let result = (|| {
                let snap = controller.skeleton_editor_snapshot();
                let rev = opt_u64(args, "model_revision")?.unwrap_or(snap.revision);
                let tree = opt_u64(args, "tree_revision")?.unwrap_or(snap.tree_revision);
                let changed = controller.generate_default_skeleton2d(rev, tree)?;
                let after = controller.skeleton_editor_snapshot();
                Ok(json!({
                    "changed": changed,
                    "model_revision": after.revision,
                    "tree_revision": after.tree_revision,
                    "bone_count": after.rig.bones.len(),
                    "bound_layer_count": after.rig.layers.len(),
                }))
            })();
            Some(result)
        }
        "skeleton2d_edit" => {
            let result = (|| {
                let snap = controller.skeleton_editor_snapshot();
                let rev = opt_u64(args, "model_revision")?.unwrap_or(snap.revision);
                let tree = opt_u64(args, "tree_revision")?.unwrap_or(snap.tree_revision);
                let edit = build_edit(&snap, args)?;
                let changed = controller.edit_skeleton2d(rev, tree, edit)?;
                let after = controller.skeleton_editor_snapshot();
                Ok(json!({
                    "changed": changed,
                    "model_revision": after.revision,
                    "tree_revision": after.tree_revision,
                    "bone_count": after.rig.bones.len(),
                    "bound_layer_count": after.rig.layers.len(),
                }))
            })();
            Some(result)
        }
        "skeleton2d_save" => {
            let result = (|| {
                let snap = controller.skeleton_editor_snapshot();
                let rev = opt_u64(args, "model_revision")?.unwrap_or(snap.revision);
                let target = args
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or("sidecar");
                let path = match target {
                    "sidecar" => controller.save_bone_bindings(rev)?,
                    "package" => controller.export_skeleton_to_package(rev)?,
                    _ => return Err(format!("Unknown save target: {target}")),
                };
                Ok(json!({
                    "target": target,
                    "path": path.to_string_lossy(),
                }))
            })();
            Some(result)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_pipeline::PipelineTopic;

    #[test]
    fn mcp_skeleton2d_tools_read_snapshot_and_reject_invalid_requests() {
        let controller = AppController::new();
        let mut sub = controller.subscribe_events(&[PipelineTopic::Bones2D, PipelineTopic::Scene]);
        let snapshot = dispatch(&controller, "skeleton2d_get", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(snapshot["bones"].as_array().unwrap().len(), 0);
        assert_eq!(snapshot["suppress_overlapping_physics3"], json!(true));

        // Reject edit when no character is loaded without publishing events.
        assert!(
            dispatch(
                &controller,
                "skeleton2d_edit",
                &json!({"action":"add_bone","head":[0,0],"tail":[0,20]})
            )
            .unwrap()
            .is_err()
        );
        assert!(
            dispatch(&controller, "skeleton2d_edit", &json!({"action":"unknown"}))
                .unwrap()
                .is_err()
        );
        assert!(
            dispatch(
                &controller,
                "skeleton2d_save",
                &json!({"target":"invalid_target"})
            )
            .unwrap()
            .is_err()
        );
        assert!(sub.try_take().is_empty());
    }
}
