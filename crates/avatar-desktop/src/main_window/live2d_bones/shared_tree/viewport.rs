//! Optional Studio viewport overlay. Uses authored snapshots, never real-time physics events.
use super::super::super::WorkbenchSignals;
use super::{
    diagram::{commit_point, segment},
    ui::{EditMode, Target},
};
use avatar_core::live2d::skeleton2d::{Point, add, mul, sub};
use avatar_pipeline::AppController;
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
struct Projection {
    scale: f32,
    origin: Point,
    canvas: Point,
}
impl Projection {
    fn new(canvas: Point, viewport: Point, zoom: f32, pan: Point) -> Option<Self> {
        if canvas
            .iter()
            .chain(viewport.iter())
            .any(|v| !v.is_finite() || *v <= 0.)
        {
            return None;
        }
        // Matches the aspect-fit projection in live2d.wgsl; pan is in NDC.
        let scale = (viewport[0] / canvas[0]).min(viewport[1] / canvas[1]) * zoom.clamp(0.25, 4.5);
        let origin = [
            (viewport[0] - canvas[0] * scale + pan[0] * viewport[0]) * 0.5,
            (viewport[1] - canvas[1] * scale - pan[1] * viewport[1]) * 0.5,
        ];
        Some(Self {
            scale,
            origin,
            canvas,
        })
    }
    fn screen(self, p: Point) -> Point {
        add(self.origin, mul(p, self.scale))
    }
    fn model(self, p: Point) -> Point {
        let q = mul(sub(p, self.origin), 1. / self.scale);
        [
            q[0].clamp(0., self.canvas[0]),
            q[1].clamp(0., self.canvas[1]),
        ]
    }
}

pub(crate) fn overlay(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let viewport = signal([0.0f32; 2]);
    view()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| {
            let next = [b.size.width.0, b.size.height.0];
            if viewport.get() != next {
                viewport.set(next);
            }
        })
        .child(dynamic(move || {
            let Some(snap) = ui.skeleton_ui.snapshot.get() else {
                return vec![];
            };
            let Some(project) = Projection::new(snap.canvas, viewport.get(), snap.zoom, snap.pan)
            else {
                return vec![];
            };
            if snap.rig.bones.is_empty() {
                return vec![];
            }
            let target = Target::new(controller.clone(), &snap, ui);
            let id = ui.skeleton_ui.selected.get().min(snap.rig.bones.len() - 1);
            let collider = ui
                .skeleton_ui
                .collider
                .get()
                .min(snap.rig.colliders.len().saturating_sub(1));
            let mode = ui.skeleton_ui.mode.get();
            if mode == EditMode::Paint {
                let Some(part) = snap.layers.get(
                    ui.skeleton_ui
                        .layer
                        .get()
                        .min(snap.layers.len().saturating_sub(1)),
                ) else {
                    return vec![];
                };
                let Some(skin) = snap.rig.layers.get(&part.id) else {
                    return vec![];
                };
                let [x, y, w, h] = part.bounds;
                if ![x, y, w, h].iter().all(|v| v.is_finite()) || w <= 0. || h <= 0. {
                    return vec![];
                }
                let p = project.screen([x, y]);
                let size = mul([w, h], project.scale);
                let surface = super::brush::surface(
                    &target,
                    &part.id,
                    id,
                    skin,
                    size,
                    ui.skeleton_ui.radius,
                    ui.skeleton_ui.strength,
                    ui.skeleton_ui.erase,
                    true,
                );
                return vec![
                    surface
                        .absolute()
                        .left(px(p[0]))
                        .top(px(p[1]))
                        .into_element(),
                ];
            }
            let selected = ui.skeleton_ui.selected;
            let rig = snap.rig.clone();
            let press = target.clone();
            let dragging = signal(false);
            let cursor = signal(None::<Point>);
            let commit = move |p: Point| {
                commit_point(&target, &rig, id, collider, mode, selected, p);
            };
            let release = commit.clone();
            let leave = commit.clone();
            let mut panel = view()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .overflow_hidden()
                .cursor_pointer()
                .on_press_down(move |e: &PressEvent| {
                    if press.ready() {
                        dragging.set(true);
                        cursor.set(Some(project.model([e.position.x.0, e.position.y.0])));
                    }
                })
                .on_mouse_move(move |e: &MouseEvent| {
                    if !dragging.get() {
                        return;
                    }
                    let p = project.model([e.position.x.0, e.position.y.0]);
                    if e.pressed_button == Some(MouseButton::Left) {
                        cursor.set(Some(p));
                    } else if e.pressed_button.is_none() {
                        dragging.set(false);
                        cursor.set(None);
                        commit(p);
                    }
                })
                .on_mouse_up(move |e: &MouseEvent| {
                    if dragging.get() {
                        dragging.set(false);
                        cursor.set(None);
                        release(project.model([e.position.x.0, e.position.y.0]));
                    }
                })
                .on_mouse_leave(move |_: &MouseEvent| {
                    if dragging.get() {
                        dragging.set(false);
                        if let Some(p) = cursor.get() {
                            leave(p);
                        }
                        cursor.set(None);
                    }
                });
            for (i, b) in snap.rig.bones.iter().enumerate() {
                panel = segment(
                    panel,
                    project.screen(b.head),
                    project.screen(b.tail),
                    1.,
                    if i == id { 0xffb14b } else { 0x8793a6 },
                );
            }
            for (i, b) in snap.pose.iter().enumerate() {
                panel = segment(
                    panel,
                    project.screen(b.head),
                    project.screen(b.tail),
                    1.,
                    if i == id { 0x65df96 } else { 0x32966b },
                );
            }
            for (i, c) in snap.rig.colliders.iter().enumerate() {
                let p = project.screen(c.center);
                let r = c.radius * project.scale;
                panel = panel.child(
                    view()
                        .absolute()
                        .left(px(p[0] - r))
                        .top(px(p[1] - r))
                        .w(px(r * 2.))
                        .h(px(r * 2.))
                        .rounded(px(r))
                        .border(px(1.))
                        .border_color(rgb(if i == collider { 0xffb14b } else { 0x579de0 }))
                        .pointer_events(PointerEvents::None),
                );
            }
            for ik in &snap.rig.ik {
                let p = project.screen(ik.target);
                panel = panel.child(
                    view()
                        .absolute()
                        .left(px(p[0] - 6.))
                        .top(px(p[1] - 6.))
                        .w(px(12.))
                        .h(px(12.))
                        .rounded(px(6.))
                        .border(px(2.))
                        .border_color(rgb(0x65df96))
                        .pointer_events(PointerEvents::None),
                );
            }
            panel = panel.child(dynamic(move || {
                cursor
                    .get()
                    .map(|p| {
                        let p = project.screen(p);
                        view()
                            .absolute()
                            .left(px(p[0] - 5.))
                            .top(px(p[1] - 5.))
                            .w(px(10.))
                            .h(px(10.))
                            .rounded(px(5.))
                            .bg(rgb(0xffffff))
                            .pointer_events(PointerEvents::None)
                            .into_element()
                    })
                    .into_iter()
                    .collect::<Vec<_>>()
            }));
            vec![panel.into_element()]
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn viewport_projection_matches_fit_and_pan() {
        let p = Projection::new([100., 200.], [800., 600.], 2., [0.25, -0.5]).unwrap();
        assert_eq!(p.screen([50., 100.]), [500., 450.]);
        let v = p.model(p.screen([15., 35.]));
        assert!((v[0] - 15.).abs() < 1e-4 && (v[1] - 35.).abs() < 1e-4);
    }
}
