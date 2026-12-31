//! Read-only parameter marker projection, preserving the owner of each key value.
use super::super::{LayerTree2D, NodeId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterKeySource {
    Grid {
        node: NodeId,
        node_name: String,
        grid: u32,
        name: String,
        enabled: bool,
    },
    NodeShape {
        node: NodeId,
        name: String,
    },
    FlipRule {
        node: NodeId,
        name: String,
    },
    ImportedDeformer {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParameterKeyMarker {
    pub value: f32,
    pub sources: Vec<ParameterKeySource>,
}

impl LayerTree2D {
    pub fn related_key_markers(&self, node: NodeId, param: &str) -> Vec<ParameterKeyMarker> {
        let mut entries = Vec::new();
        let related = self.related_parameter_nodes(node);
        for n in related.iter().filter_map(|&id| self.node(id)) {
            for grid in &n.capabilities.local_warps.0 {
                if let Some(axis) = grid
                    .warp
                    .keyforms
                    .as_ref()
                    .and_then(|keys| keys.axes.iter().find(|axis| axis.parameter == param))
                {
                    entries.extend(axis.knots.iter().map(|&value| {
                        (
                            value,
                            ParameterKeySource::Grid {
                                node: n.id,
                                node_name: n.name.clone(),
                                grid: grid.id,
                                name: grid.name.clone(),
                                enabled: grid.warp.enabled,
                            },
                        )
                    }));
                }
            }
            entries.extend(
                n.flip_rules
                    .iter()
                    .filter(|rule| rule.param == param)
                    .map(|rule| {
                        (
                            rule.threshold,
                            ParameterKeySource::FlipRule {
                                node: n.id,
                                name: n.name.clone(),
                            },
                        )
                    }),
            );
            if let Some(binding) = &n.capabilities.parameter_binding {
                if let Some(i) = binding.axes.iter().position(|id| id == param) {
                    entries.extend(
                        binding
                            .forms
                            .iter()
                            .filter_map(|form| form.location.get(i))
                            .map(|&value| {
                                (
                                    value,
                                    ParameterKeySource::NodeShape {
                                        node: n.id,
                                        name: n.name.clone(),
                                    },
                                )
                            }),
                    );
                }
            }
        }
        let deformers: std::collections::BTreeSet<_> = related
            .into_iter()
            .flat_map(|id| self.effective_warp_chain(id))
            .collect();
        for id in deformers {
            if let Some(values) = self
                .deformer_parameter_keys
                .get(&id)
                .and_then(|keys| keys.get(param))
            {
                entries.extend(values.iter().map(|&value| {
                    (
                        value,
                        ParameterKeySource::ImportedDeformer { id: id.clone() },
                    )
                }));
            }
        }
        entries.retain(|(value, _)| value.is_finite());
        entries.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut markers: Vec<ParameterKeyMarker> = Vec::new();
        for (value, source) in entries {
            if let Some(marker) = markers.last_mut().filter(|marker| marker.value == value) {
                if !marker.sources.contains(&source) {
                    marker.sources.push(source);
                }
            } else {
                markers.push(ParameterKeyMarker {
                    value,
                    sources: vec![source],
                });
            }
        }
        markers
    }
}
