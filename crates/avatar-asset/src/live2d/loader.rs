//! Parallel PNG texture loading and character pack auto-discovery for Live2D rigs.

use std::path::{Path, PathBuf};

use avatar_core::live2d::{
    RigManifest,
    roles::{PartRole, resolve_role},
};

use super::{Live2DAssetError, parser::parse_rig_manifest_str};

/// One decoded, alpha-premultiplied RGBA8 part texture ready for GPU upload.
#[derive(Debug, Clone)]
pub struct LoadedPartTexture {
    pub part_id: String,
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 pixels (`r*a/255, g*a/255, b*a/255, a`).
    pub rgba8_premul: Vec<u8>,
}

/// Complete Live2D character pack loaded into CPU memory.
#[derive(Debug, Clone)]
pub struct LoadedLive2DRig {
    pub manifest: RigManifest,
    /// Aligned 1:1 with `manifest.parts` by index.
    pub textures: Vec<LoadedPartTexture>,
    pub source_path: PathBuf,
}

/// Lightweight decoded thumbnail (`<= 80×96` RGBA8) for sidebar cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RigThumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

/// Lightweight entry describing a discovered `rig.json` on disk (before decoding PNGs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredLive2DRig {
    pub display_name: String,
    pub group_name: String,
    pub variant_name: String,
    pub model_name: String,
    pub rig_path: PathBuf,
    pub part_count: usize,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub thumbnail: Option<RigThumbnail>,
}

/// Loads a Live2D rig (`rig.json`) and decodes all part PNGs in parallel using worker threads.
pub fn load_live2d_rig_from_path(
    rig_path: impl AsRef<Path>,
) -> Result<LoadedLive2DRig, Live2DAssetError> {
    load_live2d_rig_cancellable(rig_path, || false)
}

/// Stop obsolete background loads between texture decodes to free CPU and memory for the latest choice.
pub fn load_live2d_rig_cancellable(
    rig_path: impl AsRef<Path>,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<LoadedLive2DRig, Live2DAssetError> {
    let cancelled_error = || Live2DAssetError::Io("Live2D load cancelled".into());
    if cancelled() {
        return Err(cancelled_error());
    }
    let rig_path = rig_path.as_ref();
    let rig_path = if rig_path.file_name().is_some_and(|n| n == "pack.json") {
        super::pack::pack_rig(rig_path.parent().unwrap_or(Path::new(".")))
            .ok_or_else(|| Live2DAssetError::Parse("Invalid pack.json rig path".into()))?
    } else {
        rig_path.to_path_buf()
    };
    let json_text = std::fs::read_to_string(&rig_path)
        .map_err(|err| Live2DAssetError::Io(format!("读取 {} 失败: {err}", rig_path.display())))?;
    let fallback_name = rig_path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("live2d_model");
    let mut manifest = parse_rig_manifest_str(&json_text, fallback_name)?;
    let rig_dir = rig_path.parent().unwrap_or_else(|| Path::new("."));

    // Resolve all texture paths up front.
    let paths = super::pack::TextureResolver::new(rig_dir);
    let part_specs: Vec<(String, String, bool, bool, PathBuf)> = manifest
        .parts
        .iter()
        .map(|p| {
            let resolved = paths.resolve(&p.src)?.unwrap_or_default();
            let role = resolve_role(
                &p.id,
                &p.group,
                p.role.as_deref(),
                p.side.as_deref(),
                p.role_as.as_deref(),
            )
            .role;
            Ok((
                p.id.clone(),
                p.group.clone(),
                p.mask_only,
                role == PartRole::EyeSclera,
                resolved,
            ))
        })
        .collect::<Result<_, Live2DAssetError>>()?;

    // Decode all PNG textures across CPU threads for near-instant loading on 300+ layer rigs.
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(part_specs.len().max(1));
    let chunk_size = (part_specs.len() + worker_count - 1) / worker_count;

    let mut textures: Vec<LoadedPartTexture> = Vec::with_capacity(part_specs.len());
    if part_specs.is_empty() {
        return Ok(LoadedLive2DRig {
            manifest,
            textures,
            source_path: rig_path,
        });
    }

    let chunk_results: Vec<Result<Vec<LoadedPartTexture>, Live2DAssetError>> =
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(worker_count);
            for chunk in part_specs.chunks(chunk_size.max(1)) {
                let cancelled = &cancelled;
                handles.push(scope.spawn(move || {
                    let mut out = Vec::with_capacity(chunk.len());
                    for (part_id, group, mask_only, is_sclera, tex_path) in chunk {
                        if cancelled() {
                            return Err(cancelled_error());
                        }
                        out.push(decode_part_texture(
                            part_id, group, *mask_only, *is_sclera, tex_path,
                        )?);
                    }
                    Ok(out)
                }));
            }
            handles
                .into_iter()
                .map(|h| {
                    h.join().unwrap_or_else(|_| {
                        Err(Live2DAssetError::Decode(
                            "纹理并行解码线程异常退出".to_owned(),
                        ))
                    })
                })
                .collect()
        });

    if cancelled() {
        return Err(cancelled_error());
    }
    for res in chunk_results {
        textures.extend(res?);
    }

    super::artwork::face_profile::cache(&mut manifest, &mut textures);
    Ok(LoadedLive2DRig {
        manifest,
        textures,
        source_path: rig_path,
    })
}

