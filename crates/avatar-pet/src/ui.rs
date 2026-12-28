//! Native independent transparent desktop pet window UI (`avatar-pet`).
//!
//! Renders the shared Live2D avatar via `gpu_view()` over a per-pixel transparent
//! DirectComposition surface in an independent non-focus-stealing top-level window.
//! Transparent outer margins stay OS-level click-through (`WindowPointerEvents::BoxNone`),
//! while the character body supports direct left-button drag and scroll-wheel scaling.

use std::{cell::Cell, rc::Rc, time::Duration};

use avatar_core::{Live2DTrackingMode, RenderDimension};
use avatar_pipeline::AppController;
use nsh_core::{
    desktop::{WindowAttributes, WindowFrame, WindowFrameStyle, WindowLevel, WindowPosition},
    element::desktop::{self, WindowRef},
    prelude::*,
};
use nsh_gpu::GpuViewExt;

use crate::core::{self, DragAnchor, PetHitRegion, PointerInteraction};

pub(crate) const PET_WINDOW_ID: &str = "desktop_pet";

/// Builds attributes for an independent, frameless, transparent floating pet window
/// that does not steal focus. Transparent margin click-through is managed natively via Win32.
pub(crate) fn pet_window_attributes() -> WindowAttributes {
    let mut attrs = WindowAttributes::default();
    attrs.title = Some(core::PET_WINDOW_TITLE.to_owned());
    attrs.frame = Some(WindowFrameStyle::None);
    attrs.transparent = Some(true);
    attrs.shadow = Some(false);
    attrs.level = Some(WindowLevel::Floating);
    attrs.resizable = Some(false);
    attrs.movable = Some(true);
    attrs.minimizable = Some(false);
    attrs.maximizable = Some(false);
    attrs.closable = Some(true);
    attrs.focusable = Some(false);
    attrs.taskbar = Some(true);
    attrs.activate = Some(false);
    attrs.close_on_press = Some(true);
    attrs.close_on_escape = Some(false);
    attrs
}

/// Computes the initial screen position for opening the desktop pet window.
pub(crate) fn pet_default_position() -> WindowPosition {
    let displays = desktop::displays();
    let origin = core::default_pet_origin(&displays, core::default_pet_size());
    WindowPosition::At(origin)
}

#[derive(Clone)]
struct DragState {
    anchor: Rc<Cell<Option<DragAnchor>>>,
    interaction: Rc<Cell<PointerInteraction>>,
    known_origin: Rc<Cell<Option<[f32; 2]>>>,
    last_reported_origin: Rc<Cell<Option<[f32; 2]>>>,
}

impl DragState {
    fn new() -> Self {
        Self {
            anchor: Rc::new(Cell::new(None)),
            interaction: Rc::new(Cell::new(PointerInteraction::default())),
            known_origin: Rc::new(Cell::new(None)),
            last_reported_origin: Rc::new(Cell::new(None)),
        }
    }

    fn sync_reported(&self, bounds: Bounds<Points>) {
        let reported = [bounds.origin.x.0, bounds.origin.y.0];
        if self.last_reported_origin.get() != Some(reported) {
            self.last_reported_origin.set(Some(reported));
            if !self.is_active() {
                self.known_origin.set(Some(reported));
            }
        }
    }

    fn effective_bounds(&self, bounds: Bounds<Points>) -> Bounds<Points> {
        if let Some([x, y]) = self.known_origin.get() {
            Bounds::new(point(px(x), px(y)), bounds.size)
        } else {
            bounds
        }
    }

    fn record_origin(&self, origin: [f32; 2]) {
        self.known_origin.set(Some(origin));
    }

    fn begin_at(&self, bounds: Bounds<Points>, scale_factor: f32, cursor_px: [f32; 2]) {
        if self.is_active() {
            return;
        }
        self.sync_reported(bounds);
        let origin_pt = self
            .known_origin
            .get()
            .unwrap_or([bounds.origin.x.0, bounds.origin.y.0]);
        self.anchor.set(Some(DragAnchor {
            cursor_px,
            origin_pt,
            scale_factor,
        }));
        self.known_origin.set(Some(origin_pt));
    }

    /// A delivered native press confirms the body even if it beat the poll.
    fn confirm_press(&self, window: &WindowRef) {
        let down = avatar_input::is_left_mouse_down();
        let click_through = crate::external::is_attached_click_through();
        if !down || click_through {
            return;
        }
        let Some(state) = window.state() else {
            return;
        };
        let Some(cursor) = avatar_input::cursor_screen_position() else {
            return;
        };
        let mut interaction = self.interaction.get();
        interaction.confirm_body_press(click_through, down);
        self.interaction.set(interaction);
        if interaction.body_drag() {
            self.begin_at(state.bounds, state.scale_factor, cursor);
            // Keep the interactive style while the physical button is held.
            core::set_pet_window_click_through(core::PET_WINDOW_TITLE, false);
        }
    }

