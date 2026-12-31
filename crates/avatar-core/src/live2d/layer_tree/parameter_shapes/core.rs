use super::super::{AnimationTarget, LayerNode, LayerTree2D, NodeId};
use crate::live2d::{
    Live2DParams,
    params::{PARAM_DEFINITIONS, param_def},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterSpec {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    #[serde(default)]
    pub imported: bool,
}
impl ParameterSpec {
    pub fn valid(&self) -> bool {
        !self.id.is_empty()
            && self.id.len() <= 128
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
            && !self.name.trim().is_empty()
            && self.name.len() <= 256
            && self.min.is_finite()
            && self.max.is_finite()
            && self.max > self.min
            && (self.max - self.min).is_finite()
            && self.default.is_finite()
            && (self.min..=self.max).contains(&self.default)
    }
}
/// Bindable control axes, separated by ownership rather than current node usage.
#[derive(Debug, Clone, Default)]
pub struct BindingParameterCatalog {
    pub engine: Vec<ParameterSpec>,
    pub model: Vec<ParameterSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterValue {
    pub target: AnimationTarget,
    pub value: f32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterForm {
    pub location: Vec<f32>,
    pub values: Vec<ParameterValue>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ParameterBinding {
    pub axes: Vec<String>,
    pub forms: Vec<ParameterForm>,
}

pub const MAX_AXES: usize = 8;
pub const MAX_FORMS: usize = 512;
pub const MAX_VALUES: usize = 2048;

pub fn same_location(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a == b)
}
pub fn allows_target(node: &LayerNode, target: &AnimationTarget) -> bool {
    use AnimationTarget::*;
    match target {
        TranslateX | TranslateY | Rotation | ScaleX | ScaleY | Opacity | Visible | DrawOrder
        | WarpStrength | MeshBendX | MeshBendY => true,
        VertexX(i) | VertexY(i) | BindVertexX(i) | BindVertexY(i) => {
            !node.is_group()
                && node
                    .capabilities
                    .mesh
                    .as_ref()
                    .is_some_and(|m| (*i as usize) < m.vertex_count)
        }
        _ => false,
    }
}
impl LayerTree2D {
    pub fn parameter_spec(&self, id: &str) -> Option<ParameterSpec> {
        if let Some(d) = param_def(id) {
            return (!d.read_only_physics).then(|| ParameterSpec {
                id: d.id.into(),
                name: d.label_zh.into(),
                min: d.min,
                max: d.max,
                default: d.default_value,
                imported: true,
            });
        }
        self.parameters.iter().find(|p| p.id == id).cloned()
    }
    pub fn initialize_parameters(&self, params: &mut Live2DParams) {
        for p in &self.parameters {
            let value = params.get_optional(&p.id).unwrap_or(p.default);
            params.set(&p.id, value.clamp(p.min, p.max));
        }
    }
    /// Only parameters actually declared or referenced by the model, not the complete tracking registry.
    pub fn parameter_catalog(&self) -> Vec<ParameterSpec> {
        let mut ids = std::collections::BTreeSet::new();
        ids.extend(self.parameters.iter().map(|p| p.id.clone()));
        for axes in self.deformer_parameters.values() {
            ids.extend(axes.iter().cloned());
        }
        for n in &self.nodes {
            if let Some(b) = &n.capabilities.parameter_binding {
                ids.extend(b.axes.iter().cloned());
            }
            for k in n.capabilities.local_warps.keyforms() {
                ids.extend(k.axes.iter().map(|a| a.parameter.clone()));
            }
            if let Some(a) = &n.capabilities.animation {
                for t in &a.tracks {
                    if let AnimationTarget::Parameter(id) = &t.target {
                        ids.insert(id.clone());
                    }
                }
            }
        }
        ids.iter()
            .filter_map(|id| self.parameter_spec(id))
            .collect()
    }
    /// Complete engine controls plus model-specific declarations/references.
    /// Read-only physics outputs remain excluded by parameter_spec.
    pub fn binding_parameter_catalog(&self) -> BindingParameterCatalog {
        BindingParameterCatalog {
            engine: PARAM_DEFINITIONS
                .iter()
                .filter_map(|def| self.parameter_spec(def.id))
                .collect(),
            model: self
                .parameter_catalog()
                .into_iter()
                .filter(|spec| param_def(&spec.id).is_none())
                .collect(),
        }
    }

    pub(super) fn related_parameter_nodes(&self, node: NodeId) -> Vec<NodeId> {
        let mut relevant = self.ancestor_chain(node);
        if self.node(node).is_some_and(|n| n.is_group()) {
            for leaf in self.subtree_leaves(node) {
                for id in self.ancestor_chain(leaf) {
                    if !relevant.contains(&id) {
                        relevant.push(id);
                    }
                }
            }
        }
        relevant
    }
    pub fn related_parameters(&self, node: NodeId) -> Vec<String> {
        let mut ids = vec![];
        let mut add = |id: &String| {
            if self.parameter_spec(id).is_some() && !ids.contains(id) {
                ids.push(id.clone());
            }
        };
        let relevant = self.related_parameter_nodes(node);
        for n in relevant.iter().filter_map(|&id| self.node(id)) {
            for rule in &n.flip_rules {
                add(&rule.param);
            }
            for k in n.capabilities.local_warps.keyforms() {
                for a in &k.axes {
                    add(&a.parameter);
                }
            }
            if let Some(b) = &n.capabilities.parameter_binding {
                for id in &b.axes {
                    add(id);
                }
            }
            if let Some(a) = &n.capabilities.animation {
                for t in &a.tracks {
                    if let AnimationTarget::Parameter(id) = &t.target {
                        add(id);
                    }
                }
            }
        }
        for def in relevant
            .into_iter()
            .flat_map(|id| self.effective_warp_chain(id))
        {
            if let Some(axes) = self.deformer_parameters.get(&def) {
                for id in axes {
                    add(id);
                }
            }
        }
        ids
    }
    pub fn related_key_values(&self, node: NodeId, param: &str) -> Vec<f32> {
        self.related_key_markers(node, param)
            .into_iter()
            .map(|marker| marker.value)
            .collect()
    }
    pub fn valid_parameter_binding(&self, node: &LayerNode, binding: &ParameterBinding) -> bool {
        let mut ids = std::collections::HashSet::new();
        if binding.axes.is_empty()
            || binding.axes.len() > MAX_AXES
            || binding.forms.len() > MAX_FORMS
            || binding
                .axes
                .iter()
                .any(|a| !ids.insert(a) || self.parameter_spec(a).is_none())
        {
            return false;
        }
        let specs: Vec<_> = binding
            .axes
            .iter()
            .filter_map(|a| self.parameter_spec(a))
            .collect();
        for (i, form) in binding.forms.iter().enumerate() {
            if form.location.len() != specs.len()
                || form.values.len() > MAX_VALUES
                || form
                    .location
                    .iter()
                    .zip(&specs)
                    .any(|(v, s)| !v.is_finite() || !(s.min..=s.max).contains(v))
                || binding.forms[..i]
                    .iter()
                    .any(|f| same_location(&f.location, &form.location))
            {
                return false;
            }
            let mut targets = std::collections::HashSet::new();
            if form.values.iter().any(|v| {
                !targets.insert(&v.target)
                    || !allows_target(node, &v.target)
                    || !v.value.is_finite()
                    || v.target.sanitize(v.value) != v.value
            }) {
                return false;
            }
        }
        true
    }
}
