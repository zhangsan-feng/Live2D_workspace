//! Independent native settings window, sharing the workbench's live state.

mod core;
mod external;
mod ui;

pub(crate) use external::open;

pub(crate) use core::SettingsCategory;
