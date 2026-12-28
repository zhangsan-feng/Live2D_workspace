//! Reactive UI state for the Blender-style 3D workspace layout.
//! Holds purely local workspace presentation & placeholder interaction state.

use avatar_core::scene3d::RenderOptions3D;
use nsh_core::prelude::*;

use crate::theme::B3D_GAP;

pub const SPLITTER_THICKNESS: f32 = 6.0;
pub const DEFAULT_RIGHT_DOCK_WIDTH: f32 = 354.0;
pub const DEFAULT_TIMELINE_HEIGHT: f32 = 126.0;
pub const DEFAULT_OUTLINER_HEIGHT: f32 = 240.0;

const MIN_RIGHT_DOCK_WIDTH: f32 = 258.0;
const MIN_VIEWPORT_WIDTH: f32 = 360.0;
const MIN_TIMELINE_HEIGHT: f32 = 76.0;
const MIN_VIEWPORT_HEIGHT: f32 = 180.0;
const MIN_OUTLINER_HEIGHT: f32 = 110.0;
const MIN_PROPERTIES_HEIGHT: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeSplitter {
    RightDock,
    Timeline,
    Outliner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportMode3D {
    Object,
    Edit,
    Sculpt,
    Pose,
}

impl ViewportMode3D {
    pub fn label(self) -> &'static str {
        match self {
            Self::Object => "物体模式",
            Self::Edit => "编辑模式",
            Self::Sculpt => "雕刻模式",
            Self::Pose => "姿态模式",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Object => Self::Edit,
            Self::Edit => Self::Sculpt,
            Self::Sculpt => Self::Pose,
            Self::Pose => Self::Object,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool3D {
    Select,
    Cursor,
    Move,
    Rotate,
    Scale,
    Transform,
    Annotate,
    Measure,
    AddCube,
}

impl Tool3D {
    pub const ALL: &'static [Self] = &[
        Self::Select,
        Self::Cursor,
        Self::Move,
        Self::Rotate,
        Self::Scale,
        Self::Transform,
        Self::Annotate,
        Self::Measure,
        Self::AddCube,
    ];

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Select => "⬚",
            Self::Cursor => "⌖",
            Self::Move => "✥",
            Self::Rotate => "↻",
            Self::Scale => "⤢",
            Self::Transform => "❖",
            Self::Annotate => "✎",
            Self::Measure => "⊿",
            Self::AddCube => "⊞",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "框选",
            Self::Cursor => "游标",
            Self::Move => "移动",
            Self::Rotate => "旋转",
            Self::Scale => "缩放",
            Self::Transform => "变换",
            Self::Annotate => "标注",
            Self::Measure => "测量",
            Self::AddCube => "添加网格",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlinerItem {
    Camera,
    Light,
    PlaceholderCube,
    Model(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertiesTab3D {
    Viewport,
    Tool,
    Render,
    Output,
    ViewLayer,
    Scene,
    World,
    Collection,
    Object,
    Modifiers,
    Skeleton,
    Action,
    Constraints,
    Data,
    Material,
}

impl PropertiesTab3D {
    pub const ALL: &'static [Self] = &[
        Self::Viewport,
        Self::Action,
        Self::Tool,
        Self::Render,
        Self::Output,
        Self::ViewLayer,
        Self::Scene,
        Self::World,
        Self::Collection,
        Self::Object,
        Self::Modifiers,
        Self::Skeleton,
        Self::Constraints,
        Self::Data,
        Self::Material,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Viewport => "视角",
            Self::Tool => "工具",
            Self::Render => "渲染",
            Self::Output => "输出",
            Self::ViewLayer => "视图层",
            Self::Scene => "场景",
            Self::World => "灯光环境",
            Self::Collection => "集合",
            Self::Object => "物体",
            Self::Modifiers => "修改器",
            Self::Skeleton => "骨骼",
            Self::Action => "动作",
            Self::Constraints => "约束",
            Self::Data => "物体数据",
            Self::Material => "材质",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Viewport => "视角与显示设置",
            Self::Tool => "活动工具与视角设置",
            Self::Render => "三渲二与渲染属性",
            Self::Output => "输出与 2D 预览",
            Self::ViewLayer => "视图层属性",
            Self::Scene => "场景属性",
            Self::World => "灯光与世界环境",
            Self::Collection => "集合属性",
            Self::Object => "物体属性",
            Self::Modifiers => "修改器属性",
            Self::Skeleton => "骨骼与姿态测试",
            Self::Action => "动作与关键帧",
            Self::Constraints => "物体约束属性",
            Self::Data => "物体数据属性",
            Self::Material => "材质与贴图",
        }
    }
}

/// Bit flags for collapsible sections in the Object Properties tab.
pub const SEC_TRANSFORM: u32 = 1 << 0;
pub const SEC_DELTA: u32 = 1 << 1;
pub const SEC_RELATIONS: u32 = 1 << 2;
pub const SEC_COLLECTIONS: u32 = 1 << 3;
pub const SEC_INSTANCING: u32 = 1 << 4;
pub const SEC_MOTION_PATHS: u32 = 1 << 5;
pub const SEC_SHADING: u32 = 1 << 6;
pub const SEC_VISIBILITY: u32 = 1 << 7;
pub const SEC_VIEWPORT: u32 = 1 << 8;
pub const SEC_ANIMATION: u32 = 1 << 9;
pub const SEC_CUSTOM: u32 = 1 << 10;

#[derive(Clone, Copy)]
pub struct Workspace3DSignals {
    pub mode: Signal<ViewportMode3D>,
    pub tool: Signal<Tool3D>,
    pub gizmo_on: Signal<bool>,
    pub overlays_on: Signal<bool>,
    pub ortho_view: Signal<bool>,
    pub view_label: Signal<SharedString>,
    pub timeline_open: Signal<bool>,
    pub timeline: Signal<avatar_pipeline::TimelineSnapshot3D>,
    pub timeline_importing: Signal<bool>,
    pub collection_expanded: Signal<bool>,
    pub selected: Signal<OutlinerItem>,
    pub props_tab: Signal<PropertiesTab3D>,
    pub open_sections: Signal<u32>,
    pub status_hint: Signal<SharedString>,
    pub right_dock_width: Signal<f32>,
    pub timeline_height: Signal<f32>,
    pub outliner_height: Signal<f32>,
    pub active_resize: Signal<Option<ResizeSplitter>>,
    pub render_opts: Signal<RenderOptions3D>,
    pub light_azimuth_deg: Signal<f32>,
    pub light_elevation_deg: Signal<f32>,
    pub light_key_intensity: Signal<f32>,
    pub light_ambient_intensity: Signal<f32>,
    pub camera_rev: Signal<u32>,
    pub pip_large: Signal<bool>,
}

impl Workspace3DSignals {
    pub fn new() -> Self {
        Self {
            mode: signal(ViewportMode3D::Object),
            tool: signal(Tool3D::Select),
            gizmo_on: signal(true),
            overlays_on: signal(true),
            ortho_view: signal(false),
            view_label: signal(SharedString::from("用户透视")),
            timeline_open: signal(true),
            timeline: signal(avatar_pipeline::TimelineSnapshot3D::default()),
            timeline_importing: signal(false),
            collection_expanded: signal(true),
            selected: signal(OutlinerItem::PlaceholderCube),
            props_tab: signal(PropertiesTab3D::Viewport),
            open_sections: signal(SEC_TRANSFORM),
            status_hint: signal(SharedString::from("3D 工作区 · 三渲二模式")),
            right_dock_width: signal(DEFAULT_RIGHT_DOCK_WIDTH),
            timeline_height: signal(DEFAULT_TIMELINE_HEIGHT),
            outliner_height: signal(DEFAULT_OUTLINER_HEIGHT),
            active_resize: signal(None),
            render_opts: signal(RenderOptions3D::default()),
            light_azimuth_deg: signal(25.0),
            light_elevation_deg: signal(33.0),
            light_key_intensity: signal(1.05),
            light_ambient_intensity: signal(0.78),
            camera_rev: signal(0),
            pip_large: signal(false),
        }
    }

    pub fn start_resize(self, splitter: ResizeSplitter) {
        self.active_resize.set(Some(splitter));
    }

    pub fn end_resize(self) {
        if self.active_resize.get().is_some() {
            self.active_resize.set(None);
        }
    }

    pub fn apply_resize(self, pos: [f32; 2], workspace: [f32; 2]) {
        let Some(splitter) = self.active_resize.get() else {
            return;
        };
        if !pos[0].is_finite() || !pos[1].is_finite() || workspace[0] <= 0.0 || workspace[1] <= 0.0
        {
            return;
        }
        let half = SPLITTER_THICKNESS * 0.5;
        match splitter {
            ResizeSplitter::RightDock => {
                let raw = (workspace[0] - B3D_GAP - half) - pos[0];
                let clamped = clamp_right_dock_width(raw, workspace[0]);
                if (self.right_dock_width.get() - clamped).abs() >= 0.5 {
                    self.right_dock_width.set(clamped);
                }
            }
            ResizeSplitter::Timeline => {
                let raw = (workspace[1] - B3D_GAP - half) - pos[1];
                let clamped = clamp_timeline_height(raw, workspace[1]);
                if (self.timeline_height.get() - clamped).abs() >= 0.5 {
                    self.timeline_height.set(clamped);
                }
            }
            ResizeSplitter::Outliner => {
                let raw = pos[1] - (B3D_GAP + half);
                let clamped = clamp_outliner_height(raw, workspace[1]);
                if (self.outliner_height.get() - clamped).abs() >= 0.5 {
                    self.outliner_height.set(clamped);
                }
            }
        }
    }

    pub fn clamp_to_workspace(self, workspace: [f32; 2]) {
        if workspace[0] > 0.0 {
            let w = clamp_right_dock_width(self.right_dock_width.get(), workspace[0]);
            if (self.right_dock_width.get() - w).abs() >= 0.5 {
                self.right_dock_width.set(w);
            }
        }
        if workspace[1] > 0.0 {
            let th = clamp_timeline_height(self.timeline_height.get(), workspace[1]);
            if (self.timeline_height.get() - th).abs() >= 0.5 {
                self.timeline_height.set(th);
            }
            let oh = clamp_outliner_height(self.outliner_height.get(), workspace[1]);
            if (self.outliner_height.get() - oh).abs() >= 0.5 {
                self.outliner_height.set(oh);
            }
        }
    }

    pub fn set_hint(self, hint: impl Into<SharedString>) {
        self.status_hint.set(hint.into());
    }

    pub fn toggle_section(self, bit: u32) {
        self.open_sections.update(|mask| *mask ^= bit);
    }

    pub fn section_open(self, bit: u32) -> bool {
        (self.open_sections.get() & bit) != 0
    }
}

pub fn clamp_right_dock_width(raw: f32, workspace_w: f32) -> f32 {
    let max_w = (workspace_w - B3D_GAP * 2.0 - SPLITTER_THICKNESS - MIN_VIEWPORT_WIDTH)
        .max(MIN_RIGHT_DOCK_WIDTH);
    raw.clamp(MIN_RIGHT_DOCK_WIDTH, max_w)
}

pub fn clamp_timeline_height(raw: f32, workspace_h: f32) -> f32 {
    let max_h = (workspace_h - B3D_GAP * 2.0 - SPLITTER_THICKNESS - MIN_VIEWPORT_HEIGHT)
        .max(MIN_TIMELINE_HEIGHT);
    raw.clamp(MIN_TIMELINE_HEIGHT, max_h)
}

pub fn clamp_outliner_height(raw: f32, workspace_h: f32) -> f32 {
    let max_h = (workspace_h - B3D_GAP * 2.0 - SPLITTER_THICKNESS - MIN_PROPERTIES_HEIGHT)
        .max(MIN_OUTLINER_HEIGHT);
    raw.clamp(MIN_OUTLINER_HEIGHT, max_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitter_clamping_respects_min_and_workspace_bounds() {
        assert_eq!(clamp_right_dock_width(100.0, 1400.0), MIN_RIGHT_DOCK_WIDTH);
        assert_eq!(clamp_right_dock_width(420.0, 1400.0), 420.0);
        assert!(clamp_right_dock_width(1300.0, 1400.0) <= 1400.0 - MIN_VIEWPORT_WIDTH);

        assert_eq!(clamp_timeline_height(20.0, 800.0), MIN_TIMELINE_HEIGHT);
        assert_eq!(clamp_timeline_height(210.0, 800.0), 210.0);
        assert!(clamp_timeline_height(780.0, 800.0) <= 800.0 - MIN_VIEWPORT_HEIGHT);

        assert_eq!(clamp_outliner_height(40.0, 800.0), MIN_OUTLINER_HEIGHT);
        assert_eq!(clamp_outliner_height(260.0, 800.0), 260.0);
        assert!(clamp_outliner_height(760.0, 800.0) <= 800.0 - MIN_PROPERTIES_HEIGHT);
    }
}
