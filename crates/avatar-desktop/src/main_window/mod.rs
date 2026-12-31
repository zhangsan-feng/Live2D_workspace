//! Main window assembly:
//! Shared light editor shell with independent 2D and 3D GPU viewports.

mod events;
mod face_tracking;
mod live2d_bar;
mod live2d_bones;
mod live2d_dock;
mod live2d_inspector;
mod live2d_inspector_tabs;
mod live2d_layers_tab;
mod live2d_overlay;
mod live2d_parameters;
mod live2d_sidebar;
mod live2d_switch;
mod live2d_timeline;
mod session;
mod stage;
mod title_bar;
mod viewport_input;
pub(crate) mod widgets;
mod workspace_3d;
mod workspace_pointer;

use std::time::Duration;

use avatar_core::{
    BackgroundMode, ChannelOutputSource, DisplayMode, Live2DTrackingMode, ObsBackdropMode,
    ObsChannelState, PetOutputSource, RenderDimension,
};
use nsh_core::{
    desktop::{WindowAttributes, WindowKind, WindowPosition},
    element::desktop,
    prelude::*,
};

use crate::core::{AppController, Live2DCameraPreset};

/// Pages offered by the 3D work menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) enum WorkPage {
    #[default]
    View,
    Properties,
    Output,
}

/// Shared reactive UI state for the workspace shell.
#[derive(Clone, Copy)]
pub struct WorkbenchSignals {
    pub show_work_menu: Signal<bool>,
    page_2d: Signal<WorkPage>,
    page_3d: Signal<WorkPage>,
    pub workspace: Signal<RenderDimension>,
    pub mode: Signal<DisplayMode>,
    pub lighting_on: Signal<bool>,
    pub physics_on: Signal<bool>,
    pub idle_on: Signal<bool>,
    pub light_angle_deg: Signal<i32>,
    pub layer_revision: Signal<u32>,
    pub model_revision: Signal<u32>,
    pub import_status: Signal<SharedString>,
    pub live2d_revision: Signal<u32>,
    pub bone_revision: Signal<u32>,
    pub(crate) skeleton_ui: live2d_bones::SkeletonUiSignals,
    pub live2d_status: Signal<SharedString>,
    pub live2d_active_path: Signal<SharedString>,
    pub live2d_request: Signal<u64>,
    pub live2d_loading: Signal<bool>,
    pub live2d_uploading: Signal<bool>,
    pub live2d_pending_path: Signal<SharedString>,
    pub live2d_show_textures: Signal<bool>,
    pub live2d_expanded_groups: Signal<Option<Vec<String>>>,
    face_tracking: Signal<face_tracking::Preferences>,
    pub restoring_models: Signal<bool>,
    pub(crate) settings_open: Signal<bool>,
    pub(crate) settings_placement: Signal<Option<nsh_core::desktop::WindowPlacement>>,
    pub(crate) settings_category: Signal<crate::settings_window::SettingsCategory>,
    pub(crate) pet_open: Signal<bool>,
    pub(crate) pet_click_through: Signal<bool>,
    pub(crate) pet_output_source: Signal<PetOutputSource>,
    pub(crate) obs_open: Signal<bool>,
    pub(crate) obs_channel: Signal<ObsChannelState>,
    pub live2d_library_open: Signal<bool>,
    pub layer_selected_node: Signal<usize>,
    pub(crate) editor_sections: live2d_layers_tab::EditorSections,
    pub(crate) layer_multi_selected: Signal<std::collections::BTreeSet<usize>>,
    pub(crate) layer_multi_mode: Signal<bool>,
    pub(crate) layer_drag_node: Signal<Option<usize>>,
    pub(crate) layer_show_archive: Signal<bool>,
    pub(crate) layer_expanded_nodes: Signal<std::collections::BTreeSet<usize>>,
    pub(crate) layer_open_features:
        Signal<std::collections::BTreeSet<live2d_layers_tab::LayerFeature>>,
    pub mesh_keyform_mode: Signal<bool>,
    pub warp_selection: Signal<String>,
    pub(crate) warp_editor: live2d_layers_tab::warp_viewport::WarpEditorSignals,
    pub live2d_inspector_tab: Signal<live2d_inspector::Live2DInspectorTab>,
    pub l2d_dock: live2d_dock::Live2DDockSignals,
    pub live2d_camera_preset: Signal<Live2DCameraPreset>,
    pub live2d_bg_mode: Signal<BackgroundMode>,
    pub live2d_zoom_pct: Signal<i32>,
    pub live2d_fps: Signal<u32>,
    pub live2d_fx_rev: Signal<u32>,
    pub live2d_param_rev: Signal<u32>,
    pub physics_revision: Signal<u32>,
    pub tracking_settings: Signal<avatar_core::input::TrackingSettings>,
    pub live2d_mode: Signal<Live2DTrackingMode>,
    pub natural_stand_strength: Signal<f32>,
    pub pose_active: Signal<bool>,
    pub live2d_wireframe: Signal<bool>,
    pub live2d_head9axis: Signal<bool>,
    pub live2d_bust: Signal<bool>,
    pub live2d_breath: Signal<bool>,
    pub live2d_autoblink: Signal<bool>,
    pub motion_clock: Signal<[f32; 2]>,
    pub(crate) motion_timeline: Signal<avatar_pipeline::core::motion_timeline::MotionTimeline>,
    pub(crate) timeline_source: Signal<live2d_timeline::Source>,
    pub(crate) node_duration: Signal<f32>,
    pub node_animation_clock: Signal<avatar_core::live2d::layer_tree::NodeAnimationPlayback>,
    pub live2d_motion_idx: Signal<usize>,
    pub live2d_motion_playing: Signal<bool>,
    pub live2d_motion_speed: Signal<f32>,
    pub live2d_expr: Signal<SharedString>,
    pub live2d_vowel: Signal<SharedString>,
    pub live2d_hand_r: Signal<usize>,
    pub live2d_hand_l: Signal<usize>,
    pub w3d: workspace_3d::Workspace3DSignals,
}

