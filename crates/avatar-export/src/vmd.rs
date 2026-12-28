//! Edited VMD 0002 bone/morph/IK tracks. Does not export camera/light/physics channels.
use avatar_core::motion3d::MotionClip3D;
use encoding_rs::SHIFT_JIS;
use std::collections::BTreeMap;
fn name<const N: usize>(s: &str) -> Result<[u8; N], String> {
    let (bytes, _, error) = SHIFT_JIS.encode(s);
    if error || bytes.len() > N {
        return Err(format!("VMD name cannot fit {N} Shift-JIS bytes: {s}"));
    }
    let mut out = [0; N];
    out[..bytes.len()].copy_from_slice(&bytes);
    Ok(out)
}
fn count(out: &mut Vec<u8>, n: usize) -> Result<(), String> {
    let n = u32::try_from(n).map_err(|_| "VMD too many keys")?;
    out.extend(n.to_le_bytes());
    Ok(())
}
fn float(out: &mut Vec<u8>, v: f32) -> Result<(), String> {
    if !v.is_finite() {
        return Err("Nonfinite VMD key".into());
    }
    out.extend(v.to_le_bytes());
    Ok(())
}
pub fn encode(clip: &MotionClip3D) -> Result<Vec<u8>, String> {
    let mut out = b"Vocaloid Motion Data 0002".to_vec();
    out.resize(30, 0);
    out.extend(name::<20>("Avatar Studio")?);
    count(&mut out, clip.tracks.values().map(Vec::len).sum())?;
    let mut tracks: Vec<_> = clip.tracks.iter().collect();
    tracks.sort_by_key(|(n, _)| *n);
    for (n, keys) in tracks {
        let name = name::<15>(n)?;
        for k in keys {
            out.extend(name);
            out.extend(k.frame.to_le_bytes());
            let [x, y, z] = k.pose.translation;
            let [a, b, c, d] = k.pose.rotation;
            for v in [x * 10., z * 10., y * 10., -a, -c, -b, d] {
                float(&mut out, v)?;
            }
            let mut curve = [0; 16];
            for i in 0..4 {
                for j in 0..4 {
                    curve[i + j * 4] = (k.curves[i][j].clamp(0., 1.) * 127.).round() as u8;
                }
            }
            for _ in 0..4 {
                out.extend(curve);
            }
        }
    }
    count(&mut out, clip.morph_tracks.values().map(Vec::len).sum())?;
    let mut tracks: Vec<_> = clip.morph_tracks.iter().collect();
    tracks.sort_by_key(|(n, _)| *n);
    for (n, keys) in tracks {
        let name = name::<15>(n)?;
        for k in keys {
            out.extend(name);
            out.extend(k.frame.to_le_bytes());
            float(&mut out, k.weight)?;
        }
    }
    out.extend([0; 12]);
    let mut frames: BTreeMap<u32, Vec<([u8; 20], bool)>> = BTreeMap::new();
    for (n, keys) in &clip.ik_tracks {
        let name = name::<20>(n)?;
        for k in keys {
            frames.entry(k.frame).or_default().push((name, k.enabled));
        }
    }
    count(&mut out, frames.len())?;
    for (frame, mut keys) in frames {
        out.extend(frame.to_le_bytes());
        out.push(1);
        keys.sort_by_key(|(name, _)| *name);
        count(&mut out, keys.len())?;
        for (name, on) in keys {
            out.extend(name);
            out.push(on as u8);
        }
    }
    Ok(out)
}
