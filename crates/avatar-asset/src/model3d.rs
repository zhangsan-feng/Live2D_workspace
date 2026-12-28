//! 3D model loading and discovery. Converts Y-up assets into the editor's Z-up coordinates.
mod glb;
mod obj;
mod pmx;
use avatar_core::scene3d::{Model3D, Vec3};
use std::path::{Path, PathBuf};

/// Discovered 3D model file under `models/3D` or `data/models/3D`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredModel3D {
    pub name: String,
    pub path: PathBuf,
    pub format: String,
}

pub(super) fn z_up(v: Vec3) -> Vec3 {
    [v[0], -v[2], v[1]]
}

pub fn discover_models_3d() -> Vec<DiscoveredModel3D> {
    let mut found = Vec::new();
    let mut seen_roots = std::collections::HashSet::new();
    let roots = [
        crate::live2d::application_models_dir().join("3D"),
        avatar_core::data_dir().join("models").join("3D"),
        PathBuf::from("models/3D"),
        PathBuf::from("data/models/3D"),
    ];
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let key = root.canonicalize().unwrap_or(root);
        if seen_roots.insert(key.clone()) {
            visit_models(&key, &mut found);
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn visit_models(dir: &Path, out: &mut Vec<DiscoveredModel3D>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_models(&path, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "pmx" | "glb" | "vrm" | "obj") {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            out.push(DiscoveredModel3D {
                name,
                path,
                format: ext.to_ascii_uppercase(),
            });
        }
    }
}

pub fn load_model(path: &Path) -> Result<Model3D, String> {
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if metadata.len() > 150 * 1024 * 1024 {
        return Err("Model file exceeds 150 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "obj" => obj::parse(
            name,
            std::str::from_utf8(&bytes).map_err(|e| e.to_string())?,
        ),
        "glb" | "vrm" => glb::parse(name, &bytes),
        "pmx" => pmx::parse(name, &bytes, path.parent().unwrap_or(Path::new("."))),
        _ => Err("Supported formats: OBJ, GLB, VRM, PMX".into()),
    }
}
