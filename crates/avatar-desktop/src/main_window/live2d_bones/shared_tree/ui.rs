//! Native shell only. Commands are serialized by the pipeline and executed off the UI thread.
use super::super::super::{
    live2d_inspector::{l2d_card, l2d_pill_button},
    widgets::*,
    WorkbenchSignals,
};
use avatar_core::live2d::skeleton2d::*;
use avatar_pipeline::{AppController, SkeletonEdit, SkeletonEditorSnapshot};
use nsh_core::prelude::*;

#[derive(Clone)]
pub(super) struct Target {
    controller: AppController,
    revision: u64,
    tree_revision: u64,
    busy: Signal<bool>,
    status: Signal<SharedString>,
    ui: super::super::SkeletonUiSignals,
}
impl Target {
    pub(super) fn new(
        controller: AppController,
        snap: &SkeletonEditorSnapshot,
        ui: WorkbenchSignals,
    ) -> Self {
        Self {
            controller,
            revision: snap.revision,
            tree_revision: snap.tree_revision,
            busy: ui.skeleton_ui.busy,
            status: ui.skeleton_ui.status,
            ui: ui.skeleton_ui,
        }
    }
    pub(super) fn ready(&self) -> bool {
        !self.busy.get()
    }
    fn run(
        &self,
        work: impl FnOnce(AppController, u64) -> Result<String, String> + Send + 'static,
    ) {
        if self.busy.get() {
            self.status.set("上一条编辑仍在处理，请稍候".into());
            return;
        }
        self.busy.set(true);
        self.status.set("后台处理中…".into());
        let controller = self.controller.clone();
        let rev = self.revision;
        let busy = self.busy;
        let status = self.status;
        let ui = self.ui;
        spawn(async move {
            let (result, snapshot) = crate::background_task::BlockingTask::spawn(move || {
                let result = work(controller.clone(), rev);
                (result, controller.skeleton_editor_snapshot())
            })
            .await;
            ui.present_edit(snapshot);
            status.set(SharedString::from(result.unwrap_or_else(|e| e)));
            busy.set(false);
        });
    }
    pub(super) fn edit(&self, edit: SkeletonEdit) {
        let tree = self.tree_revision;
        self.run(move |c, r| {
            c.edit_skeleton2d(r, tree, edit).map(|changed| {
                if changed {
                    "已修改（请保存）".into()
                } else {
                    "无变化".into()
                }
            })
        });
    }
    pub(super) fn import_idle(&self) {
        let tree=self.tree_revision;
        self.run(move |c,r|c.import_sp2d_idle(r,tree).map(|_|"已复制当前自然站立波形，请保存骨骼配置".into()));
    }
    fn save(&self) {
        self.run(|c, r| c.save_bone_bindings(r).map(|_| "骨骼与权重已保存".into()));
    }
    fn export_package(&self) {
        self.run(|c, r| {
            c.export_skeleton_to_package(r)
                .map(|_| "已导出 skeleton2d.json 到模型包".into())
        });
    }
    fn generate_template(&self) {
        let tree = self.tree_revision;
        self.run(move |c, r| {
            c.generate_default_skeleton2d(r, tree).map(|changed| {
                if changed {
                    "已按角色锚点生成默认骨架（请保存或导出）".into()
                } else {
                    "当前已是默认骨架".into()
                }
            })
        });
    }
    pub(super) fn button(&self, label: impl Into<SharedString>, edit: SkeletonEdit) -> View {
        let target = self.clone();
        let label = label.into();
        l2d_pill_button(
            move || label.clone(),
            || false,
            move || target.edit(edit.clone()),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditMode {
    Select,
    Head,
    Tail,
    Ik,
    #[allow(dead_code)] // Internal collider editing mode; not exposed in the workbench.
    Collider,
    Paint,
}

pub(crate) fn tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let selected = ui.skeleton_ui.selected;
    let layer = ui.skeleton_ui.layer;
    let show_layers = signal(false);
    let constraint_target=signal(0usize);
    let collider = ui.skeleton_ui.collider;
    let mode = ui.skeleton_ui.mode;
    let radius = ui.skeleton_ui.radius;
    let strength = ui.skeleton_ui.strength;
    let erase = ui.skeleton_ui.erase;
    let status = ui.skeleton_ui.status;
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
            if snap.layers.is_empty() || snap.canvas.iter().any(|x| *x <= 0.0) {
                return vec![text("请先加载角色").into_element()];
            }
            let t = Target::new(controller.clone(), &snap, ui);
            let mut result = vec![];
            let saver = t.clone();
            let exporter = t.clone();
            result.push(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(4.0))
                    .child(l2d_pill_button(
                        || "保存全部骨骼绑定".into(),
                        || false,
                        move || saver.save(),
                    ))
                    .child(l2d_pill_button(
                        || "导出模型包骨架".into(),
                        || false,
                        move || exporter.export_package(),
                    ))
                    .into_element(),
            );
            result.push(
                l2d_pill_button(
                    || "主视角骨骼编辑".into(),
                    move || ui.skeleton_ui.viewport.get(),
                    move || {
                        let next = !ui.skeleton_ui.viewport.get();
                        if next {
                            ui.warp_editor.reset();
                        }
                        ui.skeleton_ui.viewport.set(next);
                    },
                )
                .into_element(),
            );
            if ui.skeleton_ui.viewport.get() {
                result.push(
                    text("骨骼以绑定画布坐标显示；建议在中性姿态编辑。关闭视角编辑恢复平移。")
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_SECONDARY))
                        .into_element(),
                );
            }
            let n = snap.rig.bones.len();
            result.push(tree(&t, &snap, selected, collider, mode, ui.l2d_dock.layer_editor_width()).into_element());
            if n == 0 {
                return result;
            }
            let id = selected.get().min(n - 1);
            result.push(bone_controls(&t, &snap, id, mode).into_element());
            if snap.rig.evaluation.generic() {
                result.push(super::constraints_ui::controls(&t,&snap,id,constraint_target).into_element());
            }
            result.push(
                super::layers::controls(
                    &t,
                    &snap,
                    id,
                    layer,
                    ui.skeleton_ui.layer_filter,
                    show_layers,
                )
                .into_element(),
            );
            let layer_id = &snap.layers[layer.get().min(snap.layers.len() - 1)].id;
            if let Some(skin) = snap.rig.layers.get(layer_id) {
                result.push(
                    super::brush::editor(
                        &t,
                        layer_id,
                        id,
                        skin,
                        radius,
                        strength,
                        erase,
                        ui.skeleton_ui,
                    )
                    .into_element(),
                );
            }
            result
        }))
}

