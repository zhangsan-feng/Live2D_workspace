//! Typed 3D motion commands and lightweight timeline snapshots.
use super::AppController;
use crate::PipelineTopic;
use avatar_animation::motion3d;
use avatar_core::{RenderDimension, scene3d::Scene3D};
use std::{path::Path, sync::Arc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineSnapshot3D {
    pub name: Option<String>,
    pub target: Option<String>,
    pub frame: u32,
    pub end: u32,
    pub playing: bool,
    pub looping: bool,
    pub matched_tracks: usize,
    pub total_tracks: usize,
    pub morph_tracks: usize,
    pub blend_name: Option<String>,
    pub blend_percent: u32,
    pub selected_bone: Option<String>,
    pub selected_key: bool,
    pub previous_key: Option<u32>,
    pub next_key: Option<u32>,
}
impl Default for TimelineSnapshot3D {
    fn default() -> Self {
        Self {
            name: None,
            target: None,
            frame: 0,
            end: 0,
            playing: false,
            looping: true,
            matched_tracks: 0,
            total_tracks: 0,
            morph_tracks: 0,
            blend_name: None,
            blend_percent: 0,
            selected_bone: None,
            selected_key: false,
            previous_key: None,
            next_key: None,
        }
    }
}
pub(super) fn snapshot(scene: &Scene3D) -> TimelineSnapshot3D {
    let Some(m) = &scene.motion else {
        return Default::default();
    };
    let bone = scene.objects.get(m.target).and_then(|o| {
        o.selected_bone
            .and_then(|i| o.model.bones.get(i).map(|b| (i, b)))
    });
    let frame = m.playback.frame() as u32;
    let keys = bone
        .and_then(|(i, _)| m.tracks.iter().find(|(j, _)| *j == i))
        .and_then(|(_, name)| m.clip.tracks.get(name));
    TimelineSnapshot3D {
        name: Some(m.clip.name.clone()),
        target: scene.objects.get(m.target).map(|o| o.model.name.clone()),
        frame: m.playback.frame() as u32,
        end: m.playback.end(),
        playing: m.playback.playing(),
        looping: m.playback.looping(),
        matched_tracks: m.tracks.len(),
        total_tracks: m.clip.tracks.len(),
        morph_tracks: m.morph_tracks.len(),
        blend_name: m.blend.as_ref().map(|b| b.clip.name.clone()),
        blend_percent: m
            .blend
            .as_ref()
            .map_or(0, |b| (b.weight * 100.).round() as u32),
        selected_bone: bone.map(|(_, b)| b.name.clone()),
        selected_key: keys.is_some_and(|k| k.binary_search_by_key(&frame, |k| k.frame).is_ok()),
        previous_key: keys.and_then(|k| k.iter().rev().find(|k| k.frame < frame).map(|k| k.frame)),
        next_key: keys.and_then(|k| k.iter().find(|k| k.frame > frame).map(|k| k.frame)),
    }
}
impl AppController {
    pub fn timeline_3d(&self) -> TimelineSnapshot3D {
        self.scene
            .lock()
            .map(|s| snapshot(&s.scene3d))
            .unwrap_or_default()
    }
    pub fn import_vmd_3d(&self, path: &Path, target: usize) -> Result<TimelineSnapshot3D, String> {
        let model = {
            let s = self.scene.lock().map_err(|e| e.to_string())?;
            Arc::clone(
                &s.scene3d
                    .objects
                    .get(target)
                    .ok_or("Select a model first")?
                    .model,
            )
        };
        let clip = avatar_asset::vmd::load(path)?;
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let target = s
            .scene3d
            .objects
            .iter()
            .position(|o| Arc::ptr_eq(&o.model, &model))
            .ok_or("Target model removed during import")?;
        let binding = motion3d::bind(&s.scene3d, target, clip)?;
        motion3d::clear(&mut s.scene3d);
        s.scene3d.motion = Some(binding);
        motion3d::evaluate(&mut s.scene3d);
        let result = snapshot(&s.scene3d);
        drop(s);
        self.publish_events(&[PipelineTopic::Timeline3D]);
        self.wake_gpu();
        Ok(result)
    }
    pub(super) fn edit_timeline_3d(
        &self,
        edit: impl FnOnce(&mut Scene3D) -> bool,
    ) -> Result<TimelineSnapshot3D, String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        if s.scene3d.motion.is_none() {
            return Err("Import a VMD motion first".into());
        }
        let changed = edit(&mut s.scene3d);
        if changed {
            motion3d::evaluate(&mut s.scene3d);
        }
        let result = snapshot(&s.scene3d);
        drop(s);
        if changed {
            self.publish_events(&[PipelineTopic::Timeline3D]);
            self.wake_gpu();
        }
        Ok(result)
    }
    pub fn seek_timeline_3d(&self, frame: u32) -> Result<TimelineSnapshot3D, String> {
        self.edit_timeline_3d(|s| {
            let p = &mut s.motion.as_mut().unwrap().playback;
            let next = frame.min(p.end());
            if p.frame() == next as f64 {
                return false;
            }
            p.seek(next);
            true
        })
    }
    pub fn set_timeline_playing_3d(&self, on: bool) -> Result<TimelineSnapshot3D, String> {
        if on {
            let s = self.scene.lock().map_err(|e| e.to_string())?;
            let active_3d = s.dimension == RenderDimension::Mode3D
                || (s.live2d.input_owner == avatar_core::Live2DInputOwner::DesktopPet
                    && s.pet_output_source.resolved_dimension(s.dimension)
                        == RenderDimension::Mode3D)
                || (s.obs_channel.active
                    && s.obs_channel.source.resolved_dimension(s.dimension)
                        == RenderDimension::Mode3D);
            if !active_3d {
                return Err(
                    "Switch to 3D workspace or enable a 3D Pet/OBS output channel to play".into(),
                );
            }
        }
        self.edit_timeline_3d(|s| {
            let p = &mut s.motion.as_mut().unwrap().playback;
            let old = p.playing();
            p.set_playing(on);
            old != p.playing()
        })
    }
    pub fn set_timeline_looping_3d(&self, on: bool) -> Result<TimelineSnapshot3D, String> {
        self.edit_timeline_3d(|s| {
            let p = &mut s.motion.as_mut().unwrap().playback;
            if p.looping() == on {
                return false;
            }
            p.set_looping(on);
            true
        })
    }
    pub fn clear_timeline_3d(&self) -> Result<TimelineSnapshot3D, String> {
        self.edit_timeline_3d(motion3d::clear)
    }
}
