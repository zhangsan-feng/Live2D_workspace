//! Parameter-controlled local lattice deltas: a bounded tensor of independent key shapes.
use super::{LayerTree2D, local_warp::LocalWarp};
use crate::live2d::Live2DParams;
use serde::{Deserialize, Serialize};

pub const MAX_WARP_AXES: usize = 3;
const MAX_WARP_FORMS: usize = 512;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarpAxis {
    pub parameter: String,
    pub knots: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WarpKeyforms {
    pub axes: Vec<WarpAxis>,
    /// Dense tensor (last axis varies fastest); each cell stores model-space deltas.
    pub forms: Vec<Vec<[f32; 2]>>,
}

impl WarpKeyforms {
    pub fn valid(&self, count: usize) -> bool {
        if self.axes.is_empty()
            || self.axes.len() > MAX_WARP_AXES
            || self.forms.len() > MAX_WARP_FORMS
        {
            return false;
        }
        let mut ids = std::collections::HashSet::new();
        let mut product = 1usize;
        for axis in &self.axes {
            if !ids.insert(&axis.parameter)
                || axis.parameter.is_empty()
                || axis.knots.len() < 2
                || axis.knots.len() > MAX_WARP_FORMS
                || !axis.knots.iter().all(|v| v.is_finite())
                || !axis.knots.windows(2).all(|w| w[0] < w[1])
            {
                return false;
            }
            let Some(n) = product
                .checked_mul(axis.knots.len())
                .filter(|n| *n <= MAX_WARP_FORMS)
            else {
                return false;
            };
            product = n;
        }
        product == self.forms.len()
            && self.forms.iter().all(|f| {
                f.len() == count
                    && f.iter()
                        .flatten()
                        .all(|v| v.is_finite() && v.abs() <= 10000.0)
            })
    }

    pub fn valid_for_tree(&self, tree: &LayerTree2D) -> bool {
        self.axes.iter().all(|axis| {
            tree.parameter_spec(&axis.parameter)
                .is_some_and(|p| axis.knots.iter().all(|v| (p.min..=p.max).contains(v)))
        })
    }

    pub fn coordinate(&self, tree: &LayerTree2D, params: &Live2DParams) -> Vec<f32> {
        self.axes
            .iter()
            .map(|axis| {
                let value = tree.parameter_spec(&axis.parameter).map_or(0.0, |p| {
                    params.get_optional(&axis.parameter).unwrap_or(p.default)
                });
                value.clamp(axis.knots[0], axis.knots[axis.knots.len() - 1])
            })
            .collect()
    }

    pub fn add_axis(&mut self, tree: &LayerTree2D, id: &str, count: usize) -> Result<(), String> {
        if self.axes.len() >= MAX_WARP_AXES || self.axes.iter().any(|a| a.parameter == id) {
            return Err("最多关联三个不同参数".into());
        }
        let p = tree.parameter_spec(id).ok_or("未知参数")?;
        let mut knots = vec![p.min, p.default, p.max];
        knots.sort_by(f32::total_cmp);
        knots.dedup();
        let old = if self.forms.is_empty() {
            vec![vec![[0.0; 2]; count]]
        } else {
            self.forms.clone()
        };
        if old.len() * knots.len() > MAX_WARP_FORMS {
            return Err("网格关键形状数量已达上限".into());
        }
        self.forms = old
            .into_iter()
            .flat_map(|f| std::iter::repeat_n(f, knots.len()))
            .collect();
        self.axes.push(WarpAxis {
            parameter: id.into(),
            knots,
        });
        Ok(())
    }

    pub fn new(tree: &LayerTree2D, ids: &[String], count: usize) -> Result<Self, String> {
        let mut keys = Self {
            axes: vec![],
            forms: vec![],
        };
        for id in ids {
            keys.add_axis(tree, id, count)?;
        }
        if !keys.valid(count) {
            return Err("请选择关联参数".into());
        }
        Ok(keys)
    }

    /// Evaluate multilinear shape deltas using only the surrounding tensor corners.
    pub fn sample(&self, at: &[f32], count: usize) -> Vec<[f32; 2]> {
        let mut out = vec![[0.0; 2]; count];
        if at.len() != self.axes.len() || self.forms.is_empty() {
            return out;
        }
        let mut corners = vec![(0usize, 1.0f32)];
        for (axis, &value) in self.axes.iter().zip(at) {
            let hi = axis
                .knots
                .partition_point(|v| *v < value)
                .min(axis.knots.len() - 1);
            let lo = if axis.knots[hi] <= value || hi == 0 {
                hi
            } else {
                hi - 1
            };
            let t = if lo == hi {
                0.0
            } else {
                ((value - axis.knots[lo]) / (axis.knots[hi] - axis.knots[lo])).clamp(0.0, 1.0)
            };
            let mut next = Vec::with_capacity(corners.len() * 2);
            for (index, weight) in corners {
                next.push((index * axis.knots.len() + lo, weight * (1.0 - t)));
                if hi != lo {
                    next.push((index * axis.knots.len() + hi, weight * t));
                }
            }
            corners = next;
        }
        for (i, weight) in corners {
            if weight == 0.0 {
                continue;
            }
            if let Some(form) = self.forms.get(i) {
                for (dst, src) in out.iter_mut().zip(form) {
                    for k in 0..2 {
                        dst[k] += src[k] * weight;
                    }
                }
            }
        }
        out
    }

    /// Insert a coordinate without changing any previously interpolated shape.
    /// Newly introduced tensor slices are sampled from the old field before editing.
    pub fn ensure_key(&mut self, at: &[f32], count: usize) -> Result<usize, String> {
        if at.len() != self.axes.len() || !at.iter().all(|v| v.is_finite()) {
            return Err("无效关键点位置".into());
        }
        let mut next_axes = self.axes.clone();
        let mut index = 0usize;
        for (axis, &v) in next_axes.iter_mut().zip(at) {
            if !(axis.knots[0]..=axis.knots[axis.knots.len() - 1]).contains(&v) {
                return Err("关键点超出参数范围".into());
            }
            let i = axis.knots.partition_point(|k| *k < v);
            if axis.knots.get(i) != Some(&v) {
                axis.knots.insert(i, v);
            }
            index = index * axis.knots.len() + i;
        }
        let total = next_axes.iter().map(|a| a.knots.len()).product::<usize>();
        if total > MAX_WARP_FORMS {
            return Err("网格关键形状已达 512 个，请使用已有关键点".into());
        }
        if next_axes != self.axes {
            let mut forms = Vec::with_capacity(total);
            for i in 0..total {
                let mut rem = i;
                let mut location = vec![0.0; next_axes.len()];
                for (j, axis) in next_axes.iter().enumerate().rev() {
                    location[j] = axis.knots[rem % axis.knots.len()];
                    rem /= axis.knots.len();
                }
                forms.push(self.sample(&location, count));
            }
            self.axes = next_axes;
            self.forms = forms;
        }
        Ok(index)
    }

    pub fn resized(&self, from: [usize; 2], to: [usize; 2]) -> Option<Self> {
        let mut next = self.clone();
        for form in &mut next.forms {
            let grid = LocalWarp {
                size: from,
                offsets: std::mem::take(form),
                enabled: true,
                keyforms: None,
            };
            *form = grid.resized(to)?.offsets;
        }
        Some(next)
    }
}

impl LayerTree2D {
    /// Prefer explicit node axes, otherwise the node's related angle controls.
    pub fn suggested_warp_axes(&self, node: super::NodeId) -> Vec<String> {
        let explicit = self
            .node(node)
            .and_then(|n| n.capabilities.parameter_binding.as_ref());
        if let Some(binding) = explicit {
            if !binding.axes.is_empty() && binding.axes.len() <= MAX_WARP_AXES {
                return binding.axes.clone();
            }
        }
        let related = self.related_parameters(node);
        related
            .into_iter()
            .filter(|id| matches!(id.as_str(), "ParamAngleX" | "ParamAngleY" | "ParamAngleZ"))
            .take(MAX_WARP_AXES)
            .collect()
    }
}
