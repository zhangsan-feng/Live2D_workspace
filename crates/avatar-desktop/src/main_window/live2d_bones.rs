//! Studio shell for layer-local 2D bone bindings and influence editing.
use super::{
    live2d_inspector::{l2d_card, l2d_pill_button},
    widgets::*,
    WorkbenchSignals,
};
use avatar_core::live2d::bones::{BoneBinding, WEIGHT_GRID, WEIGHT_POINTS};
use avatar_pipeline::{AppController, BoneEdit, SkeletonEditorSnapshot};
use nsh_core::prelude::*;
use std::sync::Arc;
mod shared_tree;
pub(crate) use shared_tree::{
    bone_canvas::BoneDisplayFilter, overlay as skeleton_viewport_overlay,
    EditMode as SkeletonEditMode, LayerFilter as SkeletonLayerFilter,
};

/// Local presentation and pending-command feedback, not a second skeleton state.
#[derive(Clone, Copy)]
pub(crate) struct SkeletonUiSignals {
    pub shared_mode: Signal<bool>,
    pub viewport: Signal<bool>,
    pub selected: Signal<usize>,
    pub layer: Signal<usize>,
    pub layer_filter: Signal<SkeletonLayerFilter>,
    pub bone_filter: Signal<BoneDisplayFilter>,
    pub collider: Signal<usize>,
    pub mode: Signal<SkeletonEditMode>,
    pub busy: Signal<bool>,
    pub status: Signal<SharedString>,
    pub snapshot: Signal<Option<Arc<SkeletonEditorSnapshot>>>,
    pub radius: Signal<f32>,
    pub strength: Signal<f32>,
    pub erase: Signal<bool>,
}
impl SkeletonUiSignals {
    pub(crate) fn new() -> Self {
        Self {
            shared_mode: signal(true),
            viewport: signal(false),
            selected: signal(0),
            layer: signal(0),
            layer_filter: signal(SkeletonLayerFilter::All),
            bone_filter: signal(BoneDisplayFilter::All),
            collider: signal(0),
            mode: signal(SkeletonEditMode::Select),
            busy: signal(false),
            status: signal("创建骨骼树并选择需要绑定的图层".into()),
            snapshot: nsh_core::element::signal_with(None, nsh_core::element::SignalEquals::Never),
            radius: signal(0.18),
            strength: signal(0.5),
            erase: signal(false),
        }
    }
    pub(crate) fn present(self, next: SkeletonEditorSnapshot) {
        if let Some(old) = self.snapshot.get() {
            if old.revision > next.revision
                || (old.revision == next.revision
                    && (old.tree_revision > next.tree_revision
                        || old.legacy_revision > next.legacy_revision))
            {
                return;
            }
            if old.revision == next.revision
                && old.tree_revision == next.tree_revision
                && old.legacy_revision == next.legacy_revision
                && old.zoom == next.zoom
                && old.pan == next.pan
            {
                return;
            }
        }
        self.snapshot.set(Some(Arc::new(next)));
    }
    pub(crate) fn present_edit(self, next: SkeletonEditorSnapshot) {
        if self.snapshot.get().is_none_or(|old| {
            old.revision < next.revision
                || old.tree_revision < next.tree_revision
                || old.legacy_revision < next.legacy_revision
        }) {
            self.present(next);
        }
    }
}

#[derive(Clone)]
struct EditTarget {
    controller: AppController,
    revision: u64,
    layer: String,
    status: Signal<SharedString>,
    ui: SkeletonUiSignals,
}
impl EditTarget {
    fn edit(&self, edit: BoneEdit) {
        let layer = self.layer.clone();
        self.run(move |c, r| {
            c.edit_bone_binding(r, &layer, edit).map(|changed| {
                if changed {
                    "已修改（请保存）".into()
                } else {
                    "无变化".into()
                }
            })
        });
    }
    fn run(
        &self,
        work: impl FnOnce(AppController, u64) -> Result<String, String> + Send + 'static,
    ) {
        if self.ui.busy.get() {
            self.status.set("上一条编辑仍在处理，请稍候".into());
            return;
        }
        self.ui.busy.set(true);
        self.status.set("后台处理中…".into());
        let c = self.controller.clone();
        let r = self.revision;
        let ui = self.ui;
        let status = self.status;
        spawn(async move {
            let (result, snap) = crate::background_task::BlockingTask::spawn(move || {
                let result = work(c.clone(), r);
                (result, c.skeleton_editor_snapshot())
            })
            .await;
            ui.present_edit(snap);
            status.set(result.unwrap_or_else(|e| e).into());
            ui.busy.set(false);
        });
    }
    fn button(&self, label: impl Into<SharedString>, edit: BoneEdit) -> View {
        let target = self.clone();
        let label = label.into();
        l2d_pill_button(move || label.clone(), || false, move || target.edit(edit))
    }
}

