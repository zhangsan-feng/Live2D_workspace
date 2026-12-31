//! Inspector projection of imported Warp and rotation resources.
use super::{DeformerBindingMode, LayerTree2D, NodeId};
use crate::live2d::manifest::Head9AxisDeformer;
use serde::{Deserialize, Serialize};

/// Non-destructive retessellation of each evaluated source keyform.
/// The optional cubic patch grid is evaluated before the output lattice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarpSubdivision {
    pub grid: Option<[usize; 2]>,
    pub bezier: Option<[usize; 2]>,
}
impl WarpSubdivision {
    pub fn valid(self) -> bool {
        self.grid
            .is_none_or(|v| v.into_iter().all(|n| (1..=64).contains(&n)))
            && self
                .bezier
                .is_none_or(|v| v.into_iter().all(|n| (1..=16).contains(&n)))
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarpInfo {
    pub id: String,
    pub parent: Option<String>,
    pub parts: Vec<String>,
    pub lattice: Option<[usize; 2]>,
    pub bezier: Option<[usize; 2]>,
    pub rotation: bool,
    pub axes: Vec<String>,
    pub stored_locations: Vec<Vec<f32>>,
}
impl WarpInfo {
    pub fn new(d: &Head9AxisDeformer) -> Self {
        let mut stored_locations = vec![];
        let keys = &d.keyforms.keys;
        for (index, form) in d.keyforms.forms.iter().enumerate() {
            if form.is_none() || keys.iter().any(Vec::is_empty) {
                continue;
            }
            let mut index = index;
            let location = keys
                .iter()
                .map(|k| {
                    let v = k[index % k.len()];
                    index /= k.len();
                    v
                })
                .collect();
            stored_locations.push(location);
        }
        Self {
            id: d.id.clone(),
            parent: d.parent.clone(),
            parts: d.parts.clone(),
            lattice: (!d.is_rotation).then(|| d.lattice.unwrap_or([3, 3])),
            bezier: if d.is_rotation {
                None
            } else {
                d.author_control
                    .or_else(|| d.lattice.is_none().then_some([3, 3]))
            },
            rotation: d.is_rotation,
            axes: d.keyforms.axes.clone(),
            stored_locations,
        }
    }
}
impl LayerTree2D {
    pub fn set_warp_subdivision(
        &mut self,
        id: String,
        value: WarpSubdivision,
    ) -> Result<bool, String> {
        if !value.valid() || self.warp_info.get(&id).is_none_or(|r| r.rotation) {
            return Err("Invalid Warp subdivision or resource".into());
        }
        if self.warp_subdivision.get(&id).copied().unwrap_or_default() == value {
            return Ok(false);
        }
        if value == WarpSubdivision::default() {
            self.warp_subdivision.remove(&id);
        } else {
            self.warp_subdivision.insert(id, value);
        }
        Ok(true)
    }

    /// Include the authored ancestors of selected resources as they also drive the leaf.
    pub fn effective_warp_chain(&self, node: NodeId) -> Vec<String> {
        let mut result = vec![];
        for id in self.effective_deformers(node) {
            let mut cur = Some(id);
            for _ in 0..=self.warp_info.len() {
                let Some(id) = cur.take() else {
                    break;
                };
                if !result.contains(&id) {
                    result.push(id.clone());
                }
                cur = self.warp_info.get(&id).and_then(|r| r.parent.clone());
            }
        }
        result
    }
    pub fn effective_deformers(&self, node: NodeId) -> Vec<String> {
        let mut ids = vec![];
        for n in self
            .ancestor_chain(node)
            .into_iter()
            .filter_map(|id| self.node(id))
        {
            if let Some(d) = &n.capabilities.deformer {
                if matches!(
                    d.mode,
                    DeformerBindingMode::Override | DeformerBindingMode::Disabled
                ) {
                    ids.clear();
                }
                if d.mode != DeformerBindingMode::Disabled {
                    for id in &d.deformer_ids {
                        if !ids.contains(id) {
                            ids.push(id.clone());
                        }
                    }
                }
            }
        }
        ids
    }
}
