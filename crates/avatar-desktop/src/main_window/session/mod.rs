//! Persistent Desktop session: storage and reactive window integration.
mod core;
mod ui;

pub(super) use ui::{restore_and_autosave, sync_live2d_ui};
