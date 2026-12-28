//! PMX IK target controls in bone properties.
use super::{b3d_action, b3d_toggle, properties_panels::panel_card};
use crate::{
    core::AppController,
    main_window::{WorkbenchSignals, widgets::*},
};
use nsh_core::prelude::*;
pub(super) fn ik_panel(c: AppController, ui: WorkbenchSignals, index: usize) -> impl IntoElement {
    let (enabled, chains) = c.ik_3d(index);
    let toggle = c.clone();
    let w = ui.w3d;
    let mut panel = panel_card()
        .p(px(6.))
        .gap(px(4.))
        .child(
            text("逆向运动学 (IK)")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(B3D_TEXT_PRIMARY)),
        )
        .child(b3d_toggle(
            "启用 IK",
            move || enabled,
            move || {
                if let Err(e) = toggle.set_ik_3d(index, !enabled) {
                    w.set_hint(e)
                }
            },
        ));
    for chain in chains {
        let bone = chain.index;
        panel = panel.child(
            text(chain.name)
                .text_xs()
                .text_color(rgb(B3D_TEXT_SECONDARY)),
        );
        for (axis, label) in ["X", "Y", "Z"].into_iter().enumerate() {
            let a = c.clone();
            let b = c.clone();
            let reset = c.clone();
            let value = chain.translation[axis];
            panel = panel.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        text(format!("{label} {value:.2}"))
                            .text_xs()
                            .text_color(rgb(B3D_TEXT_PRIMARY)),
                    )
                    .child(b3d_action("−", move || {
                        let _ = a.move_ik_target_3d(index, bone, axis, -0.05);
                    }))
                    .child(b3d_action("+", move || {
                        let _ = b.move_ik_target_3d(index, bone, axis, 0.05);
                    }))
                    .child(b3d_action("0", move || {
                        let _ = reset.move_ik_target_3d(index, bone, axis, -value);
                    })),
            );
        }
    }
    panel
}
