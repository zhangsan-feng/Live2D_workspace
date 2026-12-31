//! 2D bottom playback strip. Both model motion clips and authored node animation use real runtime clocks.
mod lanes;
mod ruler;
mod transport;
use super::{WorkbenchSignals, widgets::*};
use crate::core::AppController;
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Source {
    #[default]
    Nodes,
    Clip,
}
#[derive(Clone, Copy)]
struct Clock {
    time: f32,
    duration: f32,
    playing: bool,
    looping: bool,
}
fn clock(ui: WorkbenchSignals) -> Clock {
    match ui.timeline_source.get() {
        Source::Nodes => {
            let c = ui.node_animation_clock.get();
            Clock {
                time: c.time,
                duration: ui.node_duration.get(),
                playing: c.playing,
                looping: c.looping,
            }
        }
        Source::Clip => {
            let c = ui.motion_timeline.get();
            Clock {
                time: c.time,
                duration: c.duration,
                playing: c.playing,
                looping: c.looping,
            }
        }
    }
}

pub(super) fn panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let label_ctrl = controller.clone();
    view()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(move || px(ui.l2d_dock.timeline_height.get()))
        .overflow_hidden()
        .p(px(5.0))
        .gap(px(3.0))
        .rounded(px(8.0))
        .bg(rgb(L2D_BG_CARD))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .w_full()
                .flex_wrap()
                .child(
                    text("动画时间轴")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .children(
                    [(Source::Nodes, "节点"), (Source::Clip, "动作")]
                        .into_iter()
                        .map(move |(source, label)| {
                            transport::button(
                                label,
                                move || ui.timeline_source.get() == source,
                                move || ui.timeline_source.set(source),
                            )
                        }),
                )
                .child(
                    text(move || {
                        let _ = ui.live2d_revision.get();
                        match ui.timeline_source.get() {
                            Source::Nodes => SharedString::from("节点关键帧"),
                            Source::Clip => SharedString::from(
                                label_ctrl
                                    .live2d_motions()
                                    .get(ui.live2d_motion_idx.get())
                                    .map(|c| c.name_zh.clone())
                                    .unwrap_or_else(|| "未选择动作".into()),
                            ),
                        }
                    })
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY)),
                )
                .child(
                    text(move || {
                        let c = clock(ui);
                        SharedString::from(format!(
                            "{:.2}/{:.2}s · {}f",
                            c.time,
                            c.duration,
                            (c.time * 30.0).round() as u32
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_PRIMARY)),
                ),
        )
        .child(transport::controls(&controller, ui))
        .child(ruler::ruler(controller.clone(), ui))
        .child(lanes::panel(controller, ui))
}