impl WorkbenchSignals {
    fn new() -> Self {
        Self {
            show_work_menu: signal(true),
            page_2d: signal(WorkPage::View),
            page_3d: signal(WorkPage::View),
            workspace: signal(RenderDimension::Mode2D),
            mode: signal(DisplayMode::Studio),
            lighting_on: signal(true),
            physics_on: signal(true),
            idle_on: signal(true),
            light_angle_deg: signal(30),
            layer_revision: signal(0),
            model_revision: signal(0),
            import_status: signal(SharedString::from("尚未导入模型")),
            live2d_revision: signal(0),
            bone_revision: signal(0),
            skeleton_ui: live2d_bones::SkeletonUiSignals::new(),
            live2d_status: signal(SharedString::from("未加载角色")),
            live2d_active_path: signal(SharedString::from("")),
            live2d_request: signal(0),
            live2d_loading: signal(false),
            live2d_uploading: signal(false),
            live2d_pending_path: signal(SharedString::from("")),
            live2d_show_textures: signal(false),
            live2d_expanded_groups: signal(None),
            face_tracking: signal(Default::default()),
            restoring_models: signal(false),
            settings_open: signal(false),
            settings_placement: signal(None),
            settings_category: signal(Default::default()),
            pet_open: signal(false),
            pet_click_through: signal(false),
            pet_output_source: signal(PetOutputSource::FollowWorkspace),
            obs_open: signal(false),
            obs_channel: signal(ObsChannelState::default()),
            live2d_library_open: signal(false),
            layer_selected_node: signal(0),
            editor_sections: live2d_layers_tab::EditorSections::new(),
            layer_multi_selected: signal(std::collections::BTreeSet::new()),
            layer_multi_mode: signal(false),
            layer_drag_node: signal(None),
            layer_show_archive: signal(false),
            layer_expanded_nodes: signal(std::collections::BTreeSet::from([0])),
            layer_open_features: signal(std::collections::BTreeSet::from([
                live2d_layers_tab::LayerFeature::General,
            ])),
            mesh_keyform_mode: signal(false),
            warp_selection: signal(String::new()),
            warp_editor: live2d_layers_tab::warp_viewport::WarpEditorSignals::new(),
            live2d_inspector_tab: signal(live2d_inspector::Live2DInspectorTab::default()),
            l2d_dock: live2d_dock::Live2DDockSignals::new(),
            live2d_camera_preset: signal(Live2DCameraPreset::FullBody),
            live2d_bg_mode: signal(BackgroundMode::WhiteGrid),
            live2d_zoom_pct: signal(100),
            live2d_fps: signal(0),
            live2d_fx_rev: signal(0),
            live2d_param_rev: signal(0),
            physics_revision: signal(0),
            tracking_settings: signal(Default::default()),
            live2d_mode: signal(Live2DTrackingMode::default()),
            natural_stand_strength: signal(1.0),
            pose_active: signal(false),
            live2d_wireframe: signal(false),
            live2d_head9axis: signal(true),
            live2d_bust: signal(true),
            live2d_breath: signal(true),
            live2d_autoblink: signal(true),
            motion_clock: signal([0.; 2]),
            motion_timeline: signal(Default::default()),
            timeline_source: signal(Default::default()),
            node_duration: signal(0.0),
            node_animation_clock: signal(Default::default()),
            live2d_motion_idx: signal(0),
            live2d_motion_playing: signal(true),
            live2d_motion_speed: signal(1.0),
            live2d_expr: signal(SharedString::from("default")),
            live2d_vowel: signal(SharedString::from("REST")),
            live2d_hand_r: signal(0),
            live2d_hand_l: signal(0),
            w3d: workspace_3d::Workspace3DSignals::new(),
        }
    }

    pub(crate) fn select_workspace(self, controller: &AppController, dimension: RenderDimension) {
        if self.workspace.get() != dimension {
            controller.set_dimension(dimension);
            let background = match dimension {
                RenderDimension::Mode2D => self.live2d_bg_mode.get(),
                RenderDimension::Mode3D => match self.mode.get() {
                    DisplayMode::Studio => BackgroundMode::StudioDark,
                    DisplayMode::Broadcast => BackgroundMode::ChromaGreen,
                    DisplayMode::DesktopPet => BackgroundMode::Transparent,
                },
            };
            controller.set_background_mode(background);
            self.workspace.set(dimension);
        }
    }

    pub fn is_3d(self) -> bool {
        self.workspace.get() == RenderDimension::Mode3D
    }

    pub(crate) fn pet_owns_2d(self) -> bool {
        self.pet_open.get()
            && self
                .pet_output_source
                .get()
                .resolved_dimension(self.workspace.get())
                == RenderDimension::Mode2D
    }

    pub(crate) fn toggle_pet(self, controller: &AppController) -> bool {
        if self.pet_open.get() {
            crate::external::close_pet();
            self.pet_open.set(false);
            self.pet_click_through.set(false);
            false
        } else {
            self.pet_click_through.set(false);
            let opened = crate::external::open_pet(
                controller.clone(),
                Box::new(move || {
                    self.pet_open.set(false);
                    self.pet_click_through.set(false);
                }),
                Box::new(move |enabled| self.pet_click_through.set(enabled)),
            );
            self.pet_open.set(opened);
            opened
        }
    }

    pub(crate) fn toggle_pet_click_through(self) -> bool {
        let next = !self.pet_click_through.get();
        self.pet_click_through.set(next);
        crate::external::set_pet_click_through(next);
        next
    }

    pub(crate) fn set_pet_output_source(self, controller: &AppController, source: PetOutputSource) {
        controller.set_pet_output_source(source);
        self.pet_output_source.set(source);
    }