fn tree(
    t: &Target,
    snap: &SkeletonEditorSnapshot,
    selected: Signal<usize>,
    collider: Signal<usize>,
    mode: Signal<EditMode>,
    panel_width: f32,
) -> View {
    let [w, h] = snap.canvas;
    let n = snap.rig.bones.len();
    let tmpl = t.clone();
    let mut card = l2d_card("共享骨骼树")
        .child(text(format!("{} 骨骼 · {} 绑定图层", n, snap.rig.layers.len())).text_xs())
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .child(l2d_pill_button(
                    || "生成人体+服装骨架".into(),
                    || false,
                    move || tmpl.generate_template(),
                ))
                .child(t.button(
                    "新增根骨骼",
                    SkeletonEdit::AddBone {
                        parent: None,
                        head: [w * 0.5, h * 0.4],
                        tail: [w * 0.5, h * 0.5],
                    },
                ))
                .child(t.button(
                    if snap.rig.evaluation.generic() { "SP2D: 通用求解 · 切换兼容" } else { "SP2D: 兼容求解 · 切换通用" },
                    SkeletonEdit::SetEvaluationMode(if snap.rig.evaluation.generic() {
                        avatar_core::live2d::skeleton2d::EvaluationMode::Legacy
                    } else { avatar_core::live2d::skeleton2d::EvaluationMode::Generic }),
                )),
        );
    if n == 0 {
        return card;
    }
    let id = selected.get().min(n - 1);
    let bone = &snap.rig.bones[id];
    card = card.child(
        view()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(4.0))
            .child(t.button(
                "新增子骨骼",
                SkeletonEdit::AddBone {
                    parent: Some(id),
                    head: bone.tail,
                    tail: add(bone.tail, mul(sub(bone.tail, bone.head), 0.65)),
                },
            ))
            .child(t.button("删除末端", SkeletonEdit::RemoveLeaf(id))),
    );
    card = card.child(super::diagram::editor(
        t,
        snap,
        id,
        selected,
        collider,
        mode,
        t.ui.bone_filter,
        t.ui.bind_artwork,
        (panel_width - 64.0).clamp(180.0, 260.0),
    ));
    let visible = super::bone_canvas::visible_bones(snap, id, t.ui.bone_filter.get());
    card = card.child(view().flex().flex_col().gap(px(2.0)).children(
        snap.rig.bones.iter().enumerate().filter(|(i, _)| visible[*i]).map(|(i, b)| {
            let mut depth = 0;
            let mut p = b.parent;
            while let Some(parent) = p {
                depth += 1;
                p = snap.rig.bones[parent].parent;
            }
            let tag = if b.dynamic {
                " · 物理"
            } else if b.has_any_driver() {
                " · 驱动"
            } else {
                ""
            };
            let label: SharedString =
                format!("{}{} {}{}", "  ".repeat(depth.min(8)), i + 1, b.name, tag).into();
            l2d_pill_button(
                move || label.clone(),
                move || id == i,
                move || {
                    selected.set(i);
                    mode.set(EditMode::Select);
                },
            )
            .into_element()
        }),
    ));
    card
    .child(
        view().flex().flex_row().flex_wrap().gap(px(3.0)).children(
            [
                ("选择", EditMode::Select),
                ("移动根", EditMode::Head),
                ("移动尾", EditMode::Tail),
                ("IK 目标", EditMode::Ik),
            ]
            .into_iter()
            .map(|(label, m)| {
                l2d_pill_button(
                    move || label.into(),
                    move || mode.get() == m,
                    move || mode.set(m),
                )
                .into_element()
            }),
        ),
    )
    .child(
        text(
            "按功能分色：绿=主动驱动，蓝=普通控制，紫=物理从动，橙=当前选中；选中骨骼自动高亮父骨 A 与带动子骨 B。",
        )
        .text_xs()
        .text_color(rgb(L2D_TEXT_SECONDARY)),
    )
}

