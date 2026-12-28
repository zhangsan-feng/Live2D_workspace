use super::z_up;
use avatar_core::scene3d::{MAX_MODEL_VERTICES, MeshVertex3D, Model3D, Vec3, cross, sub, unit};

fn vector<'a>(mut fields: impl Iterator<Item = &'a str>) -> Result<Vec3, String> {
    let mut v = [0.; 3];
    for item in &mut v {
        *item = fields
            .next()
            .ok_or("Missing vector coordinate")?
            .parse::<f32>()
            .map_err(|_| "Invalid vector")?;
    }
    if v.iter().any(|x| !x.is_finite()) {
        return Err("Nonfinite coordinate".into());
    }
    Ok(z_up(v))
}
fn index(s: &str, len: usize) -> Result<usize, String> {
    let i = s.parse::<i64>().map_err(|_| "Invalid face index")?;
    let i = if i < 0 { len as i64 + i } else { i - 1 };
    if i < 0 || i as usize >= len {
        return Err("Face index out of range".into());
    }
    Ok(i as usize)
}
pub(super) fn parse(name: String, source: &str) -> Result<Model3D, String> {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut vertices = Vec::new();
    for (line_no, line) in source.lines().enumerate() {
        let mut f = line.split('#').next().unwrap_or("").split_whitespace();
        let result = (|| -> Result<(), String> {
            match f.next() {
                Some("v") => positions.push(vector(f)?),
                Some("vn") => normals.push(unit(vector(f)?)),
                Some("f") => {
                    let refs = f
                        .map(|s| {
                            let mut t = s.split('/');
                            let p = index(t.next().unwrap_or(""), positions.len())?;
                            let n = t
                                .nth(1)
                                .filter(|s| !s.is_empty())
                                .map(|s| index(s, normals.len()))
                                .transpose()?;
                            Ok::<_, String>((p, n))
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    if refs.len() < 3 {
                        return Err("Face has fewer than three vertices".into());
                    }
                    for i in 1..refs.len() - 1 {
                        if vertices.len() + 3 > MAX_MODEL_VERTICES {
                            return Err("Model has too many triangles".into());
                        }
                        let tri = [refs[0], refs[i], refs[i + 1]];
                        let p = tri.map(|r| positions[r.0]);
                        let normal = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
                        for (j, (_, n)) in tri.into_iter().enumerate() {
                            vertices.push(MeshVertex3D {
                                position: p[j],
                                normal: n.map(|n| normals[n]).unwrap_or(normal),
                                color: [0.56, 0.58, 0.62],
                                uv: [0.; 2],
                            });
                        }
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        result.map_err(|e| format!("OBJ line {}: {e}", line_no + 1))?;
    }
    Model3D::new(name, vertices)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_indices_and_quad() {
        let m = parse(
            "quad".into(),
            "v 0 0 0\nv 1 0 0\nv 1 0 1\nv 0 0 1\nf -4 -3 -2 -1",
        )
        .unwrap();
        assert_eq!(m.vertices.len(), 6);
        assert!(parse("bad".into(), "v 0 0 0\nf 1 2 3").is_err());
    }
}