/// Resolves a part's `src` relative to the `rig.json` directory without duplicating `model/`.
pub fn resolve_part_texture_path(rig_dir: &Path, src: &str) -> PathBuf {
    super::pack::resolve_texture(rig_dir, src)
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn decode_part_texture(
    part_id: &str,
    group: &str,
    mask_only: bool,
    is_sclera: bool,
    path: &Path,
) -> Result<LoadedPartTexture, Live2DAssetError> {
    if path.as_os_str().is_empty() {
        return Ok(LoadedPartTexture {
            part_id: part_id.to_owned(),
            width: 1,
            height: 1,
            rgba8_premul: vec![0; 4],
        });
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(error) => {
            return Err(Live2DAssetError::Io(format!(
                "Texture {part_id}: {}: {error}",
                path.display()
            )));
        }
    };
    let img = image::load_from_memory(&bytes).map_err(|err| {
        Live2DAssetError::Decode(format!(
            "解码部件纹理 {} ({}) 失败: {err}",
            part_id,
            path.display()
        ))
    })?;
    let mut rgba = img.into_rgba8();
    // Collapse completely transparent placeholder/empty layers to 1x1 (4 bytes instead of MBs).
    let w = rgba.width();
    let h = rgba.height();
    let Some(bounds) = super::artwork::AlphaBounds::scan(rgba.as_raw(), w as usize, h as usize)
    else {
        return Ok(LoadedPartTexture {
            part_id: part_id.to_owned(),
            width: 1,
            height: 1,
            rgba8_premul: vec![0, 0, 0, 0],
        });
    };
    super::decontaminate::clean_part_with_bounds(
        rgba.as_mut(),
        w as usize,
        h as usize,
        part_id,
        group,
        mask_only,
        is_sclera,
        bounds,
    );
    premultiply_with_bounds(rgba.as_mut(), w as usize, h as usize, bounds);
    Ok(LoadedPartTexture {
        part_id: part_id.to_owned(),
        width: w,
        height: h,
        rgba8_premul: rgba.into_raw(),
    })
}

/// Clear transparent margins in bulk and premultiply the painted rectangle only.
fn premultiply_with_bounds(rgba: &mut [u8], w: usize, h: usize, b: super::artwork::AlphaBounds) {
    let stride = w * 4;
    rgba[..b.y0 * stride].fill(0);
    rgba[b.y1 * stride..h * stride].fill(0);
    for row in rgba[b.y0 * stride..b.y1 * stride].chunks_exact_mut(stride) {
        row[..b.x0 * 4].fill(0);
        row[b.x1 * 4..].fill(0);
        premultiply_alpha_in_place(&mut row[b.x0 * 4..b.x1 * 4]);
    }
}

#[cfg(test)]
mod alpha_tests {
    use super::*;
    #[test]
    fn bounded_premultiply_matches_full_scan_including_hidden_rgb() {
        let (w, h) = (40, 30);
        let mut img = vec![77; w * h * 4];
        for p in img.chunks_exact_mut(4) {
            p[3] = 0;
        }
        for y in 7..14 {
            for x in 4..10 {
                img[(y * w + x) * 4 + 3] = ((x + y) * 11) as u8;
            }
        }
        let mut reference = img.clone();
        premultiply_alpha_in_place(&mut reference);
        let b = super::super::artwork::AlphaBounds::scan(&img, w, h).unwrap();
        premultiply_with_bounds(&mut img, w, h, b);
        assert_eq!(img, reference);
    }
}

/// Premultiplies straight RGBA8 pixels in-place (`rgb = round(rgb * a / 255)`).
pub fn premultiply_alpha_in_place(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 255 {
            continue;
        }
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            continue;
        }
        px[0] = ((px[0] as u32 * a + 127) / 255) as u8;
        px[1] = ((px[1] as u32 * a + 127) / 255) as u8;
        px[2] = ((px[2] as u32 * a + 127) / 255) as u8;
    }
}

/// Discover native character packages from the project/executable model library and data/models.
/// Never scan the previous sibling web project.
pub fn discover_live2d_rigs() -> Vec<DiscoveredLive2DRig> {
    discover_rigs_in_roots([
        super::library::application_models_dir(),
        avatar_core::data_path("models"),
    ])
}