fn bone_controls(
    t: &Target,
    snap: &SkeletonEditorSnapshot,
    id: usize,
    mode: Signal<EditMode>,
) -> View {
    let b = &snap.rig.bones[id];
    let step = 10f32.to_radians();
    let mut card = l2d_card("关节 / FK / IK").child(
        text(format!(
            "{} · 父节点 {}",
            b.name,
            b.parent.map_or("根".into(), |p| format!("{}", p + 1))
        ))
        .text_xs(),
    );
    if snap.rig.bones.len() > 1 {
        let candidates: Vec<_> = (0..snap.rig.bones.len())
            .filter(|i| {
                let mut p = Some(*i);
                while let Some(j) = p {
                    if j == id {
                        return false;
                    }
                    p = snap.rig.bones[j].parent;
                }
                true
            })
            .collect();
        let next = b
            .parent
            .and_then(|p| candidates.iter().position(|i| *i == p))
            .map_or(0, |pos| pos + 1);
        if let Some(&next) = candidates.get(next % candidates.len().max(1)) {
            card = card.child(
                view()
                    .flex()
                    .flex_row()
                    .gap(px(3.0))
                    .child(t.button(
                        format!("设父节点 {}", next + 1),
                        SkeletonEdit::Reparent {
                            bone: id,
                            parent: Some(next),
                        },
                    ))
                    .child(t.button(
                        "设为根",
                        SkeletonEdit::Reparent {
                            bone: id,
                            parent: None,
                        },
                    )),
            );
        } else if b.parent.is_some() {
            card = card.child(t.button(
                "设为根",
                SkeletonEdit::Reparent {
                    bone: id,
                    parent: None,
                },
            ));
        }
    }
    card = card.child(step_row(
        t,
        format!("旋转 {:.0}°", b.rotation.to_degrees()),
        SkeletonEdit::Rotate {
            bone: id,
            angle: b.clamp(b.rotation - step),
        },
        SkeletonEdit::Rotate {
            bone: id,
            angle: b.clamp(b.rotation + step),
        },
    ));
    card = card.child(step_row(
        t,
        format!("最小角 {:.0}°", b.min_angle.to_degrees()),
        SkeletonEdit::Limits {
            bone: id,
            min: (b.min_angle - step).max(-std::f32::consts::PI),
            max: b.max_angle,
        },
        SkeletonEdit::Limits {
            bone: id,
            min: (b.min_angle + step).min(b.max_angle),
            max: b.max_angle,
        },
    ));
    card = card.child(step_row(
        t,
        format!("最大角 {:.0}°", b.max_angle.to_degrees()),
        SkeletonEdit::Limits {
            bone: id,
            min: b.min_angle,
            max: (b.max_angle - step).max(b.min_angle),
        },
        SkeletonEdit::Limits {
            bone: id,
            min: b.min_angle,
            max: (b.max_angle + step).min(std::f32::consts::PI),
        },
    ));
    if let Some(ik) = snap.rig.ik.iter().find(|v| v.effector == id).copied() {
        card = card
            .child(step_row(
                t,
                format!("IK 链长 {}", ik.chain_len),
                SkeletonEdit::SetIk(IkTarget {
                    chain_len: ik.chain_len.saturating_sub(1).max(1),
                    ..ik
                }),
                SkeletonEdit::SetIk(IkTarget {
                    chain_len: (ik.chain_len + 1).min(MAX_IK_CHAIN),
                    ..ik
                }),
            ))
            .child(t.button("移除 IK", SkeletonEdit::RemoveIk(id)));
    } else {
        card = card.child(l2d_pill_button(
            || "在画布设置 IK 目标".into(),
            move || mode.get() == EditMode::Ik,
            move || mode.set(EditMode::Ik),
        ));
    }
    let anchor_label = |a: BoneAnchor| match a {
        BoneAnchor::None => "无/继承",
        BoneAnchor::Head => "头部",
        BoneAnchor::Neck => "颈部",
        BoneAnchor::Body => "身体",
    };
    let current_anchor = b.anchor;
    let eff = snap.rig.effective_anchor(id);
    card = card
        .child(
            text(format!(
                "FFD 锚点跟随：{}（生效：{}）",
                anchor_label(current_anchor),
                anchor_label(eff)
            ))
            .text_xs(),
        )
        .child(
            view().flex().flex_row().flex_wrap().gap(px(3.0)).children(
                [
                    BoneAnchor::None,
                    BoneAnchor::Head,
                    BoneAnchor::Neck,
                    BoneAnchor::Body,
                ]
                .into_iter()
                .map(move |a| {
                    let target = t.clone();
                    l2d_pill_button(
                        move || anchor_label(a).into(),
                        move || current_anchor == a,
                        move || {
                            target.edit(SkeletonEdit::SetAnchor {
                                bone: id,
                                anchor: a,
                            })
                        },
                    )
                    .into_element()
                }),
            ),
        );
    card
}

fn step_row(t: &Target, label: String, dec: SkeletonEdit, inc: SkeletonEdit) -> View {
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
                .gap(px(3.))
                .child(t.button("−", dec))
                .child(t.button("+", inc)),
        )
}
