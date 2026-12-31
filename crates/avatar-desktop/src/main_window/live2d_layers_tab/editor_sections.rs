//! Character-level tools, independent of the selected artwork node.
use super::*;

#[derive(Clone, Copy)]
pub(crate) struct EditorSections {
    pub bones: Signal<bool>,
    pub motion: Signal<bool>,
}

impl EditorSections {
    pub fn new() -> Self {
        Self {
            bones: signal(false),
            motion: signal(false),
        }
    }
}

/// The shared-bone viewport must follow its own editor, not the right outliner.
pub(in crate::main_window) fn skeleton_overlay_visible(ui: WorkbenchSignals) -> bool {
    super::editor_visible(ui)
        && ui.editor_sections.bones.get()
        && ui.skeleton_ui.shared_mode.get()
        && ui.skeleton_ui.viewport.get()
        && !ui.live2d_loading.get()
        && !ui.live2d_uploading.get()
}

pub(super) fn panel(controller: AppController, ui: WorkbenchSignals) -> View {
    let bones = controller.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(section("骨骼编辑", ui.editor_sections.bones, move || {
            super::super::live2d_bones::tab(bones.clone(), ui)
        }))
        .child(section("动作与表情", ui.editor_sections.motion, move || {
            super::super::live2d_inspector_tabs::motion_tab(controller.clone(), ui)
        }))
}

fn section<E: IntoElement + 'static>(
    title: &'static str,
    open: Signal<bool>,
    content: impl Fn() -> E + 'static,
) -> View {
    view()
        .flex()
        .flex_col()
        .w_full()
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .rounded(px(5.0))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap(px(6.0))
                .px(px(7.0))
                .py(px(6.0))
                .rounded(px(4.0))
                .bg(move || rgb(if open.get() { L2D_BG_HOVER } else { L2D_BG_CARD }))
                .cursor_pointer()
                .hover(|v| v.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || open.update(|value| *value = !*value))
                .child(
                    text(move || SharedString::from(if open.get() { "▾" } else { "▸" }))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                )
                .child(text(title).text_xs().font_weight(FontWeight::MEDIUM).flex_1()),
        )
        .child(when(
            move || open.get(),
            move || view().flex().flex_col().w_full().p(px(6.0)).child(content()),
        ))
}