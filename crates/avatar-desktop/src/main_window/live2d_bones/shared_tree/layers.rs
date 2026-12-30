//! Group-filtered layer binding, batch operations, and automatic weight controls
//! tailored for both 50-layer and 300+ layer Live2D models.
use super::super::super::{
    live2d_inspector::{l2d_card, l2d_pill_button},
    widgets::*,
};
use super::ui::Target;
use avatar_core::live2d::skeleton2d::{SkeletonRig, subtree_bones};
use avatar_pipeline::{SkeletonEdit, SkeletonEditorSnapshot, live2d_data::Live2DLayerInfo};
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum LayerFilter {
    #[default]
    All,
    Hair,
    Accessory,
    Body,
    Head,
    Face,
    Bound,
}

impl LayerFilter {
    const ALL: &'static [Self] = &[
        Self::All,
        Self::Hair,
        Self::Accessory,
        Self::Body,
        Self::Head,
        Self::Face,
        Self::Bound,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Hair => "头发",
            Self::Accessory => "饰品",
            Self::Body => "身体",
            Self::Head => "头部",
            Self::Face => "五官",
            Self::Bound => "已绑",
        }
    }

    fn matches(self, layer: &Live2DLayerInfo, rig: &SkeletonRig) -> bool {
        match self {
            Self::All => true,
            Self::Hair => layer.group == "hair",
            Self::Accessory => layer.group == "accessory",
            Self::Body => layer.group == "body",
            Self::Head => layer.group == "head",
            Self::Face => layer.group == "face",
            Self::Bound => rig.layers.contains_key(&layer.id),
        }
    }
}

