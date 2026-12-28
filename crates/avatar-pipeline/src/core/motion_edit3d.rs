//! Unified 3D action editing, blend, morph and IK commands.
use super::{AppController, TimelineSnapshot3D, motion3d::snapshot};
use crate::PipelineTopic;
use avatar_animation::motion3d;
pub use avatar_animation::motion3d::BuiltinAction3D;
use avatar_core::{motion3d::MotionClip3D, rig3d::MorphEffect3D, scene3d::Vec3};
use std::{path::Path, sync::Arc};
#[derive(Debug, Clone)]
pub struct MorphInfo3D {
    pub index: usize,
    pub name: String,
    pub manual: Option<f32>,
}
#[derive(Debug, Clone)]
pub struct IkInfo3D {
    pub index: usize,
    pub name: String,
    pub translation: Vec3,
}
impl AppController {
    pub fn export_vmd_3d(&self, path: &Path) -> Result<(), String> {
        let clip = {
            let s = self.scene.lock().map_err(|e| e.to_string())?;
            let m = s.scene3d.motion.as_ref().ok_or("Create action first")?;
            if m.blend.is_some() {
                return Err("Remove blend before exporting the primary clip".into());
            }
            Arc::clone(&m.clip)
        };
        if clip.tracks.is_empty() && clip.morph_tracks.is_empty() && clip.ik_tracks.is_empty() {
            return Err("Add keys before exporting".into());
        }
        let bytes = avatar_export::external::encode_vmd(&clip)?;
        std::fs::write(path, bytes).map_err(|e| e.to_string())
    }
    pub fn new_action_3d(&self, target: usize) -> Result<TimelineSnapshot3D, String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        if s.scene3d
            .objects
            .get(target)
            .is_none_or(|o| o.model.bones.is_empty())
        {
            return Err("Select a skeletal model".into());
        }
        let clip = MotionClip3D {
            name: "新建动作".into(),
            tracks: Default::default(),
            morph_tracks: Default::default(),
            ik_tracks: Default::default(),
            end_frame: 120,
        };
        let binding = motion3d::bind(&s.scene3d, target, clip)?;
        motion3d::clear(&mut s.scene3d);
        s.scene3d.motion = Some(binding);
        motion3d::evaluate(&mut s.scene3d);
        let r = snapshot(&s.scene3d);
        drop(s);
        self.publish_events(&[PipelineTopic::Timeline3D]);
        self.wake_gpu();
        Ok(r)
    }
    pub fn builtin_action_3d(
        &self,
        target: usize,
        kind: BuiltinAction3D,
    ) -> Result<TimelineSnapshot3D, String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let obj = s.scene3d.objects.get(target).ok_or("Select a model")?;
        let clip = motion3d::builtin_clip(obj, kind)?;
        let binding = motion3d::bind(&s.scene3d, target, clip)?;
        motion3d::clear(&mut s.scene3d);
        s.scene3d.motion = Some(binding);
        motion3d::evaluate(&mut s.scene3d);
        let r = snapshot(&s.scene3d);
        drop(s);
        self.publish_events(&[PipelineTopic::Timeline3D]);
        self.wake_gpu();
        Ok(r)
    }
    pub fn edit_morph_key_3d(
        &self,
        target: usize,
        index: usize,
        insert: bool,
    ) -> Result<TimelineSnapshot3D, String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let changed = motion3d::edit_morph_key(&mut s.scene3d, target, index, insert)?;
        if changed {
            motion3d::evaluate(&mut s.scene3d);
        }
        let r = snapshot(&s.scene3d);
        drop(s);
        if changed {
            self.publish_events(&[PipelineTopic::Timeline3D, PipelineTopic::Models3d]);
            self.wake_gpu();
        }
        Ok(r)
    }
    pub fn import_blend_vmd_3d(&self, path: &Path) -> Result<TimelineSnapshot3D, String> {
        let primary = {
            let s = self.scene.lock().map_err(|e| e.to_string())?;
            Arc::clone(
                &s.scene3d
                    .motion
                    .as_ref()
                    .ok_or("Import primary action first")?
                    .clip,
            )
        };
        let clip = avatar_asset::vmd::load(path)?;
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let m = s.scene3d.motion.as_ref().ok_or("Primary action removed")?;
        if !Arc::ptr_eq(&primary, &m.clip) {
            return Err("Primary action changed during import".into());
        }
        let blend = motion3d::bind_blend(&s.scene3d, m.target, clip)?;
        let m = s.scene3d.motion.as_mut().unwrap();
        m.playback
            .set_end(m.clip.end_frame.max(blend.clip.end_frame));
        m.blend = Some(blend);
        motion3d::evaluate(&mut s.scene3d);
        let r = snapshot(&s.scene3d);
        drop(s);
        self.publish_events(&[PipelineTopic::Timeline3D]);
        self.wake_gpu();
        Ok(r)
    }
    pub fn set_blend_3d(&self, percent: u32) -> Result<TimelineSnapshot3D, String> {
        if percent > 100 {
            return Err("Blend must be 0–100%".into());
        }
        self.edit_timeline_3d(|s| {
            let Some(b) = s.motion.as_mut().unwrap().blend.as_mut() else {
                return false;
            };
            let w = percent as f32 / 100.;
            let changed = b.weight != w;
            b.weight = w;
            changed
        })
    }
    pub fn clear_blend_3d(&self) -> Result<TimelineSnapshot3D, String> {
        self.edit_timeline_3d(|s| {
            let m = s.motion.as_mut().unwrap();
            if m.blend.take().is_none() {
                return false;
            }
            m.playback.set_end(m.clip.end_frame);
            true
        })
    }
    pub fn resize_action_3d(&self, delta: i32) -> Result<TimelineSnapshot3D, String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let m = s.scene3d.motion.as_mut().ok_or("Create action first")?;
        if m.blend.is_some() {
            return Err("Remove blend before resizing primary action".into());
        }
        let last = m
            .clip
            .tracks
            .values()
            .filter_map(|k| k.last().map(|k| k.frame))
            .chain(
                m.clip
                    .morph_tracks
                    .values()
                    .filter_map(|k| k.last().map(|k| k.frame)),
            )
            .chain(
                m.clip
                    .ik_tracks
                    .values()
                    .filter_map(|k| k.last().map(|k| k.frame)),
            )
            .max()
            .unwrap_or(0);
        let end = m
            .clip
            .end_frame
            .saturating_add_signed(delta)
            .max(last)
            .max(1);
        if end == m.clip.end_frame {
            return Ok(snapshot(&s.scene3d));
        }
        Arc::make_mut(&mut m.clip).end_frame = end;
        m.playback.set_end(end);
        motion3d::evaluate(&mut s.scene3d);
        let r = snapshot(&s.scene3d);
        drop(s);
        self.publish_events(&[PipelineTopic::Timeline3D]);
        self.wake_gpu();
        Ok(r)
    }
    pub fn edit_bone_key_3d(&self, insert: bool) -> Result<TimelineSnapshot3D, String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let changed = if insert {
            motion3d::insert_key(&mut s.scene3d)?
        } else {
            motion3d::delete_key(&mut s.scene3d)?
        };
        if changed {
            motion3d::evaluate(&mut s.scene3d);
            s.scene3d.bump_revision();
        }
        let r = snapshot(&s.scene3d);
        drop(s);
        if changed {
            self.publish_events(&[PipelineTopic::Timeline3D, PipelineTopic::Models3d]);
            self.wake_gpu();
        }
        Ok(r)
    }
    pub fn morphs_3d(&self, target: usize) -> Vec<MorphInfo3D> {
        self.scene
            .lock()
            .ok()
            .and_then(|s| {
                s.scene3d.objects.get(target).map(|o| {
                    o.model
                        .morphs
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| !matches!(m.effect, MorphEffect3D::Unsupported))
                        .map(|(index, m)| MorphInfo3D {
                            index,
                            name: m.name.clone(),
                            manual: o.manual_morphs.get(&index).copied(),
                        })
                        .collect()
                })
            })
            .unwrap_or_default()
    }
    pub fn set_morph_3d(
        &self,
        target: usize,
        index: usize,
        weight: Option<f32>,
    ) -> Result<(), String> {
        if weight.is_some_and(|w| !w.is_finite() || !(0.0..=1.0).contains(&w)) {
            return Err("Invalid morph weight".into());
        }
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let o = s.scene3d.objects.get_mut(target).ok_or("Invalid model")?;
        if o.model
            .morphs
            .get(index)
            .is_none_or(|m| matches!(m.effect, MorphEffect3D::Unsupported))
        {
            return Err("Unsupported morph".into());
        }
        if o.manual_morphs.get(&index).copied() == weight {
            return Ok(());
        }
        if let Some(w) = weight {
            o.manual_morphs.insert(index, w);
        } else {
            o.manual_morphs.remove(&index);
        }
        motion3d::evaluate_object(&mut s.scene3d, target);
        drop(s);
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
        Ok(())
    }
    pub fn ik_3d(&self, target: usize) -> (bool, Vec<IkInfo3D>) {
        self.scene
            .lock()
            .ok()
            .and_then(|s| {
                s.scene3d.objects.get(target).map(|o| {
                    (
                        o.ik_enabled,
                        o.model
                            .ik_chains
                            .iter()
                            .filter_map(|c| {
                                o.model.bones.get(c.goal).map(|b| IkInfo3D {
                                    index: c.goal,
                                    name: b.name.clone(),
                                    translation: o
                                        .bone_translations
                                        .get(&c.goal)
                                        .copied()
                                        .unwrap_or_default(),
                                })
                            })
                            .collect(),
                    )
                })
            })
            .unwrap_or_default()
    }
    pub fn set_ik_3d(&self, target: usize, enabled: bool) -> Result<(), String> {
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let o = s.scene3d.objects.get_mut(target).ok_or("Invalid model")?;
        if o.ik_enabled == enabled {
            return Ok(());
        }
        o.ik_enabled = enabled;
        motion3d::evaluate_object(&mut s.scene3d, target);
        drop(s);
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
        Ok(())
    }
    pub fn move_ik_target_3d(
        &self,
        target: usize,
        bone: usize,
        axis: usize,
        delta: f32,
    ) -> Result<(), String> {
        if axis >= 3 || !delta.is_finite() {
            return Err("Invalid IK offset".into());
        }
        let mut s = self.scene.lock().map_err(|e| e.to_string())?;
        let o = s.scene3d.objects.get_mut(target).ok_or("Invalid model")?;
        if !o.model.ik_chains.iter().any(|c| c.goal == bone) {
            return Err("Not an IK target".into());
        }
        let old = o.bone_translations.get(&bone).copied().unwrap_or_default();
        let mut next = old;
        next[axis] = (next[axis] + delta).clamp(-10., 10.);
        if next == old {
            return Ok(());
        }
        o.bone_translations.insert(bone, next);
        o.selected_bone = Some(bone);
        motion3d::evaluate_object(&mut s.scene3d, target);
        drop(s);
        self.publish_events(&[PipelineTopic::Models3d, PipelineTopic::Timeline3D]);
        self.wake_gpu();
        Ok(())
    }
}

#[cfg(test)]
#[path = "motion_edit3d_tests.rs"]
mod tests;