pub fn tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let shared = ui.skeleton_ui.shared_mode;
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(4.0))
                .child(l2d_pill_button(
                    || "共享骨骼树".into(),
                    move || shared.get(),
                    move || shared.set(true),
                ))
                .child(l2d_pill_button(
                    || "旧版图层骨骼".into(),
                    move || !shared.get(),
                    move || shared.set(false),
                )),
        )
        .child(dynamic(move || {
            if shared.get() {
                vec![shared_tree::tab(controller.clone(), ui).into_element()]
            } else {
                vec![legacy_tab(controller.clone(), ui).into_element()]
            }
        }))
}

fn legacy_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let layer = signal(0usize);
    let bone = signal(0usize);
    let joint = signal(0usize);
    let subtract = signal(false);
    let show_layers = signal(false);
    let status = signal(SharedString::from("选择图层后创建骨骼链"));
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(8.0))
        .child(
            text(move || status.get())
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
        .child(dynamic(move || {
            let Some(snap) = ui.skeleton_ui.snapshot.get() else {
                return vec![text("正在读取骨骼快照…").into_element()];
            };
            let (revision, rig, layers) = (snap.revision, &snap.legacy, &snap.layers);
            if layers.is_empty() {
                return vec![text("请先加载角色").into_element()];
            }
            let count = layers.len();
            let index = layer.get().min(count - 1);
            let entry = &layers[index];
            let mut elements = vec![];
            let label = SharedString::from(format!(
                "{}  ({}/{})",
                entry.name_zh,
                index + 1,
                layers.len()
            ));
            let mut picker = l2d_card("图层").child(text(label).text_xs()).child(
                view()
                    .flex()
                    .flex_row()
                    .gap(px(4.0))
                    .child(l2d_pill_button(
                        || SharedString::from("上一层"),
                        || false,
                        move || {
                            layer.set(index.saturating_sub(1));
                            bone.set(0);
                            joint.set(0);
                        },
                    ))
                    .child(l2d_pill_button(
                        || SharedString::from("下一层"),
                        || false,
                        move || {
                            layer.set((index + 1).min(count - 1));
                            bone.set(0);
                            joint.set(0);
                        },
                    ))
                    .child(l2d_pill_button(
                        || SharedString::from("列表"),
                        move || show_layers.get(),
                        move || show_layers.update(|v| *v = !*v),
                    )),
            );
            if show_layers.get() {
                picker = picker.child(view().flex().flex_col().gap(px(3.0)).children(
                    layers.iter().enumerate().map(|(i, l)| {
                        let label = SharedString::from(format!(
                            "{}{}",
                            if rig.contains_key(&l.id) { "● " } else { "" },
                            l.name_zh
                        ));
                        l2d_pill_button(
                            move || label.clone(),
                            move || index == i,
                            move || {
                                layer.set(i);
                                bone.set(0);
                                joint.set(0);
                                show_layers.set(false);
                            },
                        )
                        .into_element()
                    }),
                ));
            }
            elements.push(picker.into_element());
            let target = EditTarget {
                controller: controller.clone(),
                revision,
                layer: entry.id.clone(),
                status,
                ui: ui.skeleton_ui,
            };
            let saver = target.clone();
            elements.push(
                l2d_pill_button(
                    || SharedString::from("保存当前角色骨骼配置"),
                    || false,
                    move || {
                        saver.run(|c, r| c.save_bone_bindings(r).map(|_| "已保存".into()));
                    },
                )
                .into_element(),
            );
            if let Some(b) = rig.get(&entry.id) {
                elements.push(chain_editor(&target, b, bone, joint).into_element());
                elements.push(weight_editor(&target, b, bone, subtract).into_element());
                elements.push(physics_editor(&target, b).into_element());
            } else {
                elements.push(
                    target
                        .button("创建 3 段动态骨骼", BoneEdit::Create)
                        .into_element(),
                );
            }
            elements
        }))
}

