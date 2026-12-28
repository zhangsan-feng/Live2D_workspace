//! Public integration boundary for OBS broadcast output (`avatar-obs`).

use std::{cell::RefCell, rc::Rc};

use avatar_pipeline::AppController;
use nsh_core::{
    desktop::{WindowFrame, WindowKind, WindowPosition},
    element::desktop::{self, WindowRef},
    prelude::px,
};

use crate::{core, ui};

thread_local! {
    static ATTACHED_OBS: RefCell<Option<WindowRef>> = const { RefCell::new(None) };
}

/// Opens (or keeps open) the dedicated OBS broadcast capture window attached to `controller`.
pub fn open_attached(controller: AppController, on_close: Box<dyn Fn()>) -> bool {
    if ATTACHED_OBS.with(|slot| slot.borrow().is_some()) {
        controller.set_obs_active(true);
        return true;
    }

    let state = controller.obs_channel();
    controller.set_obs_active(true);

    let on_close = Rc::new(on_close);
    let close_for_event = Rc::clone(&on_close);
    let close_ctrl = controller.clone();
    let failed_ctrl = controller.clone();

    let opened = desktop::open_window(
        desktop::window()
            .id(core::OBS_WINDOW_ID)
            .kind(WindowKind::Normal)
            .default_size(core::clamped_window_size(state.width, state.height))
            .default_position(WindowPosition::Center)
            .attributes(ui::obs_window_attributes())
            .on_open_change(move |event| {
                if event.open {
                    return;
                }
                ATTACHED_OBS.with(|slot| *slot.borrow_mut() = None);
                close_ctrl.set_obs_active(false);
                close_for_event();
            })
            .content(move || ui::obs_window_content(controller.clone())),
    );

    if let Some(win) = opened {
        ATTACHED_OBS.with(|slot| *slot.borrow_mut() = Some(win));
        true
    } else {
        failed_ctrl.set_obs_active(false);
        false
    }
}

/// Resizes the currently open OBS broadcast capture window, if any.
pub fn resize_attached(width: u32, height: u32) {
    let target = core::clamped_window_size(width, height);
    ATTACHED_OBS.with(|slot| {
        if let Some(win) = slot.borrow().as_ref() {
            win.set_bounds(WindowFrame {
                x: None,
                y: None,
                width: Some(px(target.width.0)),
                height: Some(px(target.height.0)),
                animated: None,
            });
        }
    });
}

/// Closes the currently open OBS broadcast capture window, if any.
pub fn close_attached() {
    let win = ATTACHED_OBS.with(|slot| slot.borrow_mut().take());
    if let Some(win) = win {
        win.close();
    }
}
