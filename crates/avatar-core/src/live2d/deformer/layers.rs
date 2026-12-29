use super::{Live2DDrawItem, RuntimePart};
use crate::live2d::head_turn::LayerShift;
use std::collections::HashMap;

struct Group {
    rule: LayerShift,
    active: Option<bool>,
}

pub(super) struct Layers {
    groups: Vec<Group>,
    indices: Vec<Option<usize>>,
    keys: Vec<f32>,
}

impl Layers {
    pub fn new(parts: &[RuntimePart]) -> Self {
        let mut groups = Vec::new();
        let mut names = HashMap::new();
        let indices = parts
            .iter()
            .map(|part| {
                let rule = part.meta.turn.layer.as_ref()?;
                if let Some(name) = &rule.group {
                    if let Some(&index) = names.get(name) {
                        return Some(index);
                    }
                    names.insert(name, groups.len());
                }
                groups.push(Group {
                    rule: rule.clone(),
                    active: None,
                });
                Some(groups.len() - 1)
            })
            .collect();
        Self {
            groups,
            indices,
            keys: vec![0.; parts.len()],
        }
    }

    pub fn is_dynamic(&self) -> bool {
        !self.groups.is_empty()
    }

    pub fn reset(&mut self) {
        for group in &mut self.groups {
            group.active = None;
        }
    }

    pub fn update(&mut self, yaw: f32, parts: &[RuntimePart]) {
        if self.groups.is_empty() {
            return;
        }
        for group in &mut self.groups {
            let rule = &group.rule;
            let distance = yaw * rule.direction - rule.threshold;
            group.active = Some(match group.active {
                Some(true) => distance >= -rule.hysteresis,
                Some(false) => distance > rule.hysteresis,
                None => distance >= 0.,
            });
        }
        for (i, part) in parts.iter().enumerate() {
            let shift = self.indices[i].map_or(0., |index| {
                let group = &self.groups[index];
                if group.active == Some(true) {
                    group.rule.shift
                } else {
                    0.
                }
            });
            self.keys[i] = part.meta.z_index + shift;
        }
    }

    pub fn sort(&self, items: &mut [Live2DDrawItem]) {
        if !self.groups.is_empty() {
            items.sort_by(|a, b| self.keys[a.part_index].total_cmp(&self.keys[b.part_index]));
        }
    }
}
