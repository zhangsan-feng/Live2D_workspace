//! 3D camera, lighting, skeleton posing, material/texture, and 3D-to-2D NPR render commands.

use crate::PipelineTopic;
use std::path::{Path, PathBuf};

use avatar_asset::model3d::DiscoveredModel3D;
use avatar_core::{
    LightRig, RenderDimension,
    scene3d::{
        Axis3D, CameraFraming3D, OrbitCamera, PreviewCameraSource3D, RenderOptions3D, Transform3D,
        TransformOp3D, add, dot, hit_test_gizmo_axis, ray_intersect_aabb, scale,
        screen_delta_along_axis, screen_pick_ray, sub,
    },
};

use super::AppController;

/// Material summary exposed to Desktop/MCP shells for one 3D model.
#[derive(Debug, Clone)]
pub struct MaterialInfo3D {
    pub index: usize,
    pub name: String,
    pub triangles: usize,
    pub texture_name: Option<String>,
    pub overridden: bool,
    pub visible: bool,
}

/// Bone summary exposed to Desktop/MCP shells for one 3D model.
#[derive(Debug, Clone)]
pub struct BoneInfo3D {
    pub index: usize,
    pub name: String,
    pub name_en: String,
    pub parent: Option<usize>,
    pub rotation_deg: [f32; 3],
}

impl AppController {
    pub fn discovered_models_3d(&self) -> Vec<DiscoveredModel3D> {
        avatar_asset::model3d::discover_models_3d()
    }

