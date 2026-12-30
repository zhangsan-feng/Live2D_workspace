//! Versioned, atomic JSON persistence under the application data directory.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use avatar_core::{BackgroundMode, DisplayMode};
use nsh_core::desktop::WindowPlacement;
use serde::{Deserialize, Serialize};

use super::super::{WorkPage, live2d_inspector::Live2DInspectorTab};
use crate::core::{Live2DCameraPreset, session::ScenePreferences};

const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct LayoutPreferences {
    pub show_work_menu: bool,
    pub page_2d: WorkPage,
    pub page_3d: WorkPage,
    pub mode: DisplayMode,
    pub background_2d: BackgroundMode,
    pub library_open: bool,
    pub inspector_tab: Live2DInspectorTab,
    pub camera_preset: Live2DCameraPreset,
    pub light_angle_deg: i32,
    pub show_textures: bool,
    pub expanded_groups: Option<Vec<String>>,
    pub face_tracking: super::super::face_tracking::Preferences,
    pub settings_open: bool,
    pub settings_placement: Option<WindowPlacement>,
    pub settings_category: crate::settings_window::SettingsCategory,
}

impl Default for LayoutPreferences {
    fn default() -> Self {
        Self {
            show_work_menu: true,
            page_2d: WorkPage::View,
            page_3d: WorkPage::View,
            mode: DisplayMode::Studio,
            background_2d: BackgroundMode::WhiteGrid,
            library_open: false,
            inspector_tab: Live2DInspectorTab::default(),
            camera_preset: Live2DCameraPreset::FullBody,
            light_angle_deg: 30,
            show_textures: false,
            expanded_groups: None,
            face_tracking: Default::default(),
            settings_open: false,
            settings_placement: None,
            settings_category: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct DesktopSession {
    version: u32,
    pub window: Option<WindowPlacement>,
    pub layout: LayoutPreferences,
    pub scene: ScenePreferences,
}

impl Default for DesktopSession {
    fn default() -> Self {
        Self {
            version: VERSION,
            window: None,
            layout: Default::default(),
            scene: Default::default(),
        }
    }
}

pub(super) fn path() -> PathBuf {
    let path = avatar_core::data_path("desktop/session.json");
    let legacy = avatar_core::data_path("gui/session.json");
    if !path.exists() && legacy.is_file() {
        if let Err(e) = fs::create_dir_all(path.parent().expect("session parent"))
            .and_then(|_| fs::copy(&legacy, &path).map(|_| ())) {
            log::warn!("Desktop session migration failed: {e}; using legacy path");
            return legacy;
        }
    }
    path
}

pub(super) fn read(path: &Path) -> io::Result<Option<DesktopSession>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let session: DesktopSession = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if session.version != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unsupported Desktop session version",
        ));
    }
    Ok(Some(session))
}

pub(super) fn write(path: &Path, session: &DesktopSession) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(session).map_err(io::Error::other)?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    // Rename only after the complete snapshot is on disk; never truncate the last good file.
    fs::rename(&temporary, path)?;
    Ok(())
}
