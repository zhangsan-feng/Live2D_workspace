//! Public integration boundary for 桌宠（Desktop Pet）.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use avatar_core::{Live2DTrackingMode, RenderDimension};
use avatar_pipeline::AppController;
use nsh_core::{
    desktop::WindowKind,
    element::desktop::{self, WindowRef},
};

use crate::{core, ui};

thread_local! {
    static ATTACHED_PET: RefCell<Option<WindowRef>> = const { RefCell::new(None) };
    static ATTACHED_CLICK_THROUGH: Cell<bool> = const { Cell::new(false) };
}

/// Opens (or focuses) the independent transparent desktop pet window attached to an
/// existing `avatar-pipeline` controller. Returns `true` if the pet window is open.
pub fn open_attached(
    controller: AppController,
    on_close: Box<dyn Fn()>,
    on_click_through_change: Box<dyn Fn(bool)>,
) -> bool {
    // Establish ownership before the new window can poll the pointer.
    controller.set_desktop_pet_active(true);
    if controller.pet_effective_dimension() == RenderDimension::Mode2D
        && !matches!(controller.tracking_mode(),
            Live2DTrackingMode::Cursor | Live2DTrackingMode::NaturalStand | Live2DTrackingMode::Still)
    {
        controller.set_live2d_tracking_mode(Live2DTrackingMode::Cursor);
    }

    ATTACHED_CLICK_THROUGH.with(|flag| flag.set(false));
    let on_close = Rc::new(on_close);
    let close_for_event = Rc::clone(&on_close);
    let close_ctrl = controller.clone();
    let failed_ctrl = controller.clone();
    let on_ct = Rc::new(on_click_through_change);
    let ct_for_ui = Rc::clone(&on_ct);
    let opened = desktop::open_window(
        desktop::window()
            .id(ui::PET_WINDOW_ID)
            .kind(WindowKind::Normal)
            .default_size(core::default_pet_size())
            .default_position(ui::pet_default_position())
            .attributes(ui::pet_window_attributes())
            .on_open_change(move |event| {
                if event.open {
                    return;
                }
                ATTACHED_PET.with(|slot| *slot.borrow_mut() = None);
                ATTACHED_CLICK_THROUGH.with(|flag| flag.set(false));
                close_ctrl.set_desktop_pet_active(false);
                close_for_event();
            })
            .content(move || {
                let ct = Rc::clone(&ct_for_ui);
                ui::pet_window_content(
                    controller.clone(),
                    || close_attached(),
                    move |enabled| ct(enabled),
                )
            }),
    );

    if let Some(win) = opened {
        ATTACHED_PET.with(|slot| *slot.borrow_mut() = Some(win));
        true
    } else {
        failed_ctrl.set_desktop_pet_active(false);
        false
    }
}

/// Toggles full-window OS click-through (`WS_EX_TRANSPARENT`) on the attached pet window.
/// When `false`, transparent margins remain click-through while the character body is draggable.
pub fn set_attached_click_through(enabled: bool) {
    ATTACHED_CLICK_THROUGH.with(|flag| flag.set(enabled));
    core::set_pet_window_click_through(core::PET_WINDOW_TITLE, enabled);
}

pub(crate) fn is_attached_click_through() -> bool {
    ATTACHED_CLICK_THROUGH.with(Cell::get)
}

/// Closes the currently open attached desktop pet window, if any.
pub fn close_attached() {
    ATTACHED_CLICK_THROUGH.with(|flag| flag.set(false));
    let win = ATTACHED_PET.with(|slot| slot.borrow_mut().take());
    if let Some(win) = win {
        win.close();
    }
}
