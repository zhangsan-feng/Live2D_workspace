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

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_core::scene3d::{Bone3D, MeshVertex3D, Model3D, SkinWeight3D};
    #[test]
    fn daniya_vmd_motion_moves_real_skin() {
        use avatar_core::scene3d::{evaluate_skeleton_with_motion, skin_model_vertices};
        fn visit(path: &Path, models: &mut Vec<std::path::PathBuf>) {
            if let Ok(entries) = std::fs::read_dir(path) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        visit(&p, models);
                    } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pmx")) {
                        models.push(p);
                    }
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/3D/Daniya_MMD");
        if !root.is_dir() {
            return;
        }
        let mut paths = Vec::new();
        visit(&root, &mut paths);
        assert!(paths.len() >= 2);
        for path in paths {
            let model = avatar_asset::model3d::load_model(&path).unwrap();
            // A small original head/upper-body motion, matching common Japanese PMX names.
            let candidates: &[&[u8]] = &[
                &[0x93, 0xaa],
                b"head",
                b"Head",
                &[0x8e, 0xf1],
                &[0x8f, 0xe3, 0x94, 0xbc, 0x90, 0x67],
            ];
            let count = candidates.len() * 2;
            let mut bytes = vec![0; 54 + 111 * count];
            bytes[..25].copy_from_slice(b"Vocaloid Motion Data 0002");
            bytes[50..54].copy_from_slice(&(count as u32).to_le_bytes());
            for (i, name) in candidates.iter().enumerate() {
                for frame in 0..2 {
                    let start = 54 + (i * 2 + frame) * 111;
                    let record = &mut bytes[start..start + 111];
                    record[..name.len()].copy_from_slice(name);
                    record[15..19].copy_from_slice(&((frame * 30) as u32).to_le_bytes());
                    let angle = if frame == 0 { 0.0_f32 } else { 0.2_f32 };
                    record[31..35].copy_from_slice(&angle.sin().to_le_bytes());
                    record[43..47].copy_from_slice(&angle.cos().to_le_bytes());
                }
            }
            let demo = root.join("demo_head_sway.vmd");
            let clip = if demo.is_file() {
                avatar_asset::vmd::load(&demo).unwrap()
            } else {
                avatar_asset::vmd::parse(&bytes, "Daniya test").unwrap()
            };
            let mut scene = Scene3D::default();
            scene.insert(model).unwrap();
            scene.motion = Some(motion3d::bind(&scene, 0, clip).unwrap());
            scene.motion.as_mut().unwrap().playback.seek(30);
            motion3d::evaluate(&mut scene);
            let o = &scene.objects[0];
            let posed = evaluate_skeleton_with_motion(
                &o.model.bones,
                &o.bone_rotations_deg,
                &o.motion_pose,
            );
            let skinned = skin_model_vertices(&o.model, &posed);
            assert!(
                skinned
                    .iter()
                    .all(|v| v.position.iter().all(|x| x.is_finite()))
            );
            assert!(
                skinned.iter().zip(&o.model.vertices).any(|(a, b)| a
                    .position
                    .iter()
                    .zip(b.position)
                    .any(|(a, b)| (a - b).abs() > 0.001)),
                "No skinned change for {}",
                o.model.name
            );
            let morph=o.model.morphs.iter().position(|m|matches!(&m.effect,avatar_core::rig3d::MorphEffect3D::Vertex(offsets) if offsets.iter().any(|(_,v)|v.iter().any(|x|x.abs()>0.001)))).unwrap();
            assert!(!o.model.ik_chains.is_empty());
            scene.objects[0].manual_morphs.insert(morph, 1.0);
            motion3d::evaluate(&mut scene);
            let o = &scene.objects[0];
            let morphed = avatar_core::scene3d::skin_model_vertices_with_morphs(
                &o.model,
                &posed,
                &o.evaluated_morphs,
            );
            assert!(morphed.iter().zip(&skinned).any(|(a, b)| {
                a.position
                    .iter()
                    .zip(b.position)
                    .any(|(a, b)| (a - b).abs() > 0.001)
            }));
            eprintln!(
                "{}: {} IK chains, {} morphs; VMD and actual morph deformation verified",
                o.model.name,
                o.model.ik_chains.len(),
                o.model.morphs.len()
            );
        }
    }

    #[test]
    fn import_seek_play_and_remove_share_state_and_notify_only_changes() {
        let app = AppController::new();
        app.set_dimension(RenderDimension::Mode3D);
        let v = MeshVertex3D {
            position: [0., 0., 0.],
            normal: [0., 0., 1.],
            color: [1.; 3],
            uv: [0.; 2],
        };
        let mut model = Model3D::new("test".into(), vec![v; 3]).unwrap();
        model.bones.push(Bone3D {
            name: "root".into(),
            name_en: "root".into(),
            parent: None,
            head: [0.; 3],
            tail: [0., 0., 1.],
        });
        model.skin_weights = vec![
            SkinWeight3D {
                joints: [0; 4],
                weights: [1., 0., 0., 0.]
            };
            3
        ];
        app.insert_loaded_model_3d("test.pmx".into(), model)
            .unwrap();
        let mut sub = app.subscribe_events(&[PipelineTopic::Timeline3D]);
        let mut other = app.subscribe_events(&[PipelineTopic::Models3d]);
        assert!(app.seek_timeline_3d(1).is_err());
        assert!(sub.try_take().is_empty());
        let path = std::env::temp_dir().join(format!("avatar-vmd-test-{}.vmd", std::process::id()));
        let mut bytes = vec![0; 54 + 222];
        bytes[..25].copy_from_slice(b"Vocaloid Motion Data 0002");
        bytes[50..54].copy_from_slice(&2u32.to_le_bytes());
        for (i, record) in bytes[54..].chunks_exact_mut(111).enumerate() {
            record[..4].copy_from_slice(b"root");
            record[15..19].copy_from_slice(&(i as u32 * 30).to_le_bytes());
            record[19..23].copy_from_slice(&(i as f32 * 10.).to_le_bytes());
            record[43..47].copy_from_slice(&1f32.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        let result = app.import_vmd_3d(&path, 0);
        let _ = std::fs::remove_file(&path);
        assert_eq!(result.unwrap().matched_tracks, 1);
        assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
        assert_eq!(app.clone().seek_timeline_3d(30).unwrap().frame, 30);
        assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
        assert!(other.try_take().is_empty());
        assert_eq!(
            app.scene.lock().unwrap().scene3d.objects[0].motion_pose[&0].translation,
            [1., 0., 0.]
        );
        app.seek_timeline_3d(30).unwrap();
        assert!(sub.try_take().is_empty());
        assert!(app.set_timeline_playing_3d(true).unwrap().playing);
        assert_eq!(app.timeline_3d().frame, 0);
        assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
        app.remove_model_3d(0);
        assert!(app.timeline_3d().name.is_none());
        assert!(sub.try_take().contains(&PipelineTopic::Timeline3D));
    }
}
