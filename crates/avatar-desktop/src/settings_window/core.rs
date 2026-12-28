//! Settings directory and bindings to the workbench's existing session state.

use std::path::PathBuf;

use avatar_core::DataDirMode;
use nsh_core::prelude::Signal;

use crate::{core::AppController, main_window::WorkbenchSignals};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum SettingsCategory {
    #[default]
    Rendering,
    Physics,
    Animation,
    Storage,
}

impl SettingsCategory {
    pub const ALL: [Self; 4] = [
        Self::Rendering,
        Self::Physics,
        Self::Animation,
        Self::Storage,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Rendering => "渲染与光照",
            Self::Physics => "物理模拟",
            Self::Animation => "动画与待机",
            Self::Storage => "运行数据",
        }
    }

    pub fn setting_label(self) -> &'static str {
        match self {
            Self::Rendering => "实时光照",
            Self::Physics => "物理模拟",
            Self::Animation => "待机动画",
            Self::Storage => "数据目录 (data)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Rendering => "启用模型的实时光照效果。",
            Self::Physics => "驱动模型的物理摆动效果。",
            Self::Animation => "在待机时自动播放模型动作。",
            Self::Storage => "开发环境使用代码根目录 data，发布版本使用可执行文件同级 data 目录。",
        }
    }

    pub fn enabled(self, signals: WorkbenchSignals) -> Option<Signal<bool>> {
        match self {
            Self::Rendering => Some(signals.lighting_on),
            Self::Physics => Some(signals.physics_on),
            Self::Animation => Some(signals.idle_on),
            Self::Storage => None,
        }
    }

    pub fn toggle(self, controller: &AppController, signals: WorkbenchSignals) {
        let Some(sig) = self.enabled(signals) else {
            return;
        };
        let enabled = match self {
            Self::Rendering => controller.toggle_lighting(),
            Self::Physics => controller.toggle_physics(),
            Self::Animation => controller.toggle_idle(),
            Self::Storage => return,
        };
        sig.set(enabled);
    }
}

/// Returns the resolved runtime data directory path and active mode.
pub fn runtime_data_info() -> (DataDirMode, PathBuf) {
    let paths = avatar_core::runtime_data_paths();
    (paths.mode(), paths.root().to_path_buf())
}

/// Ensures the runtime data directory exists and returns it for opening in Explorer.
pub fn ensure_openable_data_dir() -> PathBuf {
    avatar_core::ensure_data_dir().unwrap_or_else(|_| avatar_core::data_dir())
}