    pub(crate) fn open_pet_window(self, controller: &AppController) -> bool {
        if self.pet_open.get() {
            return true;
        }
        self.pet_click_through.set(false);
        let opened = crate::external::open_pet(
            controller.clone(),
            Box::new(move || {
                self.pet_open.set(false);
                self.pet_click_through.set(false);
            }),
            Box::new(move |enabled| self.pet_click_through.set(enabled)),
        );
        self.pet_open.set(opened);
        opened
    }

    pub(crate) fn close_pet_window(self) {
        if !self.pet_open.get() {
            return;
        }
        crate::external::close_pet();
        self.pet_open.set(false);
        self.pet_click_through.set(false);
    }

    pub(crate) fn toggle_obs(self, controller: &AppController) -> bool {
        if self.obs_open.get() {
            self.close_obs_window(controller);
            false
        } else {
            self.open_obs_window(controller)
        }
    }

    pub(crate) fn open_obs_window(self, controller: &AppController) -> bool {
        if self.obs_open.get() {
            return true;
        }
        let opened = crate::external::open_obs(
            controller.clone(),
            Box::new(move || {
                self.obs_open.set(false);
                self.obs_channel.update(|c| c.active = false);
            }),
        );
        self.obs_open.set(opened);
        self.obs_channel.set(controller.obs_channel());
        opened
    }

    pub(crate) fn close_obs_window(self, controller: &AppController) {
        if self.obs_open.get() {
            crate::external::close_obs();
            self.obs_open.set(false);
        }
        controller.set_obs_active(false);
        self.obs_channel.set(controller.obs_channel());
    }

    pub(crate) fn set_obs_output_source(
        self,
        controller: &AppController,
        source: ChannelOutputSource,
    ) {
        controller.set_obs_output_source(source);
        self.obs_channel.set(controller.obs_channel());
    }

    pub(crate) fn set_obs_backdrop(self, controller: &AppController, backdrop: ObsBackdropMode) {
        controller.set_obs_backdrop(backdrop);
        self.obs_channel.set(controller.obs_channel());
    }

    pub(crate) fn set_obs_resolution(self, controller: &AppController, width: u32, height: u32) {
        controller.set_obs_resolution(width, height);
        let st = controller.obs_channel();
        self.obs_channel.set(st);
        if self.obs_open.get() {
            crate::external::resize_obs(st.width, st.height);
        }
    }
}

/// Root NSH desktop component declaring the main custom-chrome window.
#[component]
pub fn MainWindowApp() -> impl IntoElement {
    let mut attrs = WindowAttributes::default();
    attrs.title = Some("Live2D Studio (Native NSH + wgpu)".to_owned());
    attrs.title_bar = Some(widgets::title_bar_options());
    attrs.close_on_press = Some(false);
    attrs.min_size = Some(Some(size(px(1040.0), px(600.0))));

    desktop::window()
        .id("main")
        .kind(WindowKind::Normal)
        .default_size(size(px(1380.0), px(840.0)))
        .default_position(WindowPosition::Center)
        .attributes(attrs)
        .on_open_change(|_| desktop::quit())
        .content(build_workbench)
}

