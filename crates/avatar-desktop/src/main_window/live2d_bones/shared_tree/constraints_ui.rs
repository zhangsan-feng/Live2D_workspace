//! Generic ordered constraints editor, using the existing revision-checked commands.
use super::super::super::{
    live2d_inspector::{l2d_card, l2d_pill_button},
    widgets::*,
};
use super::ui::Target;
use avatar_core::live2d::skeleton2d::*;
use avatar_pipeline::{SkeletonEdit, SkeletonEditorSnapshot};
use nsh_core::prelude::*;

fn action(label: &'static str, callback: impl Fn() + 'static) -> View {
    l2d_pill_button(move || label.into(), || false, callback)
}

pub(super) fn controls(
    t: &Target,
    snap: &SkeletonEditorSnapshot,
    bone: usize,
    target: Signal<usize>,
) -> View {
    let cfg = &snap.rig.evaluation;
    let n = snap.rig.bones.len();
    let dest = target.get().min(n - 1);
    let importer = t.clone();
    let mut card = l2d_card("SP2D · 通用约束")
        .child(
            text(format!(
                "{} 个约束 · {} 个待机波形",
                cfg.constraints.len(),
                cfg.idle.len()
            ))
            .text_xs(),
        )
        .child(action("复制当前自然站立波形", move || {
            importer.import_idle()
        }))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .child(action("目标 -", move || {
                    target.set(dest.saturating_sub(1))
                }))
                .child(text(format!("目标: {}", snap.rig.bones[dest].name)).text_xs())
                .child(action("目标 +", move || {
                    target.set((dest + 1).min(n - 1))
                })),
        );
    if bone != dest {
        let mut row = view().flex().flex_row().flex_wrap().gap(px(4.0));
        let ops = [
            (
                "添加瞄准",
                ConstraintKind::Aim {
                    bone,
                    target: ConstraintTarget::Bone {
                        bone: dest,
                        offset: [0.0; 2],
                    },
                },
            ),
            (
                "复制局部变换",
                ConstraintKind::CopyLocal {
                    bone,
                    source: dest,
                    rotation: true,
                    translation: true,
                    scale: true,
                },
            ),
            (
                "添加 IK",
                ConstraintKind::Ik {
                    effector: bone,
                    target: ConstraintTarget::Bone {
                        bone: dest,
                        offset: [0.0; 2],
                    },
                    chain: 2,
                    bend_positive: true,
                    softness: 0.0,
                    stretch: false,
                    compress: false,
                    scale_y: ScaleYMode::None,
                },
            ),
        ];
        for (label, operation) in ops {
            let mut next = cfg.clone();
            let mut i = 1;
            while next
                .constraints
                .iter()
                .any(|c| c.id == format!("constraint_{i}"))
            {
                i += 1;
            }
            next.constraints.push(RigConstraint {
                id: format!("constraint_{i}"),
                stage: Default::default(),
                mix: 1.0,
                mix_parameter: None,
                operation,
            });
            row = row.child(t.button(label, SkeletonEdit::SetEvaluation(next)));
        }
        card = card.child(row);
    }
    for (i, c) in cfg.constraints.iter().enumerate() {
        if matches!(&c.operation, ConstraintKind::Physics(_)) { continue; }
        let label = match &c.operation {
            ConstraintKind::Aim { .. } => "瞄准",
            ConstraintKind::Ik { .. } => "IK",
            ConstraintKind::CopyLocal { .. } => "局部复制",
            ConstraintKind::Transform { .. } => "变换约束",
            ConstraintKind::Path { .. } => "路径约束",
            ConstraintKind::Physics(_) => "物理弹簧",
        };
        let mut up = cfg.clone();
        up.constraints[i].mix = (c.mix + 0.1).min(1.0);
        let mut down = cfg.clone();
        down.constraints[i].mix = (c.mix - 0.1).max(0.0);
        let mut stage = cfg.clone();
        stage.constraints[i].stage = match c.stage {
            ConstraintStage::BeforePhysics => ConstraintStage::Physics,
            ConstraintStage::Physics => ConstraintStage::AfterPhysics,
            ConstraintStage::AfterPhysics => ConstraintStage::BeforePhysics,
        };
        let mut remove = cfg.clone();
        remove.constraints.remove(i);
        let mut earlier = cfg.clone();
        if i > 0 {
            earlier.constraints.swap(i, i - 1);
        }
        card = card.child(
            view()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    text(format!("{} · {} · {:.0}%", c.id, label, c.mix * 100.0))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_PRIMARY)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(3.0))
                        .child(t.button("权重-", SkeletonEdit::SetEvaluation(down)))
                        .child(t.button("权重+", SkeletonEdit::SetEvaluation(up)))
                        .child(t.button(
                            match c.stage {
                                ConstraintStage::BeforePhysics => "物理前",
                                ConstraintStage::Physics => "物理中",
                                ConstraintStage::AfterPhysics => "物理后",
                            },
                            SkeletonEdit::SetEvaluation(stage),
                        ))
                        .child(t.button("上移", SkeletonEdit::SetEvaluation(earlier)))
                        .child(t.button("删除", SkeletonEdit::SetEvaluation(remove))),
                ),
        );
    }
    card
}
