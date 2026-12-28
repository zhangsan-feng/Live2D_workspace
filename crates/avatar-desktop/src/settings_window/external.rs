//! Native window lifecycle and single-instance entry point.

use nsh_core::{
    desktop::{WindowAttributes, WindowKind, WindowPosition},
    element::desktop,
    prelude::*,
};

use crate::{
    core::AppController,
    main_window::{WorkbenchSignals, widgets::title_bar_options},
};

pub fn open(controller: AppController, signals: WorkbenchSignals) {
    let mut attrs = WindowAttributes::default();
    attrs.title_bar = Some(title_bar_options());
    attrs.min_size = Some(Some(size(px(540.0), px(320.0))));
    // NSH focuses the existing window when the same ID is opened again.
    let opened = desktop::open_window(
        desktop::window()
            .id("settings_window")
            .parent("main")
            .kind(WindowKind::Dialog)
            .modal(false)
            .title("设置 · Live2D Studio".to_owned())
            .attributes(attrs)
            .default_size(size(px(680.0), px(420.0)))
            .default_position(WindowPosition::ParentCenter)
            .on_open_change(move |_| signals.settings_open.set(false))
            .content(move || super::ui::settings_content(controller.clone(), signals)),
    );
    if opened.is_some() {
        signals.settings_open.set(true);
    }
}
