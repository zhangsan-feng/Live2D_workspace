//! Authored local lattice shared by group and artwork nodes, in model-space pixels.
use super::{LayerNodeKind, LayerTree2D, NodeId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalWarp {
    pub size: [usize; 2],
    pub offsets: Vec<[f32; 2]>,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyforms: Option<super::warp_keyforms::WarpKeyforms>,
}
/// An individually named grid in a node-local additive deformation stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedWarp {
    pub id: u32,
    pub name: String,
    pub warp: LocalWarp,
    /// Studio-only pose bookmark; it is never used by runtime deformation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub edit_pose: WarpEditPose,
}

pub type WarpEditPose = BTreeMap<String, f32>;
pub const EDIT_ANGLE_IDS: [&str; 3] = ["ParamAngleX", "ParamAngleY", "ParamAngleZ"];

impl LocalWarp {
    pub fn edit_pose_ids(&self) -> Vec<String> {
        let mut ids = EDIT_ANGLE_IDS.map(str::to_owned).to_vec();
        if let Some(keys) = &self.keyforms {
            for axis in &keys.axes {
                if !ids.contains(&axis.parameter) {
                    ids.push(axis.parameter.clone());
                }
            }
        }
        ids
    }

    pub fn capture_edit_pose(
        &self,
        tree: &LayerTree2D,
        params: &crate::live2d::Live2DParams,
    ) -> WarpEditPose {
        self.edit_pose_ids()
            .into_iter()
            .filter_map(|id| {
                let spec = tree.parameter_spec(&id)?;
                let v = params
                    .get_optional(&id)
                    .unwrap_or(spec.default)
                    .clamp(spec.min, spec.max);
                v.is_finite().then_some((id, v))
            })
            .collect()
    }
}

impl NamedWarp {
    /// Legacy grids without bookmarks can infer a representative authored key shape.
    pub fn preview_pose(&self) -> WarpEditPose {
        if !self.edit_pose.is_empty() {
            return self.edit_pose.clone();
        }
        let Some(keys) = &self.warp.keyforms else {
            return WarpEditPose::new();
        };
        let Some((mut index, _)) = keys
            .forms
            .iter()
            .enumerate()
            .map(|(i, form)| (i, form.iter().flatten().map(|v| v * v).sum::<f32>()))
            .filter(|(_, score)| *score > 0.000001)
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            return WarpEditPose::new();
        };
        let mut pose = WarpEditPose::new();
        for axis in keys.axes.iter().rev() {
            pose.insert(axis.parameter.clone(), axis.knots[index % axis.knots.len()]);
            index /= axis.knots.len();
        }
        pose
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct WarpStack(pub Vec<NamedWarp>);

impl<'de> Deserialize<'de> for WarpStack {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Stack(Vec<NamedWarp>),
            Legacy(LocalWarp),
            Empty(()),
        }
        Ok(match Saved::deserialize(d)? {
            Saved::Stack(items) => Self(items),
            Saved::Legacy(warp) => Self(vec![NamedWarp {
                id: 1,
                name: "网格 1".into(),
                warp,
                edit_pose: Default::default(),
            }]),
            Saved::Empty(()) => Self::default(),
        })
    }
}