fn build_workbench() -> impl IntoElement {
    let controller = AppController::new();
    let ui = WorkbenchSignals::new();

    session::restore_and_autosave(controller.clone(), ui);
    let shortcut = controller.clone();
    nsh_core::element::on_key("mod+shift+c", move |_| {
        if !ui.is_3d() && ui.live2d_mode.get() == Live2DTrackingMode::Pose {
            if let Err(err) = shortcut.calibrate_pose() {
                log::warn!("Tracking calibration: {err}");
            }
        }
    });
    let shortcut = controller.clone();
    nsh_core::element::on_key("mod+z", move |_| {
        if !ui.is_3d() {
            live2d_layers_tab::move_history(&shortcut, ui, false);
        }
    });
    let shortcut = controller.clone();
    nsh_core::element::on_key("mod+shift+z", move |_| {
        if !ui.is_3d() {
            live2d_layers_tab::move_history(&shortcut, ui, true);
        }
    });
    let shortcut = controller.clone();
    nsh_core::element::on_key("mod+y", move |_| {
        if !ui.is_3d() {
            live2d_layers_tab::move_history(&shortcut, ui, true);
        }
    });
    events::subscribe(&controller, ui);
    crate::external::controller_ready(controller.clone());

    let input_ctrl = controller.clone();
    let _input_timer = set_interval(Duration::from_millis(33), move || {
        if !ui.pet_owns_2d() && input_ctrl.system_input_enabled() {
            input_ctrl.submit_system_input(avatar_input::sample());
        }
    });

    // Present the latest Studio-rendered Warp pose only during lattice editing.
    let warp_ctrl = controller.clone();
    let _warp_timer = set_interval(Duration::from_millis(16), move || {
        let node = if live2d_layers_tab::warp_viewport::active(ui) {
            let node = ui.layer_selected_node.get();
            let selected = ui
                .warp_editor
                .grid
                .get()
                .filter(|(id, _)| *id == node)
                .map(|(_, grid)| grid);
            let snap = warp_ctrl.layer_tree_snapshot();
            snap.tree
                .node(node)
                .and_then(|n| n.capabilities.local_warps.selected(selected))
                .filter(|g| g.warp.enabled)
                .map(|g| (node, g.id))
        } else {
            None
        };
        warp_ctrl.request_warp_viewport(node);
        let next = node.and_then(|_| warp_ctrl.warp_viewport_frame());
        if ui.warp_editor.posed.get() != next {
            ui.warp_editor.posed.set(next);
        }
    });

    // Lightweight 500ms poll to refresh the bottom-bar FPS indicator without waking GPU.
    let fps_ctrl = controller.clone();
    let first_frame_seen = signal(false);
    let _fps_timer = set_interval(Duration::from_millis(500), move || {
        let fps = fps_ctrl.current_fps();
        if fps > 0 && !first_frame_seen.get() {
            first_frame_seen.set(true);
            log::info!("GPU viewport producing frames: {fps} FPS");
        }
        if ui.live2d_fps.get() != fps {
            ui.live2d_fps.set(fps);
        }
    });

    // Refresh visible parameter readouts from the evaluated animation state.
    let _param_timer = set_interval(Duration::from_millis(160), move || {
        if !ui.pet_owns_2d()
            && live2d_layers_tab::editor_visible(ui)
            && !ui.live2d_mode.get().is_manual_pose()
            && ui.live2d_fps.get() > 0
        {
            ui.live2d_param_rev.update(|n| *n = n.wrapping_add(1));
        }
    });

    let upload_ctrl = controller.clone();
    let _upload_timer = set_interval(Duration::from_millis(50), move || {
        if ui.live2d_uploading.get() && upload_ctrl.live2d_gpu_ready() {
            ui.live2d_uploading.set(false);
            log::info!("Live2D rig GPU upload completed");
        }
    });

    // Sample the dedicated playback clock only while playing; no per-frame bus traffic.
    let timeline_clock = controller.clone();
    let _timeline_timer = set_interval(Duration::from_millis(50), move || {
        if !ui.is_3d() {
            if let Some((clock, duration)) = timeline_clock.node_animation_timeline() {
                if ui.node_animation_clock.get() != clock {
                    ui.node_animation_clock.set(clock);
                }
                if ui.node_duration.get() != duration {
                    ui.node_duration.set(duration);
                }
            }
            if let Some(state) = timeline_clock.live2d_motion_timeline() {
                if ui.motion_timeline.get() != state {
                    ui.motion_timeline.set(state);
                }
                let clock = [state.time, state.duration];
                if ui.motion_clock.get() != clock {
                    ui.motion_clock.set(clock);
                }
                if ui.live2d_mode.get() == Live2DTrackingMode::Demo
                    && ui.live2d_motion_playing.get() != state.playing
                {
                    ui.live2d_motion_playing.set(state.playing);
                }
            }
        }
        if ui.is_3d() && ui.w3d.timeline.get().playing {
            let state = timeline_clock.timeline_3d();
            if ui.w3d.timeline.get() != state {
                ui.w3d.timeline.set(state);
            }
        }
    });
    let pointer = workspace_pointer::WorkspacePointer::default();
    let move_pointer = pointer.clone();
    let layout_pointer = pointer.clone();
    let pointer_ctrl = controller.clone();
    let leave_ctrl = controller.clone();
    let inspector_ctrl = controller.clone();
    let layer_editor_ctrl = controller.clone();
    let menu_ctrl = controller.clone();
    let header_3d_ctrl = controller.clone();
    let timeline_ctrl = controller.clone();
    let timeline_2d_ctrl = controller.clone();
    let status_3d_ctrl = controller.clone();

    view()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .bg(move || {
            rgb(if ui.is_3d() {
                widgets::B3D_GUTTER
            } else {
                widgets::L2D_BG_SURFACE
            })
        })
        .child(title_bar::title_bar(controller.clone(), ui))
        .child(
            view()
                .flex()
                .flex_1()
                .flex_row()
                .w_full()
                .min_h(px(0.0))
                .items_stretch()
                .p(move || {
                    px(if ui.is_3d() {
                        widgets::B3D_GAP
                    } else {
                        live2d_dock::L2D_DOCK_GAP
                    })
                })
                .bg(move || {
                    rgb(if ui.is_3d() {
                        widgets::B3D_GUTTER
                    } else {
                        widgets::L2D_BG_SURFACE
                    })
                })
                .cursor(move || {
                    if ui.is_3d() {
                        match ui.w3d.active_resize.get() {
                            Some(workspace_3d::ResizeSplitter::RightDock) => Cursor::ColResize,
                            Some(
                                workspace_3d::ResizeSplitter::Timeline
                                | workspace_3d::ResizeSplitter::Outliner,
                            ) => Cursor::RowResize,
                            None => Cursor::Auto,
                        }
                    } else {
                        match ui.l2d_dock.active_resize.get() {
                            Some(
                                live2d_dock::Live2DResizeSplitter::DockGroup
                                | live2d_dock::Live2DResizeSplitter::RightDock,
                            ) => Cursor::ColResize,
                            Some(
                                live2d_dock::Live2DResizeSplitter::Library
                                | live2d_dock::Live2DResizeSplitter::Timeline,
                            ) => Cursor::RowResize,
                            None => Cursor::Auto,
                        }
                    }
                })
                .overflow_hidden()
                .on_layout(move |bounds: &Bounds<Points>| {
                    layout_pointer.set_workspace(*bounds);
                    let size = [bounds.size.width.0, bounds.size.height.0];
                    ui.w3d.clamp_to_workspace(size);
                    ui.l2d_dock.clamp_to_workspace(size);
                })
                .on_mouse_move(move |event: &MouseEvent| {
                    if ui.is_3d() {
                        if ui.w3d.active_resize.get().is_some() {
                            if event.pressed_button == Some(MouseButton::Left) {
                                ui.w3d.apply_resize(
                                    [event.position.x.0, event.position.y.0],
                                    move_pointer.workspace_size(),
                                );
                            } else {
                                ui.w3d.end_resize();
                            }
                        }
                    } else if ui.l2d_dock.active_resize.get().is_some() {
                        if event.pressed_button == Some(MouseButton::Left) {
                            ui.l2d_dock.apply_resize(
                                [event.position.x.0, event.position.y.0],
                                move_pointer.workspace_size(),
                                ui.show_work_menu.get(),
                            );
                        } else {
                            ui.l2d_dock.end_resize();
                        }
                    } else if !ui.pet_owns_2d() {
                        move_pointer.follow(&pointer_ctrl, event);
                    }
                })
                .on_mouse_up(move |_: &MouseEvent| {
                    ui.w3d.end_resize();
                    ui.l2d_dock.end_resize();
                })
                .on_mouse_leave(move |_: &MouseEvent| {
                    ui.w3d.end_resize();
                    ui.l2d_dock.end_resize();
                    if !ui.is_3d() && !ui.pet_owns_2d() {
                        leave_ctrl.clear_pointer_2d();
                    }
                })
                // Persistent left/center column: Viewport (+ 2D/3D header) above resizable 3D Timeline
                .child(
                    view()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .rounded(move || {
                                    px(if ui.is_3d() { widgets::B3D_RADIUS } else { 8.0 })
                                })
                                .border(px(1.0))
                                .border_color(move || {
                                    rgb(if ui.is_3d() {
                                        widgets::B3D_BORDER
                                    } else {
                                        widgets::L2D_BORDER
                                    })
                                })
                                .overflow_hidden()
                                .child(when(
                                    move || ui.is_3d(),
                                    move || {
                                        workspace_3d::viewport_header(header_3d_ctrl.clone(), ui)
                                    },
                                ))
                                .child(stage::viewport_stage(
                                    controller,
                                    ui,
                                    pointer.stage.clone(),
                                )),
                        )
                        .child(when(
                            move || !ui.is_3d(),
                            move || {
                                live2d_dock::horizontal_splitter(
                                    ui,
                                    live2d_dock::Live2DResizeSplitter::Timeline,
                                )
                            },
                        ))
                        .child(when(
                            move || !ui.is_3d(),
                            move || live2d_timeline::panel(timeline_2d_ctrl.clone(), ui),
                        ))
                        .child(when(
                            move || ui.is_3d() && ui.w3d.timeline_open.get(),
                            move || {
                                workspace_3d::horizontal_splitter(
                                    ui,
                                    workspace_3d::ResizeSplitter::Timeline,
                                )
                            },
                        ))
                        .child(when(
                            move || ui.is_3d() && ui.w3d.timeline_open.get(),
                            move || workspace_3d::timeline_panel(timeline_ctrl.clone(), ui),
                        )),
                )
                .child(when(
                    move || !ui.is_3d(),
                    move || {
                        live2d_dock::vertical_splitter(
                            ui,
                            live2d_dock::Live2DResizeSplitter::DockGroup,
                        )
                    },
                ))
                .child(when(
                    move || live2d_layers_tab::editor_visible(ui),
                    move || live2d_layers_tab::editor_panel(layer_editor_ctrl.clone(), ui),
                ))
                .child(when(
                    move || !ui.is_3d() && ui.show_work_menu.get(),
                    move || {
                        live2d_dock::vertical_splitter(
                            ui,
                            live2d_dock::Live2DResizeSplitter::RightDock,
                        )
                    },
                ))
                .child(when(
                    move || !ui.is_3d() && !ui.show_work_menu.get(),
                    move || view().flex_none().w(px(live2d_dock::L2D_DOCK_GAP)),
                ))
                .child(when(
                    move || !ui.is_3d(),
                    move || live2d_dock::right_dock(inspector_ctrl.clone(), ui),
                ))
                .child(when(
                    move || ui.is_3d() && ui.show_work_menu.get(),
                    move || {
                        workspace_3d::vertical_splitter(ui, workspace_3d::ResizeSplitter::RightDock)
                    },
                ))
                .child(when(
                    move || ui.is_3d() && !ui.show_work_menu.get(),
                    move || view().flex_none().w(px(widgets::B3D_GAP)),
                ))
                .child(when(
                    move || ui.is_3d(),
                    move || workspace_3d::right_dock(menu_ctrl.clone(), ui),
                )),
        )
        .child(when(
            move || ui.is_3d(),
            move || workspace_3d::status_bar(status_3d_ctrl.clone(), ui),
        ))
}
