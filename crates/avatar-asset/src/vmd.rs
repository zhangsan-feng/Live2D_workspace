//! VMD 0002 skeletal motion import. Other VMD channels are not evaluated.
use avatar_core::motion3d::{
    BoneKeyframe, BoneMotionPose, IkKeyframe, MorphKeyframe, MotionClip3D,
};
use encoding_rs::SHIFT_JIS;
use std::{collections::HashMap, io::Read, path::Path};
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const BONE_RECORD: usize = 111;

pub fn load(path: &Path) -> Result<MotionClip3D, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("VMD exceeds 128 MiB".into());
    }
    parse(
        &bytes,
        &path.file_stem().unwrap_or_default().to_string_lossy(),
    )
}
fn name(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    SHIFT_JIS
        .decode_without_bom_handling(&bytes[..end])
        .0
        .trim()
        .to_owned()
}
fn floats<const N: usize>(bytes: &[u8]) -> Result<[f32; N], String> {
    let values =
        std::array::from_fn(|i| f32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    if values.iter().all(|v| v.is_finite()) {
        Ok(values)
    } else {
        Err("Nonfinite VMD bone key".into())
    }
}
pub fn parse(bytes: &[u8], clip_name: &str) -> Result<MotionClip3D, String> {
    if bytes.len() < 54 || !bytes[..30].starts_with(b"Vocaloid Motion Data 0002") {
        return Err("Expected VMD 0002 file".into());
    }
    let count = u32::from_le_bytes(bytes[50..54].try_into().unwrap()) as usize;
    if count > 1_000_000 || count > (bytes.len() - 54) / BONE_RECORD {
        return Err("VMD has no bone keys, too many keys, or truncated bone records".into());
    }
    let mut tracks: HashMap<String, Vec<BoneKeyframe>> = HashMap::new();
    let mut end_frame = 0;
    for record in bytes[54..54 + count * BONE_RECORD].chunks_exact(BONE_RECORD) {
        let bone = name(&record[..15]);
        if bone.is_empty() {
            continue;
        }
        let frame = u32::from_le_bytes(record[15..19].try_into().unwrap());
        let [x, y, z] = floats::<3>(&record[19..31])?;
        let [qx, qy, qz, qw] = floats::<4>(&record[31..47])?;
        let len = (qx as f64 * qx as f64
            + qy as f64 * qy as f64
            + qz as f64 * qz as f64
            + qw as f64 * qw as f64)
            .sqrt();
        if len < 1e-8 {
            return Err("Invalid VMD quaternion".into());
        }
        // PMX loader swaps Y/Z and scales position by 0.1; rotation is an axial vector.
        let rotation = [-qx, -qz, -qy, qw].map(|v| (v as f64 / len) as f32);
        let curves = std::array::from_fn(|i| {
            std::array::from_fn(|j| record[47 + i + 4 * j].min(127) as f32 / 127.0)
        });
        tracks.entry(bone).or_default().push(BoneKeyframe {
            frame,
            pose: BoneMotionPose {
                translation: [x * 0.1, z * 0.1, y * 0.1],
                rotation,
            },
            curves,
        });
        end_frame = end_frame.max(frame);
    }
    for keys in tracks.values_mut() {
        keys.sort_by_key(|k| k.frame);
        keys.dedup_by_key(|k| k.frame);
    }
    let mut morph_tracks: HashMap<String, Vec<MorphKeyframe>> = HashMap::new();
    let rest = &bytes[54 + count * BONE_RECORD..];
    let mut tail = &rest[rest.len()..];
    if !rest.is_empty() {
        if rest.len() < 4 {
            return Err("Truncated VMD morph count".into());
        }
        let count = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        if count > 1_000_000 || count > (rest.len() - 4) / 23 {
            return Err("Truncated VMD morph keys".into());
        }
        tail = &rest[4 + count * 23..];
        for record in rest[4..4 + count * 23].chunks_exact(23) {
            let key = name(&record[..15]);
            if key.is_empty() {
                continue;
            }
            let frame = u32::from_le_bytes(record[15..19].try_into().unwrap());
            let [weight] = floats::<1>(&record[19..23])?;
            morph_tracks.entry(key).or_default().push(MorphKeyframe {
                frame,
                weight: weight.clamp(0., 1.),
            });
            end_frame = end_frame.max(frame);
        }
        for keys in morph_tracks.values_mut() {
            keys.sort_by_key(|k| k.frame);
            keys.dedup_by_key(|k| k.frame);
        }
    }
    let ik_tracks = parse_ik_tail(tail)?;
    for keys in ik_tracks.values() {
        if let Some(last) = keys.last() {
            end_frame = end_frame.max(last.frame);
        }
    }
    if tracks.is_empty() && morph_tracks.is_empty() && ik_tracks.is_empty() {
        return Err("VMD contains no bone or morph tracks".into());
    }
    Ok(MotionClip3D {
        name: clip_name.to_owned(),
        tracks,
        morph_tracks,
        ik_tracks,
        end_frame,
    })
}
/// VMD camera, light and shadow sections are skipped; retain animated IK enable switches.
fn parse_ik_tail(mut bytes: &[u8]) -> Result<HashMap<String, Vec<IkKeyframe>>, String> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
        let (head, tail) = b
            .split_at_checked(n)
            .ok_or("Truncated VMD optional section")?;
        *b = tail;
        Ok(head)
    }
    fn count(b: &mut &[u8]) -> Result<usize, String> {
        let n = u32::from_le_bytes(take(b, 4)?.try_into().unwrap()) as usize;
        if n > 1_000_000 {
            return Err("Oversized VMD section".into());
        }
        Ok(n)
    }
    let mut out: HashMap<String, Vec<IkKeyframe>> = HashMap::new();
    for size in [61, 28, 9] {
        if bytes.is_empty() {
            return Ok(out);
        }
        let n = count(&mut bytes)?;
        take(&mut bytes, n * size)?;
    }
    if bytes.is_empty() {
        return Ok(out);
    }
    let n = count(&mut bytes)?;
    let mut total = 0usize;
    for _ in 0..n {
        let frame = u32::from_le_bytes(take(&mut bytes, 4)?.try_into().unwrap());
        take(&mut bytes, 1)?;
        let links = count(&mut bytes)?;
        total += links;
        if total > 1_000_000 {
            return Err("Too many VMD IK keys".into());
        }
        for _ in 0..links {
            let key = name(take(&mut bytes, 20)?);
            let enabled = take(&mut bytes, 1)?[0] != 0;
            if !key.is_empty() {
                out.entry(key)
                    .or_default()
                    .push(IkKeyframe { frame, enabled });
            }
        }
    }
    for keys in out.values_mut() {
        keys.sort_by_key(|k| k.frame);
        keys.dedup_by_key(|k| k.frame);
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_morph_only_motion() {
        let mut bytes = vec![0; 54 + 4 + 23];
        bytes[..25].copy_from_slice(b"Vocaloid Motion Data 0002");
        bytes[54..58].copy_from_slice(&1u32.to_le_bytes());
        bytes[58..63].copy_from_slice(b"smile");
        bytes[73..77].copy_from_slice(&42u32.to_le_bytes());
        bytes[77..81].copy_from_slice(&0.75f32.to_le_bytes());
        let clip = parse(&bytes, "face").unwrap();
        assert_eq!(clip.end_frame, 42);
        assert_eq!(clip.morph_tracks["smile"][0].weight, 0.75);
        assert!(clip.tracks.is_empty());
    }
    #[test]
    fn parses_shift_jis_and_coordinates_and_rejects_truncation() {
        let mut bytes = vec![0; 54 + BONE_RECORD];
        bytes[..25].copy_from_slice(b"Vocaloid Motion Data 0002");
        bytes[50..54].copy_from_slice(&1u32.to_le_bytes());
        let record = &mut bytes[54..];
        let (bone, _, _) = SHIFT_JIS.encode("センター");
        record[..bone.len()].copy_from_slice(&bone);
        record[15..19].copy_from_slice(&30u32.to_le_bytes());
        for (i, v) in [10.0f32, 20., 30., 0., 0., 0., 1.].iter().enumerate() {
            record[19 + 4 * i..23 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        let clip = parse(&bytes, "test").unwrap();
        assert_eq!(clip.end_frame, 30);
        assert_eq!(clip.tracks["センター"][0].pose.translation, [1., 3., 2.]);
        assert!(parse(&bytes[..bytes.len() - 1], "test").is_err());
    }
}
