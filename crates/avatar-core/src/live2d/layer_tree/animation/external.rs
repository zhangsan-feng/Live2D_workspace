//! Atomic node-animation authoring commands.
use super::core::*;
use crate::live2d::{layer_tree::LayerNode, motion::MotionKeyframe};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeAnimationEdit {
    Replace(Option<NodeAnimation>),
    SetOptions {
        enabled: bool,
        duration: f32,
        looping: bool,
        weight: f32,
    },
    SetKey {
        target: AnimationTarget,
        key: MotionKeyframe,
    },
    RemoveKey {
        target: AnimationTarget,
        time: f32,
    },
    RemoveTrack {
        target: AnimationTarget,
    },
}

pub fn edit_node_animation(node: &mut LayerNode, edit: NodeAnimationEdit) -> Result<bool, String> {
    let current = node.capabilities.animation.clone();
    let mut next = current.clone().unwrap_or_default();
    let replacement = match edit {
        NodeAnimationEdit::Replace(value) => value,
        NodeAnimationEdit::SetOptions {
            enabled,
            duration,
            looping,
            weight,
        } => {
            next.enabled = enabled;
            next.duration = duration;
            next.looping = looping;
            next.weight = weight;
            Some(next)
        }
        NodeAnimationEdit::SetKey { target, key } => {
            if !key_valid(&key, next.duration) {
                return Err("Invalid animation key".into());
            }
            if let Some(track) = next.tracks.iter_mut().find(|t| t.target == target) {
                track.set_key(key);
            } else {
                let mut track = AnimationTrack {
                    target,
                    keys: Vec::new(),
                };
                track.set_key(key);
                next.tracks.push(track);
            }
            Some(next)
        }
        NodeAnimationEdit::RemoveKey { target, time } => {
            if let Some(track) = next.tracks.iter_mut().find(|t| t.target == target) {
                track.keys.retain(|k| (k.t - time).abs() >= 0.0001);
            }
            next.tracks.retain(|t| !t.keys.is_empty());
            Some(next)
        }
        NodeAnimationEdit::RemoveTrack { target } => {
            next.tracks.retain(|t| t.target != target);
            Some(next)
        }
    };
    if let Some(a) = &replacement {
        if !a.valid() {
            return Err("Invalid node animation: check duration, values and track limits".into());
        }
        for track in &a.tracks {
            match track.target {
                AnimationTarget::Frame
                    if !node.is_group()
                        || node.children.is_empty()
                        || track
                            .keys
                            .iter()
                            .any(|k| k.v as usize >= node.children.len()) =>
                {
                    return Err("Frame tracks require a group and a valid child index".into());
                }
                AnimationTarget::VertexX(i) | AnimationTarget::VertexY(i)
                | AnimationTarget::BindVertexX(i) | AnimationTarget::BindVertexY(i)
                    if node.is_group()
                        || node
                            .capabilities
                            .mesh
                            .as_ref()
                            .is_none_or(|m| i as usize >= m.vertex_count) =>
                {
                    return Err("Vertex tracks require a valid leaf mesh vertex".into());
                }
                _ => {}
            }
        }
    }
    if replacement == current {
        return Ok(false);
    }
    node.capabilities.animation = replacement;
    Ok(true)
}
