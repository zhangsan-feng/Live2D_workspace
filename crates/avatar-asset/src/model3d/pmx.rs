use avatar_core::rig3d::{IkChain3D, IkLink3D};
use avatar_core::scene3d::{
    Bone3D, MAX_MODEL_VERTICES, MeshMaterial3D, MeshVertex3D, Model3D, SkinWeight3D, Vec3, add,
    unit,
};
use std::path::{Component, Path, PathBuf};
mod morphs;

struct Reader<'a> {
    bytes: &'a [u8],
    utf8: bool,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (head, tail) = self.bytes.split_at_checked(n).ok_or("Truncated PMX")?;
        self.bytes = tail;
        Ok(head)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16_le(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i32_le(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn count(&mut self, limit: usize) -> Result<usize, String> {
        let n = self.i32_le()?;
        usize::try_from(n)
            .ok()
            .filter(|n| *n <= limit)
            .ok_or("Invalid PMX count".into())
    }
    fn floats<const N: usize>(&mut self) -> Result<[f32; N], String> {
        let mut out = [0.; N];
        for x in &mut out {
            *x = f32::from_le_bytes(self.take(4)?.try_into().unwrap());
            if !x.is_finite() {
                return Err("Nonfinite PMX data".into());
            }
        }
        Ok(out)
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.count(16 * 1024 * 1024)?;
        let b = self.take(n)?;
        if self.utf8 {
            String::from_utf8(b.to_vec()).map_err(|e| e.to_string())
        } else {
            if n % 2 != 0 {
                return Err("Invalid PMX UTF-16 string".into());
            }
            let units: Vec<_> = b
                .chunks_exact(2)
                .map(|x| u16::from_le_bytes([x[0], x[1]]))
                .collect();
            String::from_utf16(&units).map_err(|e| e.to_string())
        }
    }
    fn index(&mut self, size: usize, signed: bool) -> Result<i64, String> {
        let b = self.take(size)?;
        Ok(match (size, signed) {
            (1, true) => b[0] as i8 as i64,
            (1, false) => b[0] as i64,
            (2, true) => i16::from_le_bytes(b.try_into().unwrap()) as i64,
            (2, false) => u16::from_le_bytes(b.try_into().unwrap()) as i64,
            (4, true) => i32::from_le_bytes(b.try_into().unwrap()) as i64,
            (4, false) => u32::from_le_bytes(b.try_into().unwrap()) as i64,
            _ => return Err("Invalid PMX index width".into()),
        })
    }
}

fn pmx_pos(p: [f32; 3]) -> Vec3 {
    [p[0] * 0.1, p[2] * 0.1, p[1] * 0.1]
}

fn texture_path(root: &Path, name: &str) -> Option<PathBuf> {
    let clean = name.replace('\\', "/");
    let relative = Path::new(&clean);
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(relative).canonicalize().ok()?;
    (path.starts_with(&root) && path.is_file()).then_some(path)
}

fn bone_slot(raw: i64) -> Option<u16> {
    usize::try_from(raw)
        .ok()
        .and_then(|v| u16::try_from(v).ok())
}

fn read_skin_weight(r: &mut Reader<'_>, bone_width: usize) -> Result<SkinWeight3D, String> {
    let kind = r.byte()?;
    let mut joints = [0u16; 4];
    let mut weights = [0.0f32; 4];
    match kind {
        0 => {
            if let Some(b0) = bone_slot(r.index(bone_width, true)?) {
                joints[0] = b0;
                weights[0] = 1.0;
            }
        }
        1 => {
            let b0 = r.index(bone_width, true)?;
            let b1 = r.index(bone_width, true)?;
            let [w0] = r.floats::<1>()?;
            let w0 = w0.clamp(0.0, 1.0);
            if let Some(j0) = bone_slot(b0) {
                joints[0] = j0;
                weights[0] = w0;
            }
            if let Some(j1) = bone_slot(b1) {
                joints[1] = j1;
                weights[1] = 1.0 - w0;
            }
        }
        2 | 4 => {
            let raw_b = [
                r.index(bone_width, true)?,
                r.index(bone_width, true)?,
                r.index(bone_width, true)?,
                r.index(bone_width, true)?,
            ];
            let raw_w = r.floats::<4>()?;
            for lane in 0..4 {
                if let Some(j) = bone_slot(raw_b[lane]) {
                    joints[lane] = j;
                    weights[lane] = raw_w[lane].max(0.0);
                }
            }
        }
        3 => {
            // SDEF: fall back cleanly to 2-bone linear weights, skipping C/R0/R1 vectors.
            let b0 = r.index(bone_width, true)?;
            let b1 = r.index(bone_width, true)?;
            let [w0] = r.floats::<1>()?;
            r.take(36)?;
            let w0 = w0.clamp(0.0, 1.0);
            if let Some(j0) = bone_slot(b0) {
                joints[0] = j0;
                weights[0] = w0;
            }
            if let Some(j1) = bone_slot(b1) {
                joints[1] = j1;
                weights[1] = 1.0 - w0;
            }
        }
        _ => return Err("Unsupported PMX vertex skin weight".into()),
    }
    r.take(4)?; // edge scale
    Ok(SkinWeight3D { joints, weights })
}

struct RawBone {
    name: String,
    name_en: String,
    head: Vec3,
    parent: Option<usize>,
    tail_bone: Option<usize>,
    tail_offset: Vec3,
}

fn parse_bones(
    r: &mut Reader<'_>,
    bone_width: usize,
) -> Result<(Vec<Bone3D>, Vec<IkChain3D>), String> {
    if r.bytes.len() < 4 {
        return Ok((Vec::new(), Vec::new()));
    }
    let count = r.count(65536)?;
    let mut raw = Vec::with_capacity(count);
    let mut ik = Vec::new();
    for goal in 0..count {
        let name = r.string()?;
        let name_en = r.string()?;
        let head = pmx_pos(r.floats::<3>()?);
        let parent_raw = r.index(bone_width, true)?;
        let parent = usize::try_from(parent_raw).ok();
        let _layer = r.i32_le()?;
        let flags = r.u16_le()?;

        let (tail_bone, tail_offset) = if (flags & 0x0001) != 0 {
            let idx = r.index(bone_width, true)?;
            (usize::try_from(idx).ok(), [0.0; 3])
        } else {
            (None, pmx_pos(r.floats::<3>()?))
        };

        if (flags & 0x0100) != 0 || (flags & 0x0200) != 0 {
            let _inherit_parent = r.index(bone_width, true)?;
            let _factor = r.floats::<1>()?;
        }
        if (flags & 0x0400) != 0 {
            let _fixed_axis = r.floats::<3>()?;
        }
        if (flags & 0x0800) != 0 {
            let _local_x = r.floats::<3>()?;
            let _local_z = r.floats::<3>()?;
        }
        if (flags & 0x2000) != 0 {
            let _ext_key = r.i32_le()?;
        }
        if (flags & 0x0020) != 0 {
            let target = r.index(bone_width, true)?;
            let loops = r.i32_le()?.clamp(0, 256) as u32;
            let [limit] = r.floats::<1>()?;
            let link_count = r.count(4096)?;
            let mut links = Vec::new();
            for _ in 0..link_count {
                let bone = r.index(bone_width, true)?;
                let limits = if r.byte()? != 0 {
                    let [ax, ay, az] = r.floats::<3>()?;
                    let [bx, by, bz] = r.floats::<3>()?;
                    Some(([-bx, -bz, -by], [-ax, -az, -ay]))
                } else {
                    None
                };
                if let Ok(bone) = usize::try_from(bone)
                    && bone < count
                    && bone != goal
                {
                    links.push(IkLink3D { bone, limits });
                }
            }
            if let Ok(effector) = usize::try_from(target)
                && effector < count
                && effector != goal
                && !links.is_empty()
            {
                ik.push(IkChain3D {
                    goal,
                    effector,
                    iterations: loops,
                    angle_limit: limit.abs().min(std::f32::consts::PI),
                    links,
                });
            }
        }

        raw.push(RawBone {
            name,
            name_en,
            head,
            parent,
            tail_bone,
            tail_offset,
        });
    }

    let bones = raw
        .iter()
        .map(|b| {
            let parent = b.parent.filter(|&p| p < raw.len());
            let tail = b
                .tail_bone
                .and_then(|ti| raw.get(ti).map(|tb| tb.head))
                .unwrap_or_else(|| add(b.head, b.tail_offset));
            Bone3D {
                name: b.name.clone(),
                name_en: b.name_en.clone(),
                parent,
                head: b.head,
                tail,
            }
        })
        .collect();
    Ok((bones, ik))
}

/// PMX is left-handed Y-up, normally in decimeter-like MMD units.
/// Convert to the right-handed Z-up stage at 0.1 world units per PMX unit.
pub(super) fn parse(name: String, bytes: &[u8], root: &Path) -> Result<Model3D, String> {
    let mut r = Reader { bytes, utf8: false };
    if r.take(4)? != b"PMX " {
        return Err("Invalid PMX magic".into());
    }
    let [version] = r.floats()?;
    if version != 2.0 && (version - 2.1).abs() > 0.0001 {
        return Err("Only PMX 2.0/2.1 supported".into());
    }
    let size = r.byte()? as usize;
    let h = r.take(size)?;
    if h.len() < 8 || h[0] > 1 || h[1] > 4 || h[2..8].iter().any(|n| !matches!(n, 1 | 2 | 4)) {
        return Err("Invalid PMX header".into());
    }
    r.utf8 = h[0] == 1;
    let (extra_uv, vertex_width, texture_width, bone_width) =
        (h[1] as usize, h[2] as usize, h[3] as usize, h[5] as usize);
    for _ in 0..4 {
        r.string()?;
    }
    let count = r.count(MAX_MODEL_VERTICES)?;
    let mut source = Vec::with_capacity(count);
    let mut source_weights = Vec::with_capacity(count);
    for _ in 0..count {
        let pos = pmx_pos(r.floats()?);
        let [nx, ny, nz] = r.floats()?;
        let uv = r.floats()?;
        r.take(extra_uv * 16)?;
        let sw = read_skin_weight(&mut r, bone_width)?;
        source.push(MeshVertex3D {
            position: pos,
            normal: unit([nx, nz, ny]),
            color: [1.; 3],
            uv,
        });
        source_weights.push(sw);
    }
    let count = r.count(MAX_MODEL_VERTICES)?;
    if count % 3 != 0 {
        return Err("Invalid PMX triangle count".into());
    }
    let mut indices = Vec::with_capacity(count);
    for _ in 0..count {
        let i = r.index(vertex_width, false)? as usize;
        if i >= source.len() {
            return Err("PMX vertex index out of bounds".into());
        }
        indices.push(i);
    }
    let count = r.count(65536)?;
    let mut textures = Vec::with_capacity(count);
    for _ in 0..count {
        textures.push(texture_path(root, &r.string()?));
    }
    let count = r.count(65536)?;
    let mut vertices = Vec::with_capacity(indices.len());
    let mut skin_weights = Vec::with_capacity(indices.len());
    let mut flat_sources = Vec::with_capacity(indices.len());
    let mut materials = Vec::new();
    let mut offset = 0usize;
    for mat_idx in 0..count {
        let mat_name_local = r.string()?;
        let mat_name_en = r.string()?;
        let mat_name = if !mat_name_local.trim().is_empty() {
            mat_name_local
        } else if !mat_name_en.trim().is_empty() {
            mat_name_en
        } else {
            format!("Material_{mat_idx}")
        };
        let diffuse: [f32; 4] = r.floats()?;
        r.take(12 + 4 + 12 + 1 + 16 + 4)?; // specular, ambient, flags, edge
        let texture = r.index(texture_width, true)?;
        r.index(texture_width, true)?; // sphere map
        r.byte()?; // sphere blend
        match r.byte()? {
            0 => {
                r.index(texture_width, true)?;
            }
            1 => {
                r.byte()?;
            }
            _ => return Err("Invalid PMX toon flag".into()),
        }
        r.string()?; // memo
        let length = r.count(indices.len())?;
        let end = offset
            .checked_add(length)
            .filter(|n| *n <= indices.len())
            .ok_or("PMX material range overflow")?;
        if length % 3 != 0 {
            return Err("Invalid PMX material triangles".into());
        }
        if diffuse[3] > 0.01 && length > 0 {
            let start = vertices.len() as u32;
            for triangle in indices[offset..end].chunks_exact(3) {
                // Reflection changes handedness, so reverse winding.
                for i in [triangle[0], triangle[2], triangle[1]] {
                    let mut v = source[i];
                    v.color = [diffuse[0], diffuse[1], diffuse[2]].map(|x| x.clamp(0., 1.));
                    vertices.push(v);
                    skin_weights.push(source_weights[i]);
                    flat_sources.push(i);
                }
            }
            let albedo = usize::try_from(texture)
                .ok()
                .and_then(|i| textures.get(i))
                .cloned()
                .flatten();
            materials.push(MeshMaterial3D {
                name: mat_name,
                vertices: start..vertices.len() as u32,
                albedo,
                diffuse,
            });
        }
        offset = end;
    }
    if offset != indices.len() {
        return Err("Incomplete PMX material ranges".into());
    }
    let (bones, ik_chains) = parse_bones(&mut r, bone_width)?;
    let morphs = morphs::parse(
        &mut r,
        [
            vertex_width,
            bone_width,
            h[4] as usize,
            h[6] as usize,
            h[7] as usize,
        ],
        source.len(),
        &flat_sources,
    )?;
    let final_weights = if bones.is_empty() {
        Vec::new()
    } else {
        skin_weights
    };
    let mut model = Model3D::with_skeleton(name, vertices, materials, bones, final_weights)?;
    model.ik_chains = ik_chains;
    model.morphs = morphs;
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_core::scene3d::{evaluate_skeleton, skin_model_vertices};
    use std::collections::HashMap;

    #[test]
    fn invalid_headers_are_rejected() {
        assert!(parse("bad".into(), b"PMX ", Path::new(".")).is_err());
        assert!(parse("bad".into(), b"not a PMX", Path::new(".")).is_err());
    }

    #[test]
    fn load_local_daniya_pmx_bones_materials_and_skinning() {
        fn visit(path: &Path, found: &mut usize) {
            let Ok(entries) = std::fs::read_dir(path) else {
                return;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    visit(&p, found);
                } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pmx")) {
                    let model = crate::model3d::load_model(&p).unwrap();
                    assert!(!model.vertices.is_empty());
                    assert!(model.materials.iter().any(|m| m.albedo.is_some()));
                    assert!(
                        !model.bones.is_empty(),
                        "Expected PMX bones in {}",
                        model.name
                    );
                    assert!(!model.ik_chains.is_empty(), "PMX IK chains not imported");
                    assert!(
                        model.morphs.iter().any(|m| matches!(
                            m.effect,
                            avatar_core::rig3d::MorphEffect3D::Vertex(_)
                        )),
                        "PMX vertex morphs not imported"
                    );
                    assert_eq!(model.skin_weights.len(), model.vertices.len());
                    let maps: std::collections::HashSet<_> = model
                        .materials
                        .iter()
                        .filter_map(|m| m.albedo.as_ref())
                        .collect();
                    for map in maps {
                        let asset = crate::texture::load_model_albedo(map).unwrap();
                        assert!(asset.is_valid());
                        assert_eq!(asset.color_space, crate::ColorSpace::Srgb);
                    }
                    // Verify posing a real bone produces finite displaced vertices.
                    let head_idx = model
                        .bones
                        .iter()
                        .position(|b| {
                            b.name.contains("頭")
                                || b.name.contains("头")
                                || b.name_en.eq_ignore_ascii_case("head")
                        })
                        .unwrap_or(0);
                    let mut pose = HashMap::new();
                    pose.insert(head_idx, [15.0, 20.0, 0.0]);
                    let posed = evaluate_skeleton(&model.bones, &pose);
                    let skinned = skin_model_vertices(&model, &posed);
                    assert_eq!(skinned.len(), model.vertices.len());
                    assert!(
                        skinned
                            .iter()
                            .all(|v| v.position.iter().all(|x| x.is_finite()))
                    );
                    eprintln!(
                        "Daniya PMX OK -> {}: {} tris, {} mats, {} bones (head_idx={})",
                        model.name,
                        model.vertices.len() / 3,
                        model.materials.len(),
                        model.bones.len(),
                        head_idx
                    );
                    *found += 1;
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/3D/Daniya_MMD");
        let mut found = 0;
        visit(&root, &mut found);
        if root.is_dir() {
            assert!(found >= 2, "Expected both Daniya red & blue PMX models");
        }
    }
}
