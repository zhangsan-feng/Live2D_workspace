//! GLB / VRM static triangle extraction; no skin deformation or texture sampling.
use super::z_up;
use avatar_core::scene3d::{MAX_MODEL_VERTICES, MeshVertex3D, Model3D, Vec3, cross, sub, unit};
use serde_json::Value;
type Mat = [[f32; 4]; 4];
const ID: Mat = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
fn number(v: &Value, key: &str) -> Result<usize, String> {
    v[key]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("Missing/invalid {key}"))
}
fn optional(v: &Value, key: &str, default: usize) -> Result<usize, String> {
    if v[key].is_null() {
        Ok(default)
    } else {
        number(v, key)
    }
}
fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    v[key].as_array().ok_or_else(|| format!("Missing {key}"))
}
fn element<'a>(v: &'a Value, key: &str, index: usize) -> Result<&'a Value, String> {
    array(v, key)?
        .get(index)
        .ok_or_else(|| format!("Invalid {key} index"))
}
fn floats<const N: usize>(v: &Value, default: [f32; N]) -> Result<[f32; N], String> {
    if v.is_null() {
        return Ok(default);
    }
    let a = v
        .as_array()
        .filter(|a| a.len() == N)
        .ok_or("Invalid transform/vector")?;
    let mut out = [0.; N];
    for (dst, src) in out.iter_mut().zip(a) {
        *dst = src.as_f64().ok_or("Invalid number")? as f32;
        if !dst.is_finite() {
            return Err("Nonfinite number".into());
        }
    }
    Ok(out)
}
fn multiply(a: Mat, b: Mat) -> Mat {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}
fn transform(m: Mat, p: Vec3) -> Vec3 {
    std::array::from_fn(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r])
}
fn local(node: &Value) -> Result<Mat, String> {
    if !node["matrix"].is_null() {
        let m = floats(&node["matrix"], [0.; 16])?;
        return Ok(std::array::from_fn(|c| {
            std::array::from_fn(|r| m[c * 4 + r])
        }));
    }
    let [x, y, z, w] = floats(&node["rotation"], [0., 0., 0., 1.])?;
    let s = floats(&node["scale"], [1.; 3])?;
    let t = floats(&node["translation"], [0.; 3])?;
    Ok([
        [
            (1. - 2. * (y * y + z * z)) * s[0],
            2. * (x * y + z * w) * s[0],
            2. * (x * z - y * w) * s[0],
            0.,
        ],
        [
            2. * (x * y - z * w) * s[1],
            (1. - 2. * (x * x + z * z)) * s[1],
            2. * (y * z + x * w) * s[1],
            0.,
        ],
        [
            2. * (x * z + y * w) * s[2],
            2. * (y * z - x * w) * s[2],
            (1. - 2. * (x * x + y * y)) * s[2],
            0.,
        ],
        [t[0], t[1], t[2], 1.],
    ])
}
fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let end = offset.checked_add(4).ok_or("Offset overflow")?;
    Ok(u32::from_le_bytes(
        bytes
            .get(offset..end)
            .ok_or("Truncated GLB")?
            .try_into()
            .unwrap(),
    ))
}
struct Accessor<'a> {
    bytes: &'a [u8],
    start: usize,
    stride: usize,
    count: usize,
    width: usize,
    component: usize,
}
impl<'a> Accessor<'a> {
    fn new(root: &Value, bin: &'a [u8], id: usize, kind: &str) -> Result<Self, String> {
        let a = element(root, "accessors", id)?;
        if a["type"] != kind || !a["sparse"].is_null() {
            return Err("Unsupported accessor type or sparse accessor".into());
        }
        let component = number(a, "componentType")?;
        let width = match (kind, component) {
            ("VEC3", 5126) => 12,
            ("SCALAR", 5121) => 1,
            ("SCALAR", 5123) => 2,
            ("SCALAR", 5125) => 4,
            _ => return Err("Unsupported accessor component".into()),
        };
        let view = element(root, "bufferViews", number(a, "bufferView")?)?;
        if optional(view, "buffer", 0)? != 0 {
            return Err("External buffers not supported".into());
        }
        let start = optional(view, "byteOffset", 0)?;
        let end = start
            .checked_add(number(view, "byteLength")?)
            .ok_or("Buffer overflow")?;
        let bytes = bin.get(start..end).ok_or("Buffer view outside GLB")?;
        let start = optional(a, "byteOffset", 0)?;
        let stride = optional(view, "byteStride", width)?;
        let count = number(a, "count")?;
        if stride < width || count > MAX_MODEL_VERTICES {
            return Err("Unsupported accessor stride or size".into());
        }
        let last = count
            .saturating_sub(1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(start))
            .and_then(|n| n.checked_add(width))
            .ok_or("Accessor overflow")?;
        if count > 0 && last > bytes.len() {
            return Err("Accessor outside buffer view".into());
        }
        Ok(Self {
            bytes,
            start,
            stride,
            count,
            width,
            component,
        })
    }
    fn item(&self, i: usize) -> Result<&[u8], String> {
        if i >= self.count {
            return Err("Vertex index out of range".into());
        }
        let p = self.start + i * self.stride;
        Ok(&self.bytes[p..p + self.width])
    }
    fn pos(&self, i: usize) -> Result<Vec3, String> {
        let p = self.item(i)?;
        Ok(std::array::from_fn(|n| {
            f32::from_le_bytes(p[n * 4..n * 4 + 4].try_into().unwrap())
        }))
    }
    fn index(&self, i: usize) -> Result<usize, String> {
        let p = self.item(i)?;
        Ok(match self.component {
            5121 => p[0] as usize,
            5123 => u16::from_le_bytes(p.try_into().unwrap()) as usize,
            _ => u32::from_le_bytes(p.try_into().unwrap()) as usize,
        })
    }
}
fn mesh(
    root: &Value,
    bin: &[u8],
    id: usize,
    m: Mat,
    out: &mut Vec<MeshVertex3D>,
) -> Result<(), String> {
    for p in array(element(root, "meshes", id)?, "primitives")? {
        if optional(p, "mode", 4)? != 4 {
            return Err("Only triangle-list primitives supported".into());
        }
        let pos = Accessor::new(root, bin, number(&p["attributes"], "POSITION")?, "VEC3")?;
        let idx = if p["indices"].is_null() {
            None
        } else {
            Some(Accessor::new(root, bin, number(p, "indices")?, "SCALAR")?)
        };
        let count = idx.as_ref().map_or(pos.count, |i| i.count);
        if count % 3 != 0 || out.len() + count > MAX_MODEL_VERTICES {
            return Err("Invalid or oversized triangle list".into());
        }
        let color = if p["material"].is_null() {
            [0.56, 0.58, 0.62]
        } else {
            let mat = element(root, "materials", number(p, "material")?)?;
            let c = floats(&mat["pbrMetallicRoughness"]["baseColorFactor"], [1.; 4])?;
            [c[0].clamp(0., 1.), c[1].clamp(0., 1.), c[2].clamp(0., 1.)]
        };
        for i in (0..count).step_by(3) {
            let mut points = [[0.; 3]; 3];
            for (j, v) in points.iter_mut().enumerate() {
                let vi = match &idx {
                    Some(a) => a.index(i + j)?,
                    None => i + j,
                };
                *v = z_up(transform(m, pos.pos(vi)?));
            }
            let normal = unit(cross(sub(points[1], points[0]), sub(points[2], points[0])));
            for position in points {
                out.push(MeshVertex3D {
                    position,
                    normal,
                    color,
                    uv: [0.; 2],
                });
            }
        }
    }
    Ok(())
}
fn node(
    root: &Value,
    bin: &[u8],
    id: usize,
    parent: Mat,
    stack: &mut Vec<usize>,
    out: &mut Vec<MeshVertex3D>,
) -> Result<(), String> {
    if stack.len() > 128 || stack.contains(&id) {
        return Err("Invalid node hierarchy".into());
    }
    stack.push(id);
    let n = element(root, "nodes", id)?;
    let m = multiply(parent, local(n)?);
    if !n["mesh"].is_null() {
        mesh(root, bin, number(n, "mesh")?, m, out)?;
    }
    if let Some(children) = n["children"].as_array() {
        for c in children {
            node(
                root,
                bin,
                c.as_u64().ok_or("Invalid child")? as usize,
                m,
                stack,
                out,
            )?;
        }
    }
    stack.pop();
    Ok(())
}
pub(super) fn parse(name: String, bytes: &[u8]) -> Result<Model3D, String> {
    if bytes.get(..4) != Some(b"glTF")
        || u32_at(bytes, 4)? != 2
        || u32_at(bytes, 8)? as usize != bytes.len()
    {
        return Err("Expected a GLB 2.0 file".into());
    }
    let mut json = None;
    let mut bin = None;
    let mut offset = 12usize;
    while offset < bytes.len() {
        let len = u32_at(bytes, offset)? as usize;
        let kind = u32_at(bytes, offset + 4)?;
        let start = offset + 8;
        let end = start.checked_add(len).ok_or("GLB chunk overflow")?;
        let chunk = bytes.get(start..end).ok_or("Truncated GLB chunk")?;
        match kind {
            0x4e4f534a => json = Some(chunk),
            0x004e4942 => bin = Some(chunk),
            _ => {}
        }
        offset = end;
    }
    let root: Value =
        serde_json::from_slice(json.ok_or("Missing GLB JSON")?).map_err(|e| e.to_string())?;
    let bin = bin.ok_or("Missing GLB binary buffer")?;
    let scene = element(&root, "scenes", optional(&root, "scene", 0)?)?;
    let mut out = Vec::new();
    for n in array(scene, "nodes")? {
        node(
            &root,
            bin,
            n.as_u64().ok_or("Invalid root node")? as usize,
            ID,
            &mut Vec::new(),
            &mut out,
        )?;
    }
    Model3D::new(name, out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loads_transformed_triangle() {
        let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0,"translation":[0,2,0]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]}"#;
        let mut j = json.as_bytes().to_vec();
        while j.len() % 4 != 0 {
            j.push(b' ');
        }
        let mut b = Vec::new();
        for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
            b.extend(f.to_le_bytes());
        }
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2u32.to_le_bytes());
        bytes.extend(((28 + j.len() + b.len()) as u32).to_le_bytes());
        for (kind, data) in [(0x4e4f534au32, j), (0x004e4942, b)] {
            bytes.extend((data.len() as u32).to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(data);
        }
        let m = parse("triangle.glb".into(), &bytes).unwrap();
        assert_eq!(m.min, [0., -0., 2.]);
        assert_eq!(m.max, [1., 0., 3.]);
        assert!(parse("bad".into(), &bytes[..23]).is_err());
    }
}
