//! Shared 3D bone motion resources and evaluated pose state.
use crate::scene3d::Vec3;
use avatar_timeline::external::Playback;
use std::{collections::HashMap, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneMotionPose {
    pub translation: Vec3,
    /// Unit quaternion [x, y, z, w] in stage coordinates.
    pub rotation: [f32; 4],
}
impl Default for BoneMotionPose {
    fn default() -> Self {
        Self {
            translation: [0.; 3],
            rotation: [0., 0., 0., 1.],
        }
    }
}
#[derive(Debug, Clone)]
pub struct BoneKeyframe {
    pub frame: u32,
    pub pose: BoneMotionPose,
    /// X, Y, Z, rotation cubic Bezier control points (x1,y1,x2,y2).
    pub curves: [[f32; 4]; 4],
}
#[derive(Debug, Clone)]
pub struct MotionClip3D {
    pub name: String,
    pub tracks: HashMap<String, Vec<BoneKeyframe>>,
    pub morph_tracks: HashMap<String, Vec<MorphKeyframe>>,
    pub ik_tracks: HashMap<String, Vec<IkKeyframe>>,
    pub end_frame: u32,
}
#[derive(Debug, Clone, Copy)]
pub struct IkKeyframe {
    pub frame: u32,
    pub enabled: bool,
}
#[derive(Debug, Clone, Copy)]
pub struct MorphKeyframe {
    pub frame: u32,
    pub weight: f32,
}
#[derive(Debug, Clone)]
pub struct BlendMotion3D {
    pub clip: Arc<MotionClip3D>,
    pub tracks: Vec<(usize, String)>,
    pub morph_tracks: Vec<(usize, String)>,
    pub weight: f32,
}
#[derive(Debug, Clone)]
pub struct MotionBinding3D {
    pub target: usize,
    pub clip: Arc<MotionClip3D>,
    pub tracks: Vec<(usize, String)>,
    pub morph_tracks: Vec<(usize, String)>,
    pub blend: Option<BlendMotion3D>,
    pub playback: Playback,
}