    fn update_at(&self, window: &WindowRef, cursor_px: [f32; 2]) {
        let Some(anchor) = self.anchor.get() else {
            return;
        };
        let Some(next) = core::drag_window_origin(anchor, cursor_px) else {
            return;
        };
        if self.known_origin.get() != Some(next) {
            self.known_origin.set(Some(next));
            window.set_bounds(WindowFrame {
                x: Some(px(next[0])),
                y: Some(px(next[1])),
                width: None,
                height: None,
                animated: None,
            });
        }
    }

    fn end(&self) {
        self.anchor.set(None);
    }

    fn is_active(&self) -> bool {
        self.anchor.get().is_some()
    }
}

/// Transparent pet view tree driven by the shared `AppController`.
pub(crate) fn pet_window_content(
    controller: AppController,
    on_close: impl Fn() + Clone + 'static,
    on_click_through_change: impl Fn(bool) + Clone + 'static,
) -> impl IntoElement {
    let window = desktop::current_window();
    let hovered = signal(false);
    let always_on_top = signal(true);
    let click_through = signal(false);
    let (init_has_content, init_ready, init_dim) = controller.pet_content_status();
    let has_content = signal(init_has_content);
    let content_ready = signal(init_ready);
    let active_dim = signal(init_dim);
    let drag = DragState::new();

    // Poll global cursor (~60 Hz) for smooth direct dragging and desktop-wide eye tracking.
    let poll_ctrl = controller.clone();
    let poll_window = window.clone();
    let poll_drag = drag.clone();
    let _poll_timer = set_interval(Duration::from_millis(16), move || {
        let (loaded, uploaded, dim) = poll_ctrl.pet_content_status();
        if has_content.get() != loaded {
            has_content.set(loaded);
        }
        if content_ready.get() != uploaded {
            content_ready.set(uploaded);
        }
        if active_dim.get() != dim {
            active_dim.set(dim);
        }

        let Some(state) = poll_window.state() else {
            return;
        };
        poll_drag.sync_reported(state.bounds);
        let mut live_bounds = poll_drag.effective_bounds(state.content_bounds);
        let Some(cursor_px) = avatar_input::cursor_screen_position() else {
            return;
        };

        let ct = crate::external::is_attached_click_through();
        if click_through.get() != ct {
            click_through.set(ct);
        }

        let down = avatar_input::is_left_mouse_down();
        let mut region = core::pet_hit_region(cursor_px, live_bounds, state.scale_factor);
        let mut interaction = poll_drag.interaction.get();
        let native_hit = !ct
            && region != PetHitRegion::Outside
            && interaction.needs_native_hit(down)
            && core::native_pet_hit(cursor_px);
        interaction.sample(ct, down, region, native_hit);
        poll_drag.interaction.set(interaction);

        // Poll the physical button, not NSH's hover/capture event state. The
        // window moves under the cursor, so client-local move events can be
        // missing or report no pressed_button while the user is still holding.
        if interaction.body_drag() {
            poll_drag.begin_at(state.bounds, state.scale_factor, cursor_px);
            poll_drag.update_at(&poll_window, cursor_px);
            live_bounds = poll_drag.effective_bounds(state.content_bounds);
            region = core::pet_hit_region(cursor_px, live_bounds, state.scale_factor);
        } else {
            poll_drag.end();
        }
        core::set_pet_window_click_through(
            core::PET_WINDOW_TITLE,
            interaction.pass_through(ct, region),
        );

        let over = !ct && (interaction.captured() || region != PetHitRegion::Outside);
        if hovered.get() != over {
            hovered.set(over);
        }

        if dim != RenderDimension::Mode2D || poll_ctrl.tracking_mode() != Live2DTrackingMode::Cursor {
            return;
        }
        if let Some(gaze) = core::compute_pet_gaze(cursor_px, live_bounds, state.scale_factor) {
            poll_ctrl.set_pet_pointer_2d(gaze[0], gaze[1]);
        }
    });

    let renderer_ctrl = controller;
    let down_drag = drag.clone();
    let down_window = window.clone();
    let wheel_drag = drag;
    let wheel_window = window.clone();
    let pin_window = window;

    // Root uses `PointerEvents::BoxNone` and `gpu_view()` uses `PointerEvents::None`
    // so transparent outer margins pass all mouse events directly through to the desktop.
    view()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .pointer_events(PointerEvents::BoxNone)
        .child(
            gpu_view()
                .renderer(move || renderer_ctrl.build_pet_gpu_renderer())
                .flex_1()
                .w_full()
                .h_full()
                .pointer_events(PointerEvents::None),
        )
        // Compact interactive character body hitbox (drag + wheel resize only on the pet).
        .child(
            view()
                .absolute()
                .left(relative(core::HIT_LEFT_FRAC))
                .right(relative(core::HIT_RIGHT_FRAC))
                .top(relative(core::HIT_TOP_FRAC))
                .bottom(relative(core::HIT_BOTTOM_FRAC))
                .pointer_events(PointerEvents::Auto)
                .cursor_pointer()
                .on_press_down(move |_: &PressEvent| {
                    down_drag.confirm_press(&down_window);
                })
                .on_wheel(move |event: &WheelEvent| {
                    let y = event.delta.points(px(16.0)).y.0;
                    if !y.is_finite() || y == 0.0 {
                        return;
                    }
                    let steps = (-y / 48.0).clamp(-3.0, 3.0);
                    if let Some(state) = wheel_window.state()
                        && let Some(next) = core::resize_bounds_by_wheel(
                            wheel_drag.effective_bounds(state.bounds),
                            steps,
                        )
                    {
                        wheel_drag.record_origin([next.origin.x.0, next.origin.y.0]);
                        wheel_window.set_bounds(WindowFrame {
                            x: Some(next.origin.x),
                            y: Some(next.origin.y),
                            width: Some(next.size.width),
                            height: Some(next.size.height),
                            animated: None,
                        });
                    }
                }),
        )
        .child(when(
            move || !content_ready.get(),
            move || status_pill(has_content, active_dim),
        ))
        .child(when(
            move || hovered.get(),
            move || {
                let close_cb = on_close.clone();
                let ct_cb = on_click_through_change.clone();
                let top_win = pin_window.clone();
                hover_controls(
                    always_on_top,
                    move || {
                        let next = !always_on_top.get();
                        always_on_top.set(next);
                        let mut attrs = WindowAttributes::default();
                        attrs.level = Some(if next {
                            WindowLevel::Floating
                        } else {
                            WindowLevel::Normal
                        });
                        top_win.set(attrs);
                    },
                    move || {
                        crate::external::set_attached_click_through(true);
                        click_through.set(true);
                        hovered.set(false);
                        ct_cb(true);
                    },
                    move || close_cb(),
                )
            },
        ))
}

