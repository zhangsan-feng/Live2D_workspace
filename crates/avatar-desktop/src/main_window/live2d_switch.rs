//! Character selection lifecycle and native loading feedback.

use super::{WorkbenchSignals, widgets::*};
use nsh_core::prelude::*;

pub(super) fn begin(ui: WorkbenchSignals, path: SharedString) -> u64 {
    let request = ui.live2d_request.get().wrapping_add(1);
    ui.live2d_request.set(request);
    ui.live2d_pending_path.set(path);
    ui.live2d_loading.set(true);
    request
}

pub(super) fn is_current(ui: WorkbenchSignals, request: u64) -> bool {
    ui.live2d_request.get() == request
}

pub(super) fn finish(ui: WorkbenchSignals) {
    ui.live2d_loading.set(false);
    ui.live2d_pending_path.set(SharedString::from(""));
}

pub(super) fn cancel(ui: WorkbenchSignals) {
    ui.live2d_request
        .update(|value| *value = value.wrapping_add(1));
    finish(ui);
}

pub(super) fn selected_path(ui: WorkbenchSignals) -> SharedString {
    if ui.live2d_loading.get() {
        ui.live2d_pending_path.get()
    } else {
        ui.live2d_active_path.get()
    }
}

pub(super) fn loading_overlay(ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .absolute()
        .top(px(48.0))
        .left(px(0.0))
        .right(px(0.0))
        .flex()
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.0))
                .px(px(16.0))
                .py(px(9.0))
                .bg(rgb(L2D_BG_CONTROL))
                .border(px(1.0))
                .border_color(rgb(L2D_BORDER))
                .rounded(px(6.0))
                .child(
                    text(move || {
                        if ui.live2d_loading.get() {
                            ui.live2d_status.get()
                        } else {
                            SharedString::from("正在上传角色纹理…")
                        }
                    })
                    .text_sm()
                    .text_color(rgb(L2D_TEXT_PRIMARY)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::reactive::{Runtime, create_root};

    #[test]
    fn only_latest_request_can_complete_and_cancel_invalidates_pending() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, ui) = create_root(WorkbenchSignals::new);
        let first = begin(ui, SharedString::from("a"));
        let second = begin(ui, SharedString::from("b"));
        assert!(!is_current(ui, first));
        assert!(is_current(ui, second));
        assert_eq!(selected_path(ui), SharedString::from("b"));
        cancel(ui);
        assert!(!is_current(ui, second));
        assert!(!ui.live2d_loading.get());
        owner.dispose();
    }
}
