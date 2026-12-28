//! 3D editor scene, mesh data, skeleton skinning, NPR options, and orbit camera (Z-up).
use std::{collections::HashMap, ops::Range, path::PathBuf, sync::Arc};

pub use crate::scene3d_gizmo::{
    Axis3D, Transform3D, TransformOp3D, gizmo_arm_length, hit_test_gizmo_axis, project_to_viewport,
    ray_intersect_aabb, screen_delta_along_axis, screen_pick_ray, transform_gizmo_segments,
};
pub use crate::scene3d_skinning::{
    EvaluatedBone, bone_display_segments, evaluate_skeleton, evaluate_skeleton_with_motion,
    light_gizmo_segments, skin_model_vertices, skin_model_vertices_with_morphs,
};

pub type Vec3 = [f32; 3];
pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn scale(a: Vec3, s: f32) -> Vec3 {
    a.map(|v| v * s)
}
pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a.into_iter().zip(b).map(|(a, b)| a * b).sum()
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn unit(a: Vec3) -> Vec3 {
    let l = dot(a, a).sqrt();
    if l.is_finite() && l > 1e-10 {
        scale(a, 1.0 / l)
    } else {
        [0., 0., 1.]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MeshVertex3D {
    pub position: Vec3,
    pub normal: Vec3,
    pub color: Vec3,
    pub uv: [f32; 2],
}

/// A single skeletal bone in Z-up stage coordinates.
#[derive(Debug, Clone)]
pub struct Bone3D {
    pub name: String,
    pub name_en: String,
    pub parent: Option<usize>,
    pub head: Vec3,
    pub tail: Vec3,
}

/// Up to 4 bone influences per vertex for linear blend skinning.
#[derive(Debug, Clone, Copy, Default)]
pub struct SkinWeight3D {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

/// A contiguous triangle range with material metadata and optional base-color image.
#[derive(Debug, Clone)]
pub struct MeshMaterial3D {
    pub name: String,
    pub vertices: Range<u32>,
    pub albedo: Option<PathBuf>,
    pub diffuse: [f32; 4],
}

#[derive(Debug)]
pub struct Model3D {
    pub name: String,
    pub vertices: Vec<MeshVertex3D>,
    pub materials: Vec<MeshMaterial3D>,
    pub bones: Vec<Bone3D>,
    pub skin_weights: Vec<SkinWeight3D>,
    pub ik_chains: Vec<crate::rig3d::IkChain3D>,
    pub morphs: Vec<crate::rig3d::Morph3D>,
    pub min: Vec3,
    pub max: Vec3,
}

pub const MAX_MODEL_VERTICES: usize = 1_500_000;

impl Model3D {
    pub fn new(name: String, vertices: Vec<MeshVertex3D>) -> Result<Self, String> {
        let count = vertices.len() as u32;
        Self::with_materials(
            name,
            vertices,
            vec![MeshMaterial3D {
                name: "Default".into(),
                vertices: 0..count,
                albedo: None,
                diffuse: [1.0, 1.0, 1.0, 1.0],
            }],
        )
    }

    pub fn with_materials(
        name: String,
        vertices: Vec<MeshVertex3D>,
        materials: Vec<MeshMaterial3D>,
    ) -> Result<Self, String> {
        Self::with_skeleton(name, vertices, materials, Vec::new(), Vec::new())
    }

    pub fn with_skeleton(
        name: String,
        vertices: Vec<MeshVertex3D>,
        materials: Vec<MeshMaterial3D>,
        bones: Vec<Bone3D>,
        skin_weights: Vec<SkinWeight3D>,
    ) -> Result<Self, String> {
        if vertices.is_empty() || vertices.len() % 3 != 0 || vertices.len() > MAX_MODEL_VERTICES {
            return Err("Invalid or oversized triangle mesh".into());
        }
        if !skin_weights.is_empty() && skin_weights.len() != vertices.len() {
            return Err("Skin weight count does not match vertex count".into());
        }
        let mut end = 0;
        for material in &materials {
            if material.vertices.start != end
                || material.vertices.end < end
                || material.vertices.end % 3 != 0
                || material.vertices.end as usize > vertices.len()
            {
                return Err("Invalid material triangle ranges".into());
            }
            end = material.vertices.end;
        }
        if end as usize != vertices.len() {
            return Err("Material ranges do not cover mesh".into());
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &vertices {
            for i in 0..3 {
                let x = v.position[i];
                if !x.is_finite() || x.abs() > 1e7 {
                    return Err("Invalid vertex coordinate".into());
                }
                min[i] = min[i].min(x);
                max[i] = max[i].max(x);
            }
        }
        Ok(Self {
            name,
            vertices,
            materials,
            bones,
            skin_weights,
            ik_chains: Vec::new(),
            morphs: Vec::new(),
            min,
            max,
        })
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub orthographic: bool,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: [0., 0., 0.8],
            yaw: -0.95,
            pitch: 0.32,
            distance: 8.,
            orthographic: false,
        }
    }
}
impl OrbitCamera {
    pub fn basis(&self) -> (Vec3, Vec3, Vec3, Vec3) {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let back = [cy * cp, sy * cp, sp];
        let right = [-sy, cy, 0.];
        let up = cross(back, right);
        (
            add(self.target, scale(back, self.distance)),
            right,
            up,
            scale(back, -1.),
        )
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx * 0.006).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + dy * 0.006).clamp(-1.569, 1.569);
    }
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let (_, r, u, _) = self.basis();
        let k = self.distance * 0.0015;
        self.target = add(self.target, add(scale(r, -dx * k), scale(u, dy * k)));
    }
    /// One wheel notch scales the orbit distance by 1.2 (or its reciprocal).
    /// Fractional notches preserve smooth precision-wheel/touchpad input.
    pub fn zoom_steps(&mut self, steps: f32) {
        if steps.is_finite() {
            self.distance = (self.distance * 1.2_f32.powf(-steps)).clamp(0.005, 1e8);
        }
    }
    pub fn frame(&mut self, model: &Model3D) {
        self.target = scale(add(model.min, model.max), 0.5);
        let diagonal = sub(model.max, model.min);
        self.distance = (dot(diagonal, diagonal).sqrt() * 1.8).clamp(0.05, 1e8);
    }
}

/// 3D viewport shading mode (including 3D-to-2D anime cel shading).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ShadingStyle3D {
    /// 3D-to-2D NPR anime cel-shading with tinted shadow ramp & Fresnel rim.
    #[default]
    Toon2D,
    /// Smooth Lambert/point-light shading.
    Standard,
    /// Flat unlit base color & texture preview (pure 2D flat colors).
    FlatUnlit,
    /// Textureless clay/matcap-like solid mesh for silhouette & lighting checks.
    Clay,
}

/// Framing presets for the 3D render camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CameraFraming3D {
    FullBody,
    UpperBody,
    FaceCloseUp,
    SideThreeQuarter,
}

/// Backdrop style used during clean 3D-to-2D render preview mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PreviewBackdrop3D {
    #[default]
    PaperLight,
    StudioDark,
    ChromaGreen,
    Transparent,
}

/// Camera source driving the live 3D-to-2D render preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PreviewCameraSource3D {
    /// Mirrors the active 3D editor viewport camera (`Scene3D::camera`) in real time.
    #[default]
    FollowViewport,
    /// Renders from the independent `Scene3D::render_camera` position & framing.
    CustomCamera,
}

/// Real-time 3D rendering options shared between Desktop UI and GPU `Pipeline3D`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RenderOptions3D {
    pub shading: ShadingStyle3D,
    pub outline_enabled: bool,
    pub outline_width: f32,
    pub outline_color: [f32; 3],
    pub toon_threshold: f32,
    pub toon_softness: f32,
    pub toon_shadow_tint: [f32; 3],
    pub rim_strength: f32,
    pub textures_enabled: bool,
    pub show_bones: bool,
    pub bones_xray: bool,
    pub show_camera_gizmo: bool,
    pub show_light_gizmos: bool,
    /// Whether the live 2D render preview canvas in the Render Properties panel is expanded.
    pub preview_panel_open: bool,
    /// Whether the 2D render preview follows the 3D viewport camera or uses `render_camera`.
    pub preview_camera_source: PreviewCameraSource3D,
    /// Full-viewport clean 2D illustration preview mode.
    pub preview_2d_mode: bool,
    pub preview_backdrop: PreviewBackdrop3D,
}

