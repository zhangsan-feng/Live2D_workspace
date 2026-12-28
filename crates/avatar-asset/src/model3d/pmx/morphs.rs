//! PMX morph metadata and flattened vertex offset mapping.
use super::{Reader, pmx_pos};
use avatar_core::rig3d::{Morph3D, MorphEffect3D};
pub(super) fn parse(
    r: &mut Reader<'_>,
    widths: [usize; 5],
    source_count: usize,
    flat_sources: &[usize],
) -> Result<Vec<Morph3D>, String> {
    if r.bytes.is_empty() {
        return Ok(Vec::new());
    }
    let [vertex, bone, material, morph, rigid] = widths;
    let count = r.count(65536)?;
    let mut reverse = vec![Vec::<u32>::new(); source_count];
    for (flat, &source) in flat_sources.iter().enumerate() {
        reverse[source].push(flat as u32);
    }
    let mut result = Vec::with_capacity(count);
    let mut expanded = 0usize;
    for _ in 0..count {
        let name = r.string()?;
        let name_en = r.string()?;
        r.byte()?;
        let kind = r.byte()?;
        let n = r.count(2_000_000)?;
        let mut effect = match kind {
            0 | 9 => MorphEffect3D::Group(Vec::new()),
            1 => MorphEffect3D::Vertex(Vec::new()),
            2..=8 | 10 => MorphEffect3D::Unsupported,
            _ => return Err("Unknown PMX morph type".into()),
        };
        for _ in 0..n {
            match &mut effect {
                MorphEffect3D::Group(items) => {
                    let i = r.index(morph, true)?;
                    let [w] = r.floats::<1>()?;
                    if let Ok(i) = usize::try_from(i)
                        && i < count
                    {
                        items.push((i, w));
                    }
                }
                MorphEffect3D::Vertex(items) => {
                    let i = r.index(vertex, false)? as usize;
                    let delta = pmx_pos(r.floats()?);
                    let indices = reverse.get(i).ok_or("Invalid PMX morph vertex")?;
                    expanded += indices.len();
                    if expanded > 12_000_000 {
                        return Err("PMX morph expansion too large".into());
                    }
                    items.extend(indices.iter().map(|&i| (i, delta)));
                }
                MorphEffect3D::Unsupported => {
                    r.take(match kind {
                        2 => bone + 28,
                        3..=7 => vertex + 16,
                        8 => material + 113,
                        10 => rigid + 25,
                        _ => unreachable!(),
                    })?;
                }
            }
        }
        result.push(Morph3D {
            name,
            name_en,
            effect,
        });
    }
    Ok(result)
}