pub(super) fn controls(
    t: &Target,
    snap: &SkeletonEditorSnapshot,
    bone_id: usize,
    layer: Signal<usize>,
    filter: Signal<LayerFilter>,
    show: Signal<bool>,
) -> View {
    let active_filter = filter.get();
    let filtered: Vec<(usize, &Live2DLayerInfo)> = snap
        .layers
        .iter()
        .enumerate()
        .filter(|(_, p)| active_filter.matches(p, &snap.rig))
        .collect();
    let bound_in_filter = filtered
        .iter()
        .filter(|(_, p)| snap.rig.layers.contains_key(&p.id))
        .count();

    let mut card = l2d_card("多图层绑定（支持 300+ 层分组）")
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(3.0))
                .children(LayerFilter::ALL.iter().copied().map(|f| {
                    l2d_pill_button(
                        move || f.label().into(),
                        move || filter.get() == f,
                        move || {
                            filter.set(f);
                            show.set(false);
                        },
                    )
                    .into_element()
                })),
        )
        .child(
            text(format!(
                "{}：{} 层（已绑 {} 层）",
                active_filter.label(),
                filtered.len(),
                bound_in_filter
            ))
            .text_xs()
            .text_color(rgb(L2D_TEXT_SECONDARY)),
        );

    if filtered.is_empty() {
        return card.child(text("当前分组暂无图层").text_xs());
    }

    let current_global = layer.get().min(snap.layers.len() - 1);
    let pos_in_filtered = filtered
        .iter()
        .position(|(gi, _)| *gi == current_global)
        .unwrap_or(0);
    let (selected_global, part) = filtered[pos_in_filtered];
    if selected_global != current_global {
        layer.set(selected_global);
    }

    let prev_global = filtered[pos_in_filtered.saturating_sub(1)].0;
    let next_global = filtered[(pos_in_filtered + 1).min(filtered.len() - 1)].0;
    let bound = snap.rig.layers.contains_key(&part.id);

    card = card
        .child(
            text(format!(
                "{} ({}/{})",
                part.name_zh,
                pos_in_filtered + 1,
                filtered.len()
            ))
            .text_xs(),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(l2d_pill_button(
                    || "上一层".into(),
                    || false,
                    move || layer.set(prev_global),
                ))
                .child(l2d_pill_button(
                    || "下一层".into(),
                    || false,
                    move || layer.set(next_global),
                ))
                .child(l2d_pill_button(
                    || "列表".into(),
                    move || show.get(),
                    move || show.update(|v| *v = !*v),
                )),
        );

    if show.get() {
        card = card.child(
            scroll()
                .max_h(px(180.0))
                .w_full()
                .child(view().flex().flex_col().gap(px(2.0)).children(
                    filtered.iter().map(|&(gi, p)| {
                        let label: SharedString = format!(
                            "{}{}",
                            if snap.rig.layers.contains_key(&p.id) {
                                "✓ "
                            } else {
                                ""
                            },
                            p.name_zh
                        )
                        .into();
                        l2d_pill_button(
                            move || label.clone(),
                            move || selected_global == gi,
                            move || {
                                layer.set(gi);
                                show.set(false);
                            },
                        )
                        .into_element()
                    }),
                )),
        );
    }

    let branch = subtree_bones(&snap.rig, bone_id);
    let parent_name = snap
        .rig
        .bones
        .get(bone_id)
        .map(|b| b.name.as_str())
        .unwrap_or("当前骨");
    card = card.child(
        view()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(3.0))
            .child(t.button(
                format!("挂到「{}」下建物理子骨", parent_name),
                SkeletonEdit::CreateLayerBone {
                    parent: Some(bone_id),
                    layer: part.id.clone(),
                    name: part.name_zh.clone(),
                    bounds: part.bounds,
                    dynamic: true,
                },
            ))
            .child(t.button(
                format!("挂到「{}」下建控制子骨", parent_name),
                SkeletonEdit::CreateLayerBone {
                    parent: Some(bone_id),
                    layer: part.id.clone(),
                    name: part.name_zh.clone(),
                    bounds: part.bounds,
                    dynamic: false,
                },
            )),
    );
    if bound {
        card = card.child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(3.0))
                .child(t.button(
                    "分支自动权重",
                    SkeletonEdit::AutoWeight {
                        layer: part.id.clone(),
                        bounds: part.bounds,
                        bones: branch,
                    },
                ))
                .child(t.button(
                    "全树自动权重",
                    SkeletonEdit::AutoWeight {
                        layer: part.id.clone(),
                        bounds: part.bounds,
                        bones: Vec::new(),
                    },
                ))
                .child(t.button(
                    "解除共享绑定",
                    SkeletonEdit::Unbind {
                        layer: part.id.clone(),
                    },
                )),
        );
    } else {
        card = card.child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(3.0))
                .child(t.button(
                    format!("绑定至骨骼 {}", bone_id + 1),
                    SkeletonEdit::Bind {
                        layer: part.id.clone(),
                        bone: bone_id,
                    },
                ))
                .child(t.button(
                    "分支自动权重绑定",
                    SkeletonEdit::AutoWeight {
                        layer: part.id.clone(),
                        bounds: part.bounds,
                        bones: branch,
                    },
                )),
        );
    }

    let batch_layers: Vec<(String, [f32; 4])> = filtered
        .iter()
        .map(|(_, p)| (p.id.clone(), p.bounds))
        .collect();
    let batch_ids: Vec<String> = filtered.iter().map(|(_, p)| p.id.clone()).collect();
    card.child(
        view()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(3.0))
            .child(t.button(
                "当前分组分支权重",
                SkeletonEdit::BatchBind {
                    layers: batch_layers.clone(),
                    bone: bone_id,
                    auto_weight: true,
                    include_descendants: true,
                },
            ))
            .child(t.button(
                "当前分组刚性绑定",
                SkeletonEdit::BatchBind {
                    layers: batch_layers,
                    bone: bone_id,
                    auto_weight: false,
                    include_descendants: false,
                },
            ))
            .child(t.button(
                "解除分组绑定",
                SkeletonEdit::BatchUnbind { layers: batch_ids },
            )),
    )
}