impl Default for RenderOptions3D {
    fn default() -> Self {
        Self {
            shading: ShadingStyle3D::Toon2D,
            outline_enabled: true,
            outline_width: 0.0024,
            outline_color: [0.18, 0.12, 0.18],
            toon_threshold: 0.42,
            toon_softness: 0.08,
            toon_shadow_tint: [0.84, 0.78, 0.90],
            rim_strength: 0.42,
            textures_enabled: true,
            show_bones: false,
            bones_xray: true,
            show_camera_gizmo: true,
            show_light_gizmos: true,
            preview_panel_open: true,
            preview_camera_source: PreviewCameraSource3D::FollowViewport,
            preview_2d_mode: false,
            preview_backdrop: PreviewBackdrop3D::PaperLight,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SceneObject3D {
    pub source_path: Option<PathBuf>,
    pub model: Arc<Model3D>,
    pub visible: bool,
    pub transform: Transform3D,
    pub material_visible: Vec<bool>,
    pub material_albedo_overrides: Vec<Option<Option<PathBuf>>>,
    pub bone_rotations_deg: HashMap<usize, [f32; 3]>,
    pub motion_pose: HashMap<usize, crate::motion3d::BoneMotionPose>,
    pub bone_translations: HashMap<usize, Vec3>,
    pub ik_enabled: bool,
    pub manual_morphs: HashMap<usize, f32>,
    pub evaluated_morphs: HashMap<usize, f32>,
    pub selected_bone: Option<usize>,
}

impl SceneObject3D {
    pub fn effective_albedo(&self, mat_index: usize) -> Option<PathBuf> {
        if let Some(Some(overridden)) = self.material_albedo_overrides.get(mat_index) {
            return overridden.clone();
        }
        self.model
            .materials
            .get(mat_index)
            .and_then(|m| m.albedo.clone())
    }

    pub fn world_bounds(&self) -> (Vec3, Vec3) {
        self.transform
            .transform_bounds(self.model.min, self.model.max)
    }

    pub fn world_pivot(&self) -> Vec3 {
        let (min, max) = self.world_bounds();
        scale(add(min, max), 0.5)
    }
}

#[derive(Debug, Clone)]
pub struct Scene3D {
    pub camera: OrbitCamera,
    pub render_camera: OrbitCamera,
    pub render_camera_custom: bool,
    pub objects: Vec<SceneObject3D>,
    pub selected_object: Option<usize>,
    pub active_gizmo_axis: Option<Axis3D>,
    pub render_options: RenderOptions3D,
    pub revision: u64,
    pub motion: Option<crate::motion3d::MotionBinding3D>,
}

impl Default for Scene3D {
    fn default() -> Self {
        let mut render_camera = OrbitCamera::default();
        render_camera.yaw = -std::f32::consts::FRAC_PI_2;
        render_camera.pitch = 0.06;
        render_camera.distance = 4.2;
        Self {
            camera: OrbitCamera::default(),
            render_camera,
            render_camera_custom: false,
            objects: Vec::new(),
            selected_object: None,
            active_gizmo_axis: None,
            render_options: RenderOptions3D::default(),
            revision: 0,
            motion: None,
        }
    }
}

impl Scene3D {
    pub fn active_preview_camera(&self) -> OrbitCamera {
        match self.render_options.preview_camera_source {
            PreviewCameraSource3D::FollowViewport => self.camera,
            PreviewCameraSource3D::CustomCamera => self.render_camera,
        }
    }

    pub fn active_camera(&self) -> OrbitCamera {
        if self.render_options.preview_2d_mode {
            self.active_preview_camera()
        } else {
            self.camera
        }
    }

    pub fn active_camera_mut(&mut self) -> &mut OrbitCamera {
        if self.render_options.preview_2d_mode
            && self.render_options.preview_camera_source == PreviewCameraSource3D::CustomCamera
        {
            self.render_camera_custom = true;
            &mut self.render_camera
        } else {
            &mut self.camera
        }
    }

    pub fn visible_bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for o in self.objects.iter().filter(|o| o.visible) {
            let (omin, omax) = o.world_bounds();
            for i in 0..3 {
                min[i] = min[i].min(omin[i]);
                max[i] = max[i].max(omax[i]);
            }
        }
        min[0].is_finite().then_some((min, max))
    }

    pub fn apply_render_camera_framing(&mut self, framing: CameraFraming3D) {
        let (min, max) = self
            .visible_bounds()
            .unwrap_or(([-0.5, -0.5, 0.0], [0.5, 0.5, 1.7]));
        let cx = (min[0] + max[0]) * 0.5;
        let cy = (min[1] + max[1]) * 0.5;
        let height = (max[2] - min[2]).max(0.2);
        let front_yaw = -std::f32::consts::FRAC_PI_2;

        let (z_ratio, yaw, pitch, dist_mult) = match framing {
            CameraFraming3D::FullBody => (0.50, front_yaw, 0.04, 1.55),
            CameraFraming3D::UpperBody => (0.72, front_yaw, 0.05, 0.78),
            CameraFraming3D::FaceCloseUp => (0.87, front_yaw, 0.03, 0.38),
            CameraFraming3D::SideThreeQuarter => (0.68, front_yaw + 0.42, 0.08, 0.92),
        };
        self.render_camera = OrbitCamera {
            target: [cx, cy, min[2] + height * z_ratio],
            yaw,
            pitch,
            distance: (height * dist_mult).clamp(0.05, 1e8),
            orthographic: self.render_camera.orthographic,
        };
    }

    pub fn insert(&mut self, model: Model3D) -> Result<(), String> {
        let total: usize = self.objects.iter().map(|o| o.model.vertices.len()).sum();
        if total + model.vertices.len() > MAX_MODEL_VERTICES {
            return Err("Scene exceeds 1.5 million triangle vertices".into());
        }
        let mat_count = model.materials.len();
        self.objects.push(SceneObject3D {
            source_path: None,
            model: Arc::new(model),
            visible: true,
            transform: Transform3D::default(),
            material_visible: vec![true; mat_count],
            material_albedo_overrides: vec![None; mat_count],
            bone_rotations_deg: HashMap::new(),
            motion_pose: HashMap::new(),
            bone_translations: HashMap::new(),
            ik_enabled: true,
            manual_morphs: HashMap::new(),
            evaluated_morphs: HashMap::new(),
            selected_bone: None,
        });
        self.selected_object = Some(self.objects.len() - 1);
        // Keep previously imported visible models in view as the scene grows.
        self.frame_all();
        if !self.render_camera_custom {
            self.apply_render_camera_framing(CameraFraming3D::FullBody);
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn toggle(&mut self, index: usize) {
        if let Some(obj) = self.objects.get_mut(index) {
            obj.visible = !obj.visible;
            self.revision = self.revision.wrapping_add(1);
        }
    }
    pub fn remove(&mut self, index: usize) {
        if index < self.objects.len() {
            self.objects.remove(index);
            if let Some(motion) = &mut self.motion {
                if motion.target == index {
                    self.motion = None;
                } else if motion.target > index {
                    motion.target -= 1;
                }
            }
            self.selected_object = match self.selected_object {
                Some(sel) if sel == index => self.objects.len().checked_sub(1),
                Some(sel) if sel > index => Some(sel - 1),
                other => other,
            };
            self.active_gizmo_axis = None;
            self.revision = self.revision.wrapping_add(1);
        }
    }
    pub fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn frame_all(&mut self) {
        if let Some((min, max)) = self.visible_bounds() {
            self.camera.target = scale(add(min, max), 0.5);
            let d = sub(max, min);
            self.camera.distance = (dot(d, d).sqrt() * 1.8).clamp(0.05, 1e8);
        } else {
            self.camera = OrbitCamera::default();
        }
    }
}

/// Generates Blender-style 3D wireframe line segments for visualizing a render camera in space.
pub fn camera_frustum_segments(cam: OrbitCamera) -> Vec<(Vec3, Vec3, [f32; 3])> {
    let (eye, right, up, forward) = cam.basis();
    let s = (cam.distance * 0.14).clamp(0.14, 1.2);
    let depth = s * 1.15;
    let hw = s * 0.85;
    let hh = s * 0.52;

    let front = add(eye, scale(forward, depth));
    let tl = add(front, add(scale(right, -hw), scale(up, hh)));
    let tr = add(front, add(scale(right, hw), scale(up, hh)));
    let br = add(front, add(scale(right, hw), scale(up, -hh)));
    let bl = add(front, add(scale(right, -hw), scale(up, -hh)));

    // Classic Blender top-of-camera orientation triangle.
    let tri_l = add(front, add(scale(right, -hw * 0.55), scale(up, hh * 1.18)));
    let tri_r = add(front, add(scale(right, hw * 0.55), scale(up, hh * 1.18)));
    let tri_top = add(front, scale(up, hh * 1.95));

    let body_col = [0.98, 0.74, 0.24];
    let tri_col = [1.0, 0.50, 0.16];
    let aim_col = [0.48, 0.74, 1.0];
    let drop_col = [0.62, 0.54, 0.34];
    let ground = [eye[0], eye[1], 0.0];
    let tick = (s * 0.35).clamp(0.06, 0.22);

    vec![
        // Pyramid rays from eye to 4 frustum corners
        (eye, tl, body_col),
        (eye, tr, body_col),
        (eye, br, body_col),
        (eye, bl, body_col),
        // Lens rectangle
        (tl, tr, body_col),
        (tr, br, body_col),
        (br, bl, body_col),
        (bl, tl, body_col),
        // Top orientation triangle
        (tri_l, tri_r, tri_col),
        (tri_r, tri_top, tri_col),
        (tri_top, tri_l, tri_col),
        // Sightline from lens center toward target
        (front, cam.target, aim_col),
        // Vertical drop-line to ground plane with crosshair
        (eye, ground, drop_col),
        (
            [ground[0] - tick, ground[1], 0.0],
            [ground[0] + tick, ground[1], 0.0],
            drop_col,
        ),
        (
            [ground[0], ground[1] - tick, 0.0],
            [ground[0], ground[1] + tick, 0.0],
            drop_col,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn triangle(name: &str, x: f32) -> Model3D {
        Model3D::new(
            name.to_owned(),
            [[x, 0., 0.], [x + 1., 0., 0.], [x, 0., 1.]]
                .map(|position| MeshVertex3D {
                    position,
                    normal: [0., -1., 0.],
                    color: [1.; 3],
                    uv: [0.; 2],
                })
                .to_vec(),
        )
        .unwrap()
    }

    #[test]
    fn additional_models_are_retained_and_camera_frames_visible_scene() {
        let mut scene = Scene3D::default();
        scene.insert(triangle("first", 0.)).unwrap();
        scene.insert(triangle("second", 10.)).unwrap();

        assert_eq!(scene.objects.len(), 2);
        assert_eq!(scene.objects[0].model.name, "first");
        assert_eq!(scene.objects[1].model.name, "second");
        assert_eq!(scene.camera.target, [5.5, 0., 0.5]);
        assert!(scene.camera.distance > 10.);
        assert_eq!(scene.revision, 2);

        scene.toggle(0);
        assert!(!scene.objects[0].visible);
        assert!(scene.objects[1].visible);
        scene.frame_all();
        assert_eq!(scene.camera.target, [10.5, 0., 0.5]);

        scene.remove(1);
        assert_eq!(scene.objects.len(), 1);
        assert_eq!(scene.objects[0].model.name, "first");
        assert_eq!(scene.revision, 4);
    }

    #[test]
    fn zoom_notches_are_reciprocal_and_preserve_pivot() {
        let mut camera = OrbitCamera::default();
        let initial = camera;
        camera.zoom_steps(1.0);
        assert!((camera.distance - initial.distance / 1.2).abs() < 1e-5);
        assert_eq!(camera.target, initial.target);
        camera.zoom_steps(-1.0);
        assert!((camera.distance - initial.distance).abs() < 1e-5);
        camera.zoom_steps(0.5);
        camera.zoom_steps(0.5);
        assert!((camera.distance - initial.distance / 1.2).abs() < 1e-5);
        let distance = camera.distance;
        camera.zoom_steps(f32::NAN);
        assert_eq!(camera.distance, distance);
    }

    #[test]
    fn camera_valid_and_zoom_bounded() {
        let mut c = OrbitCamera::default();
        for _ in 0..1000 {
            c.orbit(99., 99.);
            c.zoom_steps(3.0);
        }
        let (_, r, u, f) = c.basis();
        assert!(dot(r, u).abs() < 1e-5 && dot(f, u).abs() < 1e-5);
        assert_eq!(c.distance, 0.005);
    }
}
