//! Imported PMX rig extensions shared by animation and rendering.
use crate::scene3d::Vec3;
#[derive(Debug, Clone)]
pub struct IkLink3D {
    pub bone: usize,
    pub limits: Option<([f32; 3], [f32; 3])>,
}
#[derive(Debug, Clone)]
pub struct IkChain3D {
    pub goal: usize,
    pub effector: usize,
    pub iterations: u32,
    pub angle_limit: f32,
    pub links: Vec<IkLink3D>,
}
#[derive(Debug, Clone)]
pub enum MorphEffect3D {
    Vertex(Vec<(u32, Vec3)>),
    Group(Vec<(usize, f32)>),
    Unsupported,
}
#[derive(Debug, Clone)]
pub struct Morph3D {
    pub name: String,
    pub name_en: String,
    pub effect: MorphEffect3D,
}
