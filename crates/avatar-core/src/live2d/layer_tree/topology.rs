//! Editable render topology remaps the original animated mesh without invalidating source keyforms or skin weights.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopologyVertex {
    pub source: Vec<(u32, f32)>,
    pub offset: [f32; 2],
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshTopology {
    pub source_count: usize,
    pub vertices: Vec<TopologyVertex>,
    pub triangles: Vec<[u32; 3]>,
}
impl MeshTopology {
    pub fn from_source(count: usize, indices: &[u16]) -> Self {
        Self {
            source_count: count,
            vertices: (0..count)
                .map(|i| TopologyVertex {
                    source: vec![(i as u32, 1.0)],
                    offset: [0.0; 2],
                })
                .collect(),
            triangles: indices
                .chunks_exact(3)
                .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
                .collect(),
        }
    }
    pub fn valid(&self) -> bool {
        self.source_count > 0
            && self.vertices.len() <= 100_000
            && self.triangles.len() <= 200_000
            && !self.vertices.is_empty()
            && self.vertices.iter().all(|v| {
                !v.source.is_empty()
                    && v.source.len() <= self.source_count
                    && v.source.iter().all(|(i, w)| {
                        (*i as usize) < self.source_count && w.is_finite() && *w >= 0.0
                    })
                    && (v.source.iter().map(|(_, w)| w).sum::<f32>() - 1.0).abs() < 0.001
                    && v.offset.iter().all(|v| v.is_finite() && v.abs() <= 10000.0)
            })
            && !self.triangles.is_empty()
            && self.triangles.iter().all(|t| {
                t[0] != t[1]
                    && t[1] != t[2]
                    && t[0] != t[2]
                    && t.iter().all(|&i| (i as usize) < self.vertices.len())
            })
    }
    pub fn split(&mut self, index: usize) -> Result<(), String> {
        let t = *self.triangles.get(index).ok_or("Unknown triangle")?;
        let mut source = BTreeMap::<u32, f32>::new();
        let mut offset = [0.0; 2];
        for i in t {
            let v = &self.vertices[i as usize];
            for &(id, w) in &v.source {
                *source.entry(id).or_default() += w / 3.0;
            }
            for k in 0..2 {
                offset[k] += v.offset[k] / 3.0;
            }
        }
        let index_new = self.vertices.len() as u32;
        self.vertices.push(TopologyVertex {
            source: source.into_iter().collect(),
            offset,
        });
        self.triangles[index] = [t[0], t[1], index_new];
        self.triangles
            .extend([[t[1], t[2], index_new], [t[2], t[0], index_new]]);
        Ok(())
    }
    pub fn remove_vertex(&mut self, index: usize) -> Result<(), String> {
        if index >= self.vertices.len() {
            return Err("Unknown vertex".into());
        }
        self.vertices.remove(index);
        self.triangles.retain(|t| !t.contains(&(index as u32)));
        for t in &mut self.triangles {
            for v in t {
                if *v as usize > index {
                    *v -= 1;
                }
            }
        }
        if !self.valid() {
            return Err("Cannot remove all triangles".into());
        }
        Ok(())
    }
}
