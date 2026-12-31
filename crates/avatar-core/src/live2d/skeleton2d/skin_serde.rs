//! Compact, backward-compatible serialization for `LayerSkin`.
//! Rigid single-bone layers serialize as `{"rigid": bone}` instead of 256 identical 4-slot cells,
//! and multi-bone layers omit zero-weight slots while still decoding legacy `points` payloads.
use super::core::{Influence, LayerSkin, PAINT_GRID, WeightPoint};
use super::evaluation::MeshVertexSkin;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Serialize)]
struct CompactRigid<'a> {
    rigid: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    vertices: &'a Option<MeshVertexSkin>,
}

#[derive(Serialize)]
struct CompactGrid<'a> {
    grid: Vec<Vec<(usize, f32)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vertices: &'a Option<MeshVertexSkin>,
}

#[derive(Deserialize)]
struct RawLayerSkin {
    #[serde(default)]
    rigid: Option<usize>,
    #[serde(default)]
    grid: Option<Vec<Vec<(usize, f32)>>>,
    #[serde(default)]
    points: Option<Vec<WeightPoint>>,
    #[serde(default)]
    vertices: Option<MeshVertexSkin>,
}

fn detect_rigid_bone(points: &[WeightPoint]) -> Option<usize> {
    if points.len() != PAINT_GRID * PAINT_GRID {
        return None;
    }
    let first = points[0];
    let bone = first[0].bone;
    if (first[0].weight - 1.0).abs() > 1e-5 {
        return None;
    }
    if first[1..].iter().any(|w| w.weight > 1e-5) {
        return None;
    }
    for wp in &points[1..] {
        if wp[0].bone != bone
            || (wp[0].weight - 1.0).abs() > 1e-5
            || wp[1..].iter().any(|w| w.weight > 1e-5)
        {
            return None;
        }
    }
    Some(bone)
}

impl Serialize for LayerSkin {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(bone) = detect_rigid_bone(&self.points) {
            return CompactRigid {
                rigid: bone,
                vertices: &self.vertices,
            }
            .serialize(serializer);
        }
        let grid: Vec<Vec<(usize, f32)>> = self
            .points
            .iter()
            .map(|wp| {
                wp.iter()
                    .filter(|w| w.weight > 1e-5)
                    .map(|w| (w.bone, (w.weight * 10000.0).round() / 10000.0))
                    .collect()
            })
            .collect();
        CompactGrid {
            grid,
            vertices: &self.vertices,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LayerSkin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawLayerSkin::deserialize(deserializer)?;
        if let Some(bone) = raw.rigid {
            let mut skin = LayerSkin::rigid(bone);
            skin.vertices = raw.vertices;
            return Ok(skin);
        }
        if let Some(grid) = raw.grid {
            let points = grid
                .into_iter()
                .map(|cell| {
                    let mut wp = WeightPoint::default();
                    for (slot, (bone, weight)) in cell.into_iter().take(4).enumerate() {
                        wp[slot] = Influence { bone, weight };
                    }
                    wp
                })
                .collect();
            return Ok(LayerSkin {
                points,
                vertices: raw.vertices,
            });
        }
        Ok(LayerSkin {
            points: raw.points.unwrap_or_default(),
            vertices: raw.vertices,
        })
    }
}