impl WarpStack {
    pub const LIMIT: usize = 32;
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get(&self, id: u32) -> Option<&NamedWarp> {
        self.0.iter().find(|g| g.id == id)
    }
    pub fn selected(&self, id: Option<u32>) -> Option<&NamedWarp> {
        id.and_then(|i| self.get(i)).or_else(|| self.0.first())
    }
    pub fn next_id(&self) -> Option<u32> {
        if self.0.len() >= Self::LIMIT {
            return None;
        }
        self.0
            .iter()
            .map(|g| g.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
    }
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.0.len() <= Self::LIMIT
            && self.0.iter().all(|g| {
                g.id != 0
                    && ids.insert(g.id)
                    && !g.name.trim().is_empty()
                    && g.warp.valid()
                    && g.edit_pose.len() <= 6
                    && g.edit_pose.values().all(|v| v.is_finite())
            })
    }
    pub fn keyforms(&self) -> impl Iterator<Item = &super::warp_keyforms::WarpKeyforms> {
        self.0.iter().filter_map(|g| g.warp.keyforms.as_ref())
    }
    pub fn set(&mut self, id: u32, value: Option<LocalWarp>) -> Result<bool, String> {
        if let Some(i) = self.0.iter().position(|g| g.id == id) {
            if let Some(warp) = value {
                if self.0[i].warp == warp {
                    return Ok(false);
                }
                let ids = warp.edit_pose_ids();
                self.0[i].edit_pose.retain(|id, _| ids.contains(id));
                self.0[i].warp = warp;
            } else {
                self.0.remove(i);
            }
            return Ok(true);
        }
        let Some(warp) = value else {
            return Ok(false);
        };
        if id == 0 || self.0.len() >= Self::LIMIT {
            return Err("网格编号无效或数量已达上限".into());
        }
        self.0.push(NamedWarp {
            id,
            name: format!("网格 {id}"),
            warp,
            edit_pose: Default::default(),
        });
        Ok(true)
    }
    pub fn set_edit_pose(&mut self, id: u32, pose: WarpEditPose) -> Result<bool, String> {
        let g = self.0.iter_mut().find(|g| g.id == id).ok_or("网格不存在")?;
        let allowed = g.warp.edit_pose_ids();
        if pose.len() > 6
            || pose
                .iter()
                .any(|(id, v)| !allowed.contains(id) || !v.is_finite())
        {
            return Err("无效网格编辑姿态".into());
        }
        if g.edit_pose == pose {
            return Ok(false);
        }
        g.edit_pose = pose;
        Ok(true)
    }
    pub fn rename(&mut self, id: u32, name: String) -> Result<bool, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err("请输入有效网格名称（1–80 字）".into());
        }
        let g = self.0.iter_mut().find(|g| g.id == id).ok_or("网格不存在")?;
        if g.name == name {
            return Ok(false);
        }
        g.name = name.to_owned();
        Ok(true)
    }
}

const DEFAULT_GRID_POINTS: usize = 9;

impl Default for LocalWarp {
    fn default() -> Self {
        Self {
            size: [DEFAULT_GRID_POINTS; 2],
            offsets: vec![[0.0; 2]; DEFAULT_GRID_POINTS * DEFAULT_GRID_POINTS],
            enabled: true,
            keyforms: None,
        }
    }
}
impl LocalWarp {
    pub fn valid(&self) -> bool {
        self.size.iter().all(|n| (2..=16).contains(n))
            && self.offsets.len() == self.size[0] * self.size[1]
            && self
                .offsets
                .iter()
                .flatten()
                .all(|v| v.is_finite() && v.abs() <= 10000.0)
            && self
                .keyforms
                .as_ref()
                .is_none_or(|k| k.valid(self.offsets.len()))
    }
    /// Change lattice resolution by sampling its current displacement field.
    pub fn resized(&self, size: [usize; 2]) -> Option<Self> {
        if !self.valid() || !size.iter().all(|n| (2..=16).contains(n)) {
            return None;
        }
        let [cols, rows] = size;
        let mut offsets = Vec::with_capacity(cols * rows);
        for j in 0..rows {
            for i in 0..cols {
                offsets.push(self.displacement_validated(
                    [0.0, 0.0, 1.0, 1.0],
                    [i as f32 / (cols - 1) as f32, j as f32 / (rows - 1) as f32],
                ));
            }
        }
        Some(Self {
            size,
            offsets,
            enabled: self.enabled,
            keyforms: match &self.keyforms {
                Some(k) => Some(k.resized(self.size, size)?),
                None => None,
            },
        })
    }

    /// Produce the runtime lattice, with the current parameter deltas added to the base.
    pub fn evaluated(
        &self,
        tree: &LayerTree2D,
        params: Option<&crate::live2d::Live2DParams>,
    ) -> Self {
        let mut out = Self {
            size: self.size,
            offsets: self.offsets.clone(),
            enabled: self.enabled,
            keyforms: None,
        };
        if let Some((keys, params)) = self
            .keyforms
            .as_ref()
            .zip(params)
            .filter(|(k, _)| k.valid(self.offsets.len()))
        {
            let delta = keys.sample(&keys.coordinate(tree, params), self.offsets.len());
            for (p, d) in out.offsets.iter_mut().zip(delta) {
                for k in 0..2 {
                    p[k] = (p[k] + d[k]).clamp(-10000.0, 10000.0);
                }
            }
        }
        out
    }

