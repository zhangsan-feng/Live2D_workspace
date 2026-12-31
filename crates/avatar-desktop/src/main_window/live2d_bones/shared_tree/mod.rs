pub(super) mod bone_canvas;
mod bone_domains;
mod bone_style;
mod brush;
mod constraints_ui;
mod diagram;
mod layers;
mod ui;
mod viewport;
pub(crate) use layers::LayerFilter;
pub(crate) use ui::EditMode;
pub(super) use ui::tab;
pub(crate) use viewport::overlay;


// Reuse the shared editor on an artwork node, with its own selected bone and UV surface.
pub(in crate::main_window) fn node_weight_panel(
    controller: avatar_pipeline::AppController,
    workbench: super::super::WorkbenchSignals,
    layer: &str,
) -> nsh_core::prelude::View {
    use nsh_core::prelude::*;
    let snap = controller.skeleton_editor_snapshot();
    let Some(skin)=snap.rig.layers.get(layer) else {
        return view().child(text("绑定骨骼后可绘制蒙皮权重").text_xs());
    };
    if snap.rig.bones.is_empty(){return view();}
    let signals=workbench.skeleton_ui;
    let selected=signals.selected.get().min(snap.rig.bones.len()-1);
    let target=ui::Target::new(controller,&snap,workbench);
    let mut choices=view().flex().flex_row().flex_wrap().gap(px(3.0));
    for (index,bone) in snap.rig.bones.iter().enumerate().filter(|(index,_)|
        *index==selected || skin.points.iter().flatten().any(|w|w.bone==*index && w.weight>0.0)) {
        let name=SharedString::from(bone.name.clone());
        choices=choices.child(super::super::live2d_inspector::l2d_pill_button(
            move||name.clone(),move||signals.selected.get()==index,move||signals.selected.set(index)
        ));
    }
    view().flex().flex_col().gap(px(4.0)).child(choices)
        .child(brush::surface(&target,layer,selected,skin,[176.0,176.0],signals.radius,signals.strength,signals.erase,false))
        .child(view().flex().flex_row().gap(px(3.0))
            .child(super::super::live2d_inspector::l2d_pill_button(||"增加权重".into(),move||!signals.erase.get(),move||signals.erase.set(false)))
            .child(super::super::live2d_inspector::l2d_pill_button(||"减少权重".into(),move||signals.erase.get(),move||signals.erase.set(true))))
        .child(text(move||signals.status.get()).text_xs())
}
