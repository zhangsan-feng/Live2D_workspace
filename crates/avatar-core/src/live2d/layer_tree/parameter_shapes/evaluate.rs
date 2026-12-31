//! Local tensor-product keyform interpolation. Empty corners have neutral channel values.
use super::*;
use crate::live2d::{Live2DParams, layer_tree::AnimationTarget};

impl ParameterBinding {
    pub fn coordinate(
        &self,
        params: &Live2DParams,
        tree: &crate::live2d::layer_tree::LayerTree2D,
    ) -> Vec<f32> {
        self.axes
            .iter()
            .map(|id| {
                let spec = tree.parameter_spec(id);
                let value = params
                    .get_optional(id)
                    .unwrap_or_else(|| spec.as_ref().map_or(0.0, |s| s.default));
                spec.map_or(value, |s| value.clamp(s.min, s.max))
            })
            .collect()
    }
    pub fn sample(&self, at: &[f32]) -> Vec<ParameterValue> {
        if self.axes.is_empty() || at.len() != self.axes.len() || self.forms.is_empty() {
            return vec![];
        }
        let mut brackets = Vec::with_capacity(at.len());
        for (axis, &v) in at.iter().enumerate() {
            let lo = self
                .forms
                .iter()
                .map(|f| f.location[axis])
                .filter(|k| *k <= v)
                .max_by(f32::total_cmp);
            let hi = self
                .forms
                .iter()
                .map(|f| f.location[axis])
                .filter(|k| *k >= v)
                .min_by(f32::total_cmp);
            let (lo, hi) = match (lo, hi) {
                (Some(l), Some(h)) => (l, h),
                (Some(k), None) | (None, Some(k)) => (k, k),
                _ => return vec![],
            };
            let t = if lo == hi {
                0.0
            } else {
                ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
            };
            brackets.push((lo, hi, t));
        }
        let mut out: Vec<ParameterValue> = vec![];
        let mut indices = std::collections::HashMap::new();
        for f in &self.forms {
            let mut weight = 1.0;
            for (k, (lo, hi, t)) in f.location.iter().zip(&brackets) {
                weight *= if k == lo {
                    1.0 - t
                } else if k == hi {
                    *t
                } else {
                    0.0
                };
            }
            if weight <= 0.0 {
                continue;
            }
            for v in &f.values {
                let i = *indices.entry(&v.target).or_insert_with(|| {
                    out.push(ParameterValue {
                        target: v.target.clone(),
                        value: v.target.neutral(),
                    });
                    out.len() - 1
                });
                out[i].value += (v.value - v.target.neutral()) * weight;
            }
        }
        for v in &mut out {
            v.value = v.target.sanitize(v.value);
        }
        out
    }
    pub fn value_at(&self, at: &[f32], target: &AnimationTarget) -> f32 {
        self.sample(at)
            .into_iter()
            .find(|v| &v.target == target)
            .map_or(target.neutral(), |v| v.value)
    }
}