fn status_pill(has_content: Signal<bool>, dim: Signal<RenderDimension>) -> impl IntoElement {
    view()
        .absolute()
        .bottom(px(18.0))
        .left(px(0.0))
        .right(px(0.0))
        .flex()
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(999.0))
                .bg(rgba(0x181c26c8))
                .child(
                    text(move || {
                        SharedString::from(match (dim.get(), has_content.get()) {
                            (RenderDimension::Mode2D, true) => "正在准备 2D 桌宠角色…",
                            (RenderDimension::Mode2D, false) => "请先在 2D 工作区加载角色",
                            (RenderDimension::Mode3D, true) => "正在准备 3D 转 2D 桌宠…",
                            (RenderDimension::Mode3D, false) => "请先在 3D 工作区导入模型",
                        })
                    })
                    .text_xs()
                    .text_color(rgb(0xf4f6fb)),
                ),
        )
}

fn hover_controls(
    always_on_top: Signal<bool>,
    on_toggle_top: impl Fn() + 'static,
    on_enable_click_through: impl Fn() + 'static,
    on_close: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .absolute()
        .top(px(8.0))
        .right(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pointer_events(PointerEvents::Auto)
        .child(
            view()
                .flex()
                .h(px(24.0))
                .px(px(8.0))
                .items_center()
                .justify_center()
                .rounded(px(999.0))
                .cursor_pointer()
                .bg(move || {
                    rgba(if always_on_top.get() {
                        0x3b66f5d8
                    } else {
                        0x181c26b8
                    })
                })
                .hover(|s| s.bg(rgba(0x2b3244e0)))
                .on_press(on_toggle_top)
                .child(
                    text(move || {
                        SharedString::from(if always_on_top.get() {
                            "置顶"
                        } else {
                            "普通"
                        })
                    })
                    .text_xs()
                    .text_color(rgb(0xffffff)),
                ),
        )
        .child(
            view()
                .flex()
                .h(px(24.0))
                .px(px(8.0))
                .items_center()
                .justify_center()
                .rounded(px(999.0))
                .cursor_pointer()
                .bg(rgba(0x181c26b8))
                .hover(|s| s.bg(rgba(0x2b3244e0)))
                .on_press(on_enable_click_through)
                .child(text("穿透").text_xs().text_color(rgb(0xffffff))),
        )
        .child(
            view()
                .flex()
                .w(px(24.0))
                .h(px(24.0))
                .items_center()
                .justify_center()
                .rounded(px(999.0))
                .cursor_pointer()
                .bg(rgba(0x181c26b8))
                .hover(|s| s.bg(rgba(0xd93848e8)))
                .on_press(on_close)
                .child(text("×").text_xs().text_color(rgb(0xffffff))),
        )
}