fn chain_editor(
    t: &EditTarget,
    b: &BoneBinding,
    bone: Signal<usize>,
    joint: Signal<usize>,
) -> View {
    let selected = bone.get().min(b.bone_count() - 1);
    let j = joint.get().min(b.joints.len() - 1);
    let pos = b.joints[j];
    let rotation = b.rotations[selected];
    let mut card =
        l2d_card("骨骼链 / FK")
            .child(chain_preview(b, selected, j, bone, joint))
            .child(view().flex().flex_row().flex_wrap().gap(px(3.0)).children(
                (0..b.bone_count()).map(|i| {
                    l2d_pill_button(
                        move || SharedString::from(format!("B{}", i + 1)),
                        move || selected == i,
                        move || bone.set(i),
                    )
                    .into_element()
                }),
            ))
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(3.0))
                    .child(t.button(
                        if b.enabled {
                            "绑定: 开"
                        } else {
                            "绑定: 关"
                        },
                        BoneEdit::Enabled(!b.enabled),
                    ))
                    .child(t.button("增加骨骼", BoneEdit::AddJoint))
                    .child(t.button("减少骨骼", BoneEdit::RemoveJoint))
                    .child(t.button("解除绑定", BoneEdit::Remove)),
            )
            .child(text("关节坐标：图层左上 (0,0)，右下 (1,1)").text_xs())
            .child(view().flex().flex_row().flex_wrap().gap(px(3.0)).children(
                (0..b.joints.len()).map(|i| {
                    l2d_pill_button(
                        move || SharedString::from(format!("J{i}")),
                        move || j == i,
                        move || joint.set(i),
                    )
                    .into_element()
                }),
            ));
    for (axis, name) in [(0, "X"), (1, "Y")] {
        let mut lo = pos;
        let mut hi = pos;
        lo[axis] = (lo[axis] - 0.05).max(0.0);
        hi[axis] = (hi[axis] + 0.05).min(1.0);
        card = card.child(step_row(
            t,
            format!("{name} {:.2}", pos[axis]),
            BoneEdit::MoveJoint {
                joint: j,
                position: lo,
            },
            BoneEdit::MoveJoint {
                joint: j,
                position: hi,
            },
        ));
    }
    card.child(step_row(
        t,
        format!("旋转 {:.0}°", rotation.to_degrees()),
        BoneEdit::Rotate {
            bone: selected,
            radians: (rotation - 0.087266).max(-std::f32::consts::PI),
        },
        BoneEdit::Rotate {
            bone: selected,
            radians: (rotation + 0.087266).min(std::f32::consts::PI),
        },
    ))
    .child(t.button(
        "旋转归零",
        BoneEdit::Rotate {
            bone: selected,
            radians: 0.0,
        },
    ))
}

/// Compact UV-space rest skeleton. Joint markers select the corresponding editor control.
fn chain_preview(
    b: &BoneBinding,
    selected: usize,
    selected_joint: usize,
    bone: Signal<usize>,
    joint: Signal<usize>,
) -> View {
    use shared_tree::bone_canvas::{BoneVisualRole, DrawConfig, draw_bone};
    const SIZE: f32 = 152.0;
    const PAD: f32 = 14.0;
    let total = SIZE + PAD * 2.0;
    let cfg = DrawConfig {
        compact: true,
        with_halo: false,
    };
    let mut painter = Painter::new();
    for (i, pair) in b.joints.windows(2).enumerate() {
        if i == selected {
            continue;
        }
        let a = [PAD + pair[0][0] * SIZE, PAD + pair[0][1] * SIZE];
        let z = [PAD + pair[1][0] * SIZE, PAD + pair[1][1] * SIZE];
        painter = draw_bone(painter, a, z, BoneVisualRole::Control, cfg);
    }
    if let Some(pair) = b.joints.windows(2).nth(selected) {
        let a = [PAD + pair[0][0] * SIZE, PAD + pair[0][1] * SIZE];
        let z = [PAD + pair[1][0] * SIZE, PAD + pair[1][1] * SIZE];
        painter = draw_bone(painter, a, z, BoneVisualRole::Selected, cfg);
    }
    let mut diagram = view()
        .relative()
        .w(px(total))
        .h(px(total))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .rounded(px(6.0))
        .child(
            canvas(painter)
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(total))
                .h(px(total))
                .pointer_events(PointerEvents::None),
        );
    for (i, p) in b.joints.iter().enumerate() {
        let last = b.bone_count() - 1;
        diagram = diagram.child(
            view()
                .absolute()
                .left(px(PAD + p[0] * SIZE - 8.0))
                .top(px(PAD + p[1] * SIZE - 8.0))
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(8.0))
                .bg(rgb(if i == selected_joint {
                    0xea580c
                } else {
                    0x475569
                }))
                .border(px(1.0))
                .border_color(rgb(0xffffff))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_press(move || {
                    joint.set(i);
                    bone.set(i.min(last));
                })
                .child(text(format!("{i}")).text_xs().text_color(rgb(0xffffff))),
        );
    }
    view().w_full().items_center().child(diagram)
}