    pub fn drag_camera_3d(&self, dx: f32, dy: f32, pan: bool) {
        if let Ok(mut scene) = self.scene.lock()
            && scene.dimension == RenderDimension::Mode3D
        {
            let cam = scene.scene3d.active_camera_mut();
            if pan {
                cam.pan(dx, dy);
            } else {
                // Match Blender's default Auto Perspective: orbiting exits orthographic mode.
                cam.orthographic = false;
                cam.orbit(dx, dy);
            }
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn camera_preset_3d(&self, yaw: f32, pitch: f32, ortho: bool) {
        if let Ok(mut scene) = self.scene.lock() {
            let camera = scene.scene3d.active_camera_mut();
            camera.yaw = yaw;
            camera.pitch = pitch;
            camera.orthographic = ortho;
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn toggle_camera_ortho_3d(&self) -> bool {
        let next = if let Ok(mut scene) = self.scene.lock() {
            let camera = scene.scene3d.active_camera_mut();
            camera.orthographic = !camera.orthographic;
            camera.orthographic
        } else {
            false
        };
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
        next
    }

    pub fn render_camera_3d(&self) -> OrbitCamera {
        self.scene
            .lock()
            .map(|s| s.scene3d.render_camera)
            .unwrap_or_default()
    }

    /// Copies the current 3D editor viewpoint into the dedicated render camera.
    pub fn set_render_camera_from_view_3d(&self) {
        if let Ok(mut s) = self.scene.lock() {
            s.scene3d.render_camera = s.scene3d.camera;
            s.scene3d.render_camera_custom = true;
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    /// Moves the 3D editor viewpoint to match the render camera.
    pub fn jump_view_to_render_camera_3d(&self) {
        if let Ok(mut s) = self.scene.lock() {
            s.scene3d.camera = s.scene3d.render_camera;
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn apply_render_camera_framing_3d(&self, framing: CameraFraming3D) {
        if let Ok(mut s) = self.scene.lock() {
            s.scene3d.apply_render_camera_framing(framing);
            s.scene3d.render_camera_custom = true;
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn nudge_render_camera_3d(
        &self,
        d_target: [f32; 3],
        d_yaw_deg: f32,
        d_pitch_deg: f32,
        dist_steps: f32,
        toggle_ortho: bool,
    ) {
        if let Ok(mut s) = self.scene.lock() {
            let cam = &mut s.scene3d.render_camera;
            for i in 0..3 {
                cam.target[i] += d_target[i];
            }
            if d_yaw_deg.abs() > 1e-4 {
                cam.yaw = (cam.yaw + d_yaw_deg.to_radians()).rem_euclid(std::f32::consts::TAU);
            }
            if d_pitch_deg.abs() > 1e-4 {
                cam.pitch = (cam.pitch + d_pitch_deg.to_radians()).clamp(-1.569, 1.569);
            }
            if dist_steps.abs() > 1e-4 {
                cam.zoom_steps(dist_steps);
            }
            if toggle_ortho {
                cam.orthographic = !cam.orthographic;
            }
            s.scene3d.render_camera_custom = true;
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn render_options_3d(&self) -> RenderOptions3D {
        self.scene
            .lock()
            .map(|s| s.scene3d.render_options)
            .unwrap_or_default()
    }

    pub fn update_render_options_3d(
        &self,
        mutate: impl FnOnce(&mut RenderOptions3D),
    ) -> RenderOptions3D {
        let opts = if let Ok(mut s) = self.scene.lock() {
            mutate(&mut s.scene3d.render_options);
            s.scene3d.render_options
        } else {
            RenderOptions3D::default()
        };
        self.publish_events(&[PipelineTopic::RenderOptions]);
        self.wake_gpu();
        opts
    }

    pub fn toggle_preview_2d_3d(&self) -> bool {
        self.update_render_options_3d(|o| o.preview_2d_mode = !o.preview_2d_mode)
            .preview_2d_mode
    }

    /// Switches between mirroring the main 3D viewport camera and using a custom render camera.
    /// The first time `CustomCamera` is selected, it captures the current viewport angle so the
    /// preview locks smoothly without jumping.
    pub fn set_preview_camera_source_3d(&self, source: PreviewCameraSource3D) -> RenderOptions3D {
        let opts = if let Ok(mut s) = self.scene.lock() {
            if source == PreviewCameraSource3D::CustomCamera && !s.scene3d.render_camera_custom {
                s.scene3d.render_camera = s.scene3d.camera;
                s.scene3d.render_camera_custom = true;
            }
            s.scene3d.render_options.preview_camera_source = source;
            s.scene3d.render_options
        } else {
            RenderOptions3D::default()
        };
        self.publish_events(&[PipelineTopic::RenderOptions, PipelineTopic::Camera]);
        self.wake_gpu();
        opts
    }

    pub fn drag_preview_camera_3d(&self, dx: f32, dy: f32, pan: bool) {
        if let Ok(mut s) = self.scene.lock() {
            let cam = match s.scene3d.render_options.preview_camera_source {
                PreviewCameraSource3D::FollowViewport => &mut s.scene3d.camera,
                PreviewCameraSource3D::CustomCamera => {
                    s.scene3d.render_camera_custom = true;
                    &mut s.scene3d.render_camera
                }
            };
            if pan {
                cam.pan(dx, dy);
            } else {
                cam.orbit(dx, dy);
            }
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn zoom_preview_camera_3d(&self, steps: f32) {
        if let Ok(mut s) = self.scene.lock() {
            let cam = match s.scene3d.render_options.preview_camera_source {
                PreviewCameraSource3D::FollowViewport => &mut s.scene3d.camera,
                PreviewCameraSource3D::CustomCamera => {
                    s.scene3d.render_camera_custom = true;
                    &mut s.scene3d.render_camera
                }
            };
            cam.zoom_steps(steps);
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn light_rig_snapshot(&self) -> LightRig {
        self.scene
            .lock()
            .map(|s| s.lights.clone())
            .unwrap_or_default()
    }

    pub fn set_key_light_angles_3d(&self, azimuth_deg: f32, elevation_deg: f32) {
        if let Ok(mut guard) = self.scene.lock() {
            guard.lights.enabled = true;
            guard.lights.set_key_angles_3d(azimuth_deg, elevation_deg);
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
    }

    pub fn set_light_intensities_3d(&self, key_intensity: f32, ambient_intensity: f32) {
        if let Ok(mut guard) = self.scene.lock() {
            guard.lights.key_light.intensity = key_intensity.clamp(0.0, 2.0);
            guard.lights.ambient.intensity = ambient_intensity.clamp(0.0, 1.5);
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
    }

    pub fn import_model_3d(&self, path: &Path) -> Result<(), String> {
        let model = avatar_asset::model3d::load_model(path)?;
        self.insert_loaded_model_3d(path.to_path_buf(), model)
    }

    pub fn insert_loaded_model_3d(
        &self,
        path: PathBuf,
        model: avatar_core::scene3d::Model3D,
    ) -> Result<(), String> {
        let source = path.canonicalize().unwrap_or(path);
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        let res = scene.scene3d.insert(model);
        if res.is_ok()
            && let Some(obj) = scene.scene3d.objects.last_mut()
        {
            obj.source_path = Some(source);
        }
        drop(scene);
        if res.is_ok() {
            self.publish_events(&[PipelineTopic::Models3d, PipelineTopic::Camera]);
            self.wake_gpu();
        }
        res
    }

    pub fn objects_3d(&self) -> Vec<(String, usize, bool)> {
        self.scene
            .lock()
            .map(|s| {
                s.scene3d
                    .objects
                    .iter()
                    .map(|o| (o.model.name.clone(), o.model.vertices.len() / 3, o.visible))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn toggle_model_3d(&self, index: usize) {
        if let Ok(mut s) = self.scene.lock() {
            s.scene3d.toggle(index);
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    pub fn remove_model_3d(&self, index: usize) {
        let mut timeline_changed = false;
        if let Ok(mut s) = self.scene.lock() {
            timeline_changed = index < s.scene3d.objects.len()
                && s.scene3d.motion.as_ref().is_some_and(|m| m.target >= index);
            s.scene3d.remove(index);
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        if timeline_changed {
            self.publish_events(&[PipelineTopic::Timeline3D]);
        }
        self.wake_gpu();
    }

    pub fn focus_model_3d(&self, index: usize) {
        if let Ok(mut s) = self.scene.lock()
            && let Some(o) = s.scene3d.objects.get(index)
        {
            let (min, max) = o.world_bounds();
            s.scene3d.camera.target = scale(add(min, max), 0.5);
            let d = sub(max, min);
            s.scene3d.camera.distance = (dot(d, d).sqrt() * 1.8).clamp(0.05, 1e8);
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn selected_model_3d(&self) -> Option<usize> {
        self.scene
            .lock()
            .ok()
            .and_then(|s| s.scene3d.selected_object)
    }

    pub fn select_model_3d(&self, index: Option<usize>) {
        if let Ok(mut s) = self.scene.lock() {
            s.scene3d.selected_object = index.filter(|&i| i < s.scene3d.objects.len());
            s.scene3d.active_gizmo_axis = None;
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    pub fn model_transform_3d(&self, index: usize) -> Transform3D {
        self.scene
            .lock()
            .ok()
            .and_then(|s| s.scene3d.objects.get(index).map(|o| o.transform))
            .unwrap_or_default()
    }

    pub fn nudge_model_transform_3d(
        &self,
        index: usize,
        d_pos: [f32; 3],
        d_rot_deg: [f32; 3],
        d_scale: [f32; 3],
    ) {
        if let Ok(mut s) = self.scene.lock()
            && let Some(obj) = s.scene3d.objects.get_mut(index)
        {
            for i in 0..3 {
                obj.transform.position[i] =
                    (obj.transform.position[i] + d_pos[i]).clamp(-50.0, 50.0);
                obj.transform.rotation_deg[i] =
                    ((obj.transform.rotation_deg[i] + d_rot_deg[i] + 180.0).rem_euclid(360.0))
                        - 180.0;
                obj.transform.scale[i] = (obj.transform.scale[i] + d_scale[i]).clamp(0.05, 20.0);
            }
            s.scene3d.bump_revision();
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    pub fn reset_model_transform_3d(&self, index: usize) {
        if let Ok(mut s) = self.scene.lock()
            && let Some(obj) = s.scene3d.objects.get_mut(index)
        {
            obj.transform = Transform3D::default();
            s.scene3d.bump_revision();
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    /// Hit-tests the selected character's XYZ gizmo arrows first; otherwise ray-picks a character.
    pub fn pick_or_begin_gizmo_3d(
        &self,
        pos: [f32; 2],
        viewport: [f32; 2],
    ) -> (Option<usize>, Option<Axis3D>) {
        let result = if let Ok(mut s) = self.scene.lock() {
            let cam = s.scene3d.camera;
            if let Some(sel) = s.scene3d.selected_object
                && let Some(obj) = s.scene3d.objects.get(sel)
                && obj.visible
            {
                let pivot = obj.world_pivot();
                if let Some(axis) = hit_test_gizmo_axis(cam, pivot, pos, viewport, 18.0) {
                    s.scene3d.active_gizmo_axis = Some(axis);
                    (Some(sel), Some(axis))
                } else {
                    let hit = pick_visible_object(&s.scene3d, cam, pos, viewport);
                    s.scene3d.selected_object = hit;
                    s.scene3d.active_gizmo_axis = None;
                    (hit, None)
                }
            } else {
                let hit = pick_visible_object(&s.scene3d, cam, pos, viewport);
                s.scene3d.selected_object = hit;
                s.scene3d.active_gizmo_axis = None;
                (hit, None)
            }
        } else {
            (None, None)
        };
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
        result
    }

    pub fn drag_gizmo_axis_3d(
        &self,
        axis: Axis3D,
        op: TransformOp3D,
        delta_px: [f32; 2],
        viewport: [f32; 2],
        uniform_scale: bool,
    ) {
        let mut changed = false;
        if let Ok(mut s) = self.scene.lock()
            && let Some(sel) = s.scene3d.selected_object
            && let Some(obj) = s.scene3d.objects.get(sel)
            && obj.visible
        {
            let cam = s.scene3d.camera;
            let pivot = obj.world_pivot();
            let delta_world = screen_delta_along_axis(cam, pivot, axis, delta_px, viewport);
            if delta_world.abs() > 1e-6
                && let Some(obj) = s.scene3d.objects.get_mut(sel)
            {
                let idx = axis.index();
                match op {
                    TransformOp3D::Move => {
                        obj.transform.position[idx] =
                            (obj.transform.position[idx] + delta_world).clamp(-50.0, 50.0);
                    }
                    TransformOp3D::Rotate => {
                        let d_deg = (delta_world * 90.0).clamp(-45.0, 45.0);
                        obj.transform.rotation_deg[idx] =
                            ((obj.transform.rotation_deg[idx] + d_deg + 180.0).rem_euclid(360.0))
                                - 180.0;
                    }
                    TransformOp3D::Scale => {
                        let factor = (1.0 + delta_world * 0.65).clamp(0.5, 1.5);
                        if uniform_scale {
                            for i in 0..3 {
                                obj.transform.scale[i] =
                                    (obj.transform.scale[i] * factor).clamp(0.05, 20.0);
                            }
                        } else {
                            obj.transform.scale[idx] =
                                (obj.transform.scale[idx] * factor).clamp(0.05, 20.0);
                        }
                    }
                }
                s.scene3d.active_gizmo_axis = Some(axis);
                s.scene3d.bump_revision();
                changed = true;
            }
        }
        if changed {
            self.publish_events(&[PipelineTopic::Models3d]);
            self.wake_gpu();
        }
    }

    pub fn end_gizmo_drag_3d(&self) {
        let mut changed = false;
        if let Ok(mut s) = self.scene.lock()
            && s.scene3d.active_gizmo_axis.is_some()
        {
            s.scene3d.active_gizmo_axis = None;
            changed = true;
        }
        if changed {
            self.wake_gpu();
        }
    }

    pub fn model_materials_3d(&self, obj_idx: usize) -> Vec<MaterialInfo3D> {
        self.scene
            .lock()
            .ok()
            .and_then(|s| s.scene3d.objects.get(obj_idx).cloned())
            .map(|obj| {
                obj.model
                    .materials
                    .iter()
                    .enumerate()
                    .map(|(idx, m)| {
                        let albedo = obj.effective_albedo(idx);
                        let texture_name = albedo
                            .as_ref()
                            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
                        let overridden = obj
                            .material_albedo_overrides
                            .get(idx)
                            .is_some_and(|o| o.is_some());
                        let visible = obj.material_visible.get(idx).copied().unwrap_or(true);
                        MaterialInfo3D {
                            index: idx,
                            name: m.name.clone(),
                            triangles: (m.vertices.end - m.vertices.start) as usize / 3,
                            texture_name,
                            overridden,
                            visible,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn toggle_material_3d(&self, obj_idx: usize, mat_idx: usize) {
        if let Ok(mut s) = self.scene.lock()
            && let Some(obj) = s.scene3d.objects.get_mut(obj_idx)
            && let Some(vis) = obj.material_visible.get_mut(mat_idx)
        {
            *vis = !*vis;
            s.scene3d.bump_revision();
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    pub fn replace_material_texture_3d(
        &self,
        obj_idx: usize,
        mat_idx: usize,
        path: Option<PathBuf>,
    ) {
        if let Ok(mut s) = self.scene.lock()
            && let Some(obj) = s.scene3d.objects.get_mut(obj_idx)
            && let Some(slot) = obj.material_albedo_overrides.get_mut(mat_idx)
        {
            *slot = Some(path);
            s.scene3d.bump_revision();
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    pub fn restore_material_texture_3d(&self, obj_idx: usize, mat_idx: usize) {
        if let Ok(mut s) = self.scene.lock()
            && let Some(obj) = s.scene3d.objects.get_mut(obj_idx)
            && let Some(slot) = obj.material_albedo_overrides.get_mut(mat_idx)
        {
            *slot = None;
            s.scene3d.bump_revision();
        }
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }

    pub fn model_bones_3d(&self, obj_idx: usize) -> Vec<BoneInfo3D> {
        self.scene
            .lock()
            .ok()
            .and_then(|s| s.scene3d.objects.get(obj_idx).cloned())
            .map(|obj| {
                obj.model
                    .bones
                    .iter()
                    .enumerate()
                    .map(|(index, b)| BoneInfo3D {
                        index,
                        name: b.name.clone(),
                        name_en: b.name_en.clone(),
                        parent: b.parent,
                        rotation_deg: obj
                            .bone_rotations_deg
                            .get(&index)
                            .copied()
                            .unwrap_or([0.0; 3]),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn selected_bone_3d(&self, obj_idx: usize) -> Option<usize> {
        self.scene
            .lock()
            .ok()
            .and_then(|s| s.scene3d.objects.get(obj_idx).and_then(|o| o.selected_bone))
    }

    pub fn select_bone_3d(&self, obj_idx: usize, bone_idx: Option<usize>) {
        let Ok(mut s) = self.scene.lock() else { return };
        let Some(obj) = s.scene3d.objects.get_mut(obj_idx) else {
            return;
        };
        if bone_idx.is_some_and(|i| i >= obj.model.bones.len()) || obj.selected_bone == bone_idx {
            return;
        }
        obj.selected_bone = bone_idx;
        s.scene3d.bump_revision();
        drop(s);
        self.publish_events(&[PipelineTopic::Models3d, PipelineTopic::Timeline3D]);
        self.wake_gpu();
    }
    pub fn set_bone_rotation_3d(&self, obj_idx: usize, bone_idx: usize, rotation_deg: [f32; 3]) {
        if rotation_deg.iter().any(|v| !v.is_finite()) {
            return;
        }
        let Ok(mut s) = self.scene.lock() else { return };
        let Some(obj) = s.scene3d.objects.get_mut(obj_idx) else {
            return;
        };
        if bone_idx >= obj.model.bones.len() {
            return;
        }
        let clamped = rotation_deg.map(|v| v.clamp(-180., 180.));
        let next = (!clamped.iter().all(|v| v.abs() < 1e-3)).then_some(clamped);
        let selection_changed = obj.selected_bone != Some(bone_idx);
        if !selection_changed && obj.bone_rotations_deg.get(&bone_idx).copied() == next {
            return;
        }
        if let Some(r) = next {
            obj.bone_rotations_deg.insert(bone_idx, r);
        } else {
            obj.bone_rotations_deg.remove(&bone_idx);
        }
        obj.selected_bone = Some(bone_idx);
        avatar_animation::motion3d::evaluate_object(&mut s.scene3d, obj_idx);
        s.scene3d.bump_revision();
        drop(s);
        self.publish_events(&[PipelineTopic::Models3d]);
        if selection_changed {
            self.publish_events(&[PipelineTopic::Timeline3D]);
        }
        self.wake_gpu();
    }
    pub fn reset_bone_pose_3d(&self, obj_idx: usize) {
        let Ok(mut s) = self.scene.lock() else { return };
        let Some(obj) = s.scene3d.objects.get_mut(obj_idx) else {
            return;
        };
        if obj.bone_rotations_deg.is_empty() && obj.bone_translations.is_empty() {
            return;
        }
        obj.bone_rotations_deg.clear();
        obj.bone_translations.clear();
        avatar_animation::motion3d::evaluate_object(&mut s.scene3d, obj_idx);
        s.scene3d.bump_revision();
        drop(s);
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
    }
}

fn pick_visible_object(
    scene: &avatar_core::scene3d::Scene3D,
    cam: OrbitCamera,
    pos: [f32; 2],
    viewport: [f32; 2],
) -> Option<usize> {
    let (origin, dir) = screen_pick_ray(cam, pos, viewport)?;
    let mut best: Option<(usize, f32)> = None;
    for (idx, obj) in scene.objects.iter().enumerate() {
        if !obj.visible {
            continue;
        }
        let (min, max) = obj.world_bounds();
        if let Some(t) = ray_intersect_aabb(origin, dir, min, max)
            && best.is_none_or(|(_, bt)| t < bt)
        {
            best = Some((idx, t));
        }
    }
    best.map(|(idx, _)| idx)
}
