//! Source-coloured slider marker hit areas and native hover tooltips.
use crate::main_window::widgets::*;
use avatar_core::live2d::layer_tree::parameter_shapes::{
    ParameterKeyMarker, ParameterKeySource, ParameterSpec,
};
use nsh_core::prelude::*;

const GRID: u32 = 0xD79B38;
const NODE: u32 = 0x38A169;
const FLIP: u32 = 0x8B5CF6;
const IMPORTED: u32 = 0x64748B;
const HIT: f32 = 12.0;

fn color(source: &ParameterKeySource) -> u32 {
    match source {
        ParameterKeySource::Grid { .. } => GRID,
        ParameterKeySource::NodeShape { .. } => NODE,
        ParameterKeySource::FlipRule { .. } => FLIP,
        ParameterKeySource::ImportedDeformer { .. } => IMPORTED,
    }
}

fn label(source: &ParameterKeySource) -> String {
    match source {
        ParameterKeySource::Grid {
            node_name,
            name,
            enabled,
            ..
        } => format!(
            "网格：{name} · {node_name}{}",
            if *enabled { "" } else { "（已禁用）" }
        ),
        ParameterKeySource::NodeShape { name, .. } => format!("节点关键形状：{name}"),
        ParameterKeySource::FlipRule { name, .. } => format!("图层反转：{name}"),
        ParameterKeySource::ImportedDeformer { id } => format!("导入变形器：{id}"),
    }
}

fn dot(color: u32) -> View {
    view()
        .w(px(5.0))
        .h(px(5.0))
        .rounded_full()
        .bg(rgb(color))
        .flex_none()
        .pointer_events(PointerEvents::None)
}

fn tooltip(heading: String, sources: Vec<ParameterKeySource>) -> View {
    view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(8.0))
        .max_w(px(350.0))
        .bg(rgb(L2D_BG_CONTROL))
        .rounded(px(5.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .child(
            text(heading)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT_PRIMARY)),
        )
        .children(sources.iter().map(|source| {
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(dot(color(source)))
                .child(
                    text(label(source))
                        .text_xs()
                        .text_color(rgb(TEXT_PRIMARY))
                        .whitespace_normal(),
                )
        }))
}

pub(super) fn elements(
    def: &ParameterSpec,
    markers: Vec<ParameterKeyMarker>,
    width: Signal<f32>,
) -> Vec<AnyElement> {
    let degrees = matches!(
        def.id.as_str(),
        "ParamAngleX" | "ParamAngleY" | "ParamAngleZ"
    );
    markers
        .into_iter()
        .map(|marker| {
            let ratio = ((marker.value - def.min) / (def.max - def.min)).clamp(0.0, 1.0);
            let heading = format!(
                "{}：{:.2}{}",
                def.name,
                marker.value,
                if degrees { "°" } else { "" }
            );
            let mut colors: Vec<_> = marker.sources.iter().map(color).collect();
            colors.sort_unstable();
            colors.dedup();
            // Keep the blue current-value knob unobstructed, even at a key location.
            // Mixed sources share one hit area and use up to two rows of dots.
            view()
                .absolute()
                .top(px(0.0))
                .left(move || px(ratio * (width.get() - HIT).max(0.0)))
                .w(px(HIT))
                .h(px(20.0))
                .flex()
                .flex_col()
                .justify_between()
                .items_center()
                .children(colors.chunks(2).map(|row| {
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(1.0))
                        .justify_center()
                        .pointer_events(PointerEvents::None)
                        .children(row.iter().copied().map(dot))
                }))
                .tooltip(tooltip(heading, marker.sources))
                .into_element()
        })
        .collect()
}