fn weight_editor(
    t: &EditTarget,
    b: &BoneBinding,
    bone: Signal<usize>,
    subtract: Signal<bool>,
) -> View {
    let selected = bone.get().min(b.bone_count() - 1);
    let minus = subtract.get();
    l2d_card("权重编辑（图层 UV 网格）")
        .child(
            text(format!(
                "B{} 权重：点击格点 ±10%；红色越深影响越大",
                selected + 1
            ))
            .text_xs(),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(4.0))
                .child(l2d_pill_button(
                    || SharedString::from("增加"),
                    move || !subtract.get(),
                    move || subtract.set(false),
                ))
                .child(l2d_pill_button(
                    || SharedString::from("减少"),
                    move || subtract.get(),
                    move || subtract.set(true),
                ))
                .child(t.button("自动权重", BoneEdit::AutoWeights)),
        )
        .child(
            view()
                .grid()
                .grid_cols(WEIGHT_GRID as u16)
                .gap(px(3.0))
                .children((0..WEIGHT_POINTS).map(|i| {
                    let w = b.weights[i][selected];
                    let target = t.clone();
                    let color = 0x303036 + (((w * 170.0) as u32) << 16);
                    view()
                        .h(px(32.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(4.0))
                        .bg(rgb(color))
                        .cursor_pointer()
                        .on_press(move || {
                            target.edit(BoneEdit::Weight {
                                point: i,
                                bone: selected,
                                value: (w + if minus { -0.1 } else { 0.1 }).clamp(0.0, 1.0),
                            })
                        })
                        .child(
                            text(format!("{:.0}", w * 100.0))
                                .text_xs()
                                .text_color(rgb(0xffffff)),
                        )
                        .into_element()
                })),
        )
        .child(
            text("未分配权重保留原变形；各骨骼权重总和不超过 100%。")
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
}

fn step_row(t: &EditTarget, label: String, dec: BoneEdit, inc: BoneEdit) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .child(text(label).text_xs())
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(t.button("−", dec))
                .child(t.button("+", inc)),
        )
}

fn physics_editor(t: &EditTarget, b: &BoneBinding) -> View {
    let values = [b.stiffness, b.damping, b.wind, b.gravity, b.limit];
    let command = |v: [f32; 5]| BoneEdit::Physics {
        stiffness: v[0],
        damping: v[1],
        wind: v[2],
        gravity: v[3],
        limit: v[4],
    };
    let mut card = l2d_card("动态骨骼物理").child(t.button(
        if b.dynamic {
            "动态: 开"
        } else {
            "动态: 关"
        },
        BoneEdit::Dynamic(!b.dynamic),
    ));
    // Keep the serialized wind field unchanged for older rigs, but ambient
    // wind is disabled and no longer an editable simulation control.
    for (i, name, step, min, max) in [
        (0, "刚度", 2.0, 1.0, 80.0),
        (1, "阻尼", 0.5, 1.0, 20.0),
        (3, "重力", 1.0, 0.0, 30.0),
        (4, "角度限制(rad)", 0.05, 0.05, 1.5),
    ] {
        let mut lo = values;
        let mut hi = values;
        lo[i] = (lo[i] - step).max(min);
        hi[i] = (hi[i] + step).min(max);
        card = card.child(step_row(
            t,
            format!("{name} {:.2}", values[i]),
            command(lo),
            command(hi),
        ));
    }
    card
}
