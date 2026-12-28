//! Persistent face tracking dock configuration, independent of model state.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::main_window) struct Preferences {
    pub expanded: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { expanded: true }
    }
}