fn discover_rigs_in_roots(roots: impl IntoIterator<Item = PathBuf>) -> Vec<DiscoveredLive2DRig> {
    let mut found_paths: Vec<PathBuf> = Vec::new();
    for root in roots {
        collect_rig_json_paths(&root, 0, 8, &mut found_paths);
    }

    // Deduplicate canonicalized paths while keeping deterministic ordering.
    found_paths.sort();
    let mut seen = std::collections::HashSet::new();
    let mut discovered = Vec::new();
    for path in found_paths {
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen.insert(canon) {
            continue;
        }
        if let Some(meta) = peek_discovered_rig(&path) {
            discovered.push(meta);
        }
    }
    // Make duplicate display names distinct (e.g. multiple versions of "清宵").
    let mut name_counts = std::collections::HashMap::<String, usize>::new();
    for item in &discovered {
        *name_counts.entry(item.display_name.clone()).or_insert(0) += 1;
    }
    let mut seen_names = std::collections::HashMap::<String, usize>::new();
    for item in &mut discovered {
        if name_counts.get(&item.display_name).copied().unwrap_or(0) > 1 {
            let idx = seen_names.entry(item.display_name.clone()).or_insert(0);
            *idx += 1;
            item.display_name = format!("{} #{} ({}层)", item.display_name, *idx, item.part_count);
        }
    }
    discovered
}

fn collect_rig_json_paths(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<PathBuf>) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_symlink()) {
            continue;
        }
        let path = entry.path();
        if path.is_file() {
            if path.file_name().is_some_and(|s| s == "pack.json") {
                if let Some(rig) = super::pack::pack_rig(dir) {
                    out.push(rig);
                }
            } else if path.file_name().is_some_and(|s| s == "rig.json") {
                let owner = super::pack::owner(dir);
                if !owner.join("pack.json").is_file()
                    || super::pack::pack_rig(&owner).is_some_and(|p| p == path)
                {
                    out.push(path);
                }
            }
        } else if path.is_dir() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with('.') || s == "node_modules" || s == "target" || s == "parts" {
                continue;
            }
            collect_rig_json_paths(&path, depth + 1, max_depth, out);
        }
    }
}

fn peek_discovered_rig(path: &Path) -> Option<DiscoveredLive2DRig> {
    let text = std::fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    let obj = val.as_object()?;
    let parts = obj.get("parts")?.as_array()?;
    let model_name = obj
        .get("modelName")
        .and_then(|v| v.as_str())
        .unwrap_or("live2d")
        .to_owned();
    let display_name = obj
        .get("displayName")
        .and_then(|v| v.as_str())
        .or_else(|| {
            obj.get("studio")
                .and_then(|s| s.get("displayName"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or(&model_name)
        .to_owned();
    let canvas_width = obj
        .get("canvasWidth")
        .and_then(|v| v.as_f64())
        .unwrap_or(1530.0)
        .round() as u32;
    let canvas_height = obj
        .get("canvasHeight")
        .and_then(|v| v.as_f64())
        .unwrap_or(2720.0)
        .round() as u32;
    let rig_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let pack_dir = if rig_dir.file_name().and_then(|s| s.to_str()) == Some("model") {
        rig_dir.parent().unwrap_or(rig_dir)
    } else {
        rig_dir
    };
    let folder_variant = pack_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&display_name)
        .to_owned();
    let group_name = display_name.clone();
    let variant_name = if folder_variant.eq_ignore_ascii_case("model") || folder_variant.is_empty()
    {
        display_name.clone()
    } else {
        folder_variant
    };
    let owner = super::pack::owner(rig_dir);
    let thumbnail = super::pack::pack_avatar(&owner)
        .or_else(|| find_rig_thumbnail(rig_dir, pack_dir, parts))
        .and_then(|p| decode_compact_thumbnail(&p, 80, 96));

    Some(DiscoveredLive2DRig {
        display_name,
        group_name,
        variant_name,
        model_name,
        rig_path: path.to_path_buf(),
        part_count: parts.len(),
        canvas_width,
        canvas_height,
        thumbnail,
    })
}

/// Decodes and downscales a preview image to a tiny RGBA thumbnail (~30 KB vs multi-MB PNG bitmap).
fn decode_compact_thumbnail(path: &Path, max_w: u32, max_h: u32) -> Option<RigThumbnail> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let thumb = img.thumbnail(max_w, max_h).to_rgba8();
    Some(RigThumbnail {
        width: thumb.width().max(1),
        height: thumb.height().max(1),
        rgba8: thumb.into_raw(),
    })
}

fn find_rig_thumbnail(
    rig_dir: &Path,
    pack_dir: &Path,
    parts: &[serde_json::Value],
) -> Option<PathBuf> {
    for dir in [pack_dir, rig_dir] {
        for candidate in [
            "preview.png",
            "preview.jpg",
            "thumbnail.png",
            "thumb.png",
            "cover.png",
            "avatar.png",
            "full.png",
            "character.png",
        ] {
            if let Ok(Some(p)) = super::pack::resolve_texture(dir, candidate) {
                return Some(p);
            }
        }
    }
    // Fall back to a head/face part texture so cards show a real portrait thumbnail.
    for preferred in ["face_base", "head_base", "face", "hair_bangs"] {
        if let Some(src) = parts.iter().find_map(|p| {
            let id = p.get("id")?.as_str()?;
            if id == preferred || id.contains(preferred) {
                p.get("src")?.as_str()
            } else {
                None
            }
        }) {
            let resolved = resolve_part_texture_path(rig_dir, src);
            if resolved.is_file() {
                return Some(resolved);
            }
        }
    }
    None
}