    /// Unbind one axis at its current value, retaining the sampled shape and any other axes.
    pub fn unbind_axis(&mut self, id: &str, value: f32) -> Result<(), String> {
        let count = self.offsets.len();
        if !self.valid() || !value.is_finite() {
            return Err("无效网格或参数值".into());
        }
        let keys = self.keyforms.as_ref().ok_or("网格未关联参数")?;
        let index = keys
            .axes
            .iter()
            .position(|a| a.parameter == id)
            .ok_or("参数未关联")?;
        let axis = &keys.axes[index];
        let value = value.clamp(axis.knots[0], axis.knots[axis.knots.len() - 1]);
        let mut axes = keys.axes.clone();
        axes.remove(index);
        if axes.is_empty() {
            let delta = keys.sample(&[value], count);
            for (base, delta) in self.offsets.iter_mut().zip(delta) {
                for k in 0..2 {
                    base[k] = (base[k] + delta[k]).clamp(-10000.0, 10000.0);
                }
            }
            self.keyforms = None;
        } else {
            let total = axes.iter().map(|a| a.knots.len()).product::<usize>();
            let mut forms = Vec::with_capacity(total);
            for i in 0..total {
                let mut remainder = i;
                let mut at = vec![0.0; axes.len()];
                for (j, a) in axes.iter().enumerate().rev() {
                    at[j] = a.knots[remainder % a.knots.len()];
                    remainder /= a.knots.len();
                }
                at.insert(index, value);
                forms.push(keys.sample(&at, count));
            }
            self.keyforms = Some(super::warp_keyforms::WarpKeyforms { axes, forms });
        }
        Ok(())
    }

    /// Subdivide coarse cells by an integer factor, so existing bilinear
    /// breakpoints remain on the denser grid and the shape is retained.
    pub fn refined(&self) -> Option<Self> {
        if !self.valid() {
            return None;
        }
        let size = self.size.map(|n| {
            if n >= DEFAULT_GRID_POINTS {
                n
            } else {
                let cells = n - 1;
                let factor = (DEFAULT_GRID_POINTS - 1).div_ceil(cells);
                cells * factor + 1
            }
        });
        (size != self.size).then(|| self.resized(size)).flatten()
    }

    pub fn displacement(&self, bounds: [f32; 4], point: [f32; 2]) -> [f32; 2] {
        if !self.enabled || !self.valid() {
            return [0.0; 2];
        }
        self.displacement_validated(bounds, point)
    }

    /// Hot path for a lattice validated once before sampling many mesh vertices.
    pub(crate) fn displacement_validated(&self, bounds: [f32; 4], point: [f32; 2]) -> [f32; 2] {
        let [cols, rows] = self.size;
        let x = ((point[0] - bounds[0]) / bounds[2].max(1.0)).clamp(0.0, 1.0) * (cols - 1) as f32;
        let y = ((point[1] - bounds[1]) / bounds[3].max(1.0)).clamp(0.0, 1.0) * (rows - 1) as f32;
        let (i, j) = (x.floor() as usize, y.floor() as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let (i1, j1) = ((i + 1).min(cols - 1), (j + 1).min(rows - 1));
        let sample = |i: usize, j: usize, k: usize| self.offsets[j * cols + i][k];
        std::array::from_fn(|k| {
            (sample(i, j, k) * (1.0 - u) + sample(i1, j, k) * u) * (1.0 - v)
                + (sample(i, j1, k) * (1.0 - u) + sample(i1, j1, k) * u) * v
        })
    }
}
impl LayerTree2D {
    pub fn node_bounds(&self, node: NodeId) -> Option<[f32; 4]> {
        let mut bounds: Option<[f32; 4]> = None;
        for id in self.subtree_leaves(node) {
            let LayerNodeKind::ArtLayer {
                bounds: [x, y, w, h],
                ..
            } = self.nodes[id].kind
            else {
                continue;
            };
            bounds = Some(match bounds {
                None => [x, y, w, h],
                Some([a, b, c, d]) => {
                    let l = x.min(a);
                    let t = y.min(b);
                    [l, t, (a + c).max(x + w) - l, (b + d).max(y + h) - t]
                }
            });
        }
        bounds
    }
}
