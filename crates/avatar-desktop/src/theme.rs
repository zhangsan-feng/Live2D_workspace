//! Shared light editor chrome for both workspaces and settings.
//! Viewport backgrounds are independent GPU scene settings.

pub const BG_WINDOW: u32 = 0xf7f8fc;
pub const BG_CHROME: u32 = 0xffffff;
pub const BG_PANEL: u32 = 0xffffff;
pub const BG_CARD: u32 = 0xf6f7fb;
pub const BG_HOVER: u32 = 0xf0f2f8;
pub const BG_PRESSED: u32 = 0xe5e7f0;
pub const BG_ACCENT: u32 = 0xeeebff;
pub const BG_WORKSPACE_ACTIVE: u32 = BG_ACCENT;
pub const WORKSPACE_INDICATOR: u32 = 0x5a4ce6;
pub const BG_DANGER: u32 = 0xf6c9cc;
pub const BORDER_SUBTLE: u32 = 0xe5e7f0;
pub const TEXT_PRIMARY: u32 = 0x1f2430;
pub const TEXT_SECONDARY: u32 = 0x4c5568;
pub const TEXT_MUTED: u32 = 0x687386;

// Live2D 2D workspace tokens aligned with the official LangCore light studio palette.
pub const L2D_BG_SURFACE: u32 = 0xf4f6fb;
pub const L2D_BG_SIDEBAR: u32 = BG_PANEL;
pub const L2D_BG_CARD: u32 = 0xf7f9fd;
pub const L2D_BG_CONTROL: u32 = BG_CHROME;
pub const L2D_BG_PILL: u32 = 0xeef2f9;
pub const L2D_BG_TAB_TRACK: u32 = 0xe6ebf4;
pub const L2D_BG_PREVIEW: u32 = 0xdce3f0;
pub const L2D_BG_HOVER: u32 = 0xe8eef9;
pub const L2D_BORDER: u32 = 0xdce2ef;
pub const L2D_BORDER_SOFT: u32 = 0xe6ebf4;
pub const L2D_SEPARATOR: u32 = 0xe8edf5;
pub const L2D_ACCENT: u32 = 0x2557d6;
pub const L2D_ACCENT_HOVER: u32 = 0x1e49ba;
pub const L2D_ACCENT_SOFT: u32 = 0xdbe4ff;
pub const L2D_ACCENT_BORDER: u32 = 0x2557d6;
pub const L2D_ACCENT_TEXT: u32 = 0x0b2463;
pub const L2D_SECONDARY: u32 = 0x1e6fa8;
pub const L2D_SECONDARY_SOFT: u32 = 0xd3ebff;
pub const L2D_SECONDARY_TEXT: u32 = 0x002b47;
pub const L2D_TEXT_PRIMARY: u32 = 0x141b29;
pub const L2D_TEXT_SECONDARY: u32 = 0x4d586e;
pub const L2D_TEXT_MUTED: u32 = 0x6b778e;
pub const L2D_FPS_DOT: u32 = 0x22c55e;
pub const L2D_CARD_RADIUS: f32 = 16.0;
pub const L2D_CONTROL_RADIUS: f32 = 10.0;
pub const L2D_PILL_RADIUS: f32 = 999.0;

pub const TITLE_HEIGHT: f32 = 32.0;
pub const PANEL_RADIUS: f32 = 0.0;
pub const CONTROL_RADIUS: f32 = 2.0;

// Blender-inspired dark editor tokens, applied exclusively to the 3D workspace.
pub const B3D_GUTTER: u32 = 0x161616;
pub const B3D_BG_PANEL: u32 = 0x282828;
pub const B3D_BG_HEADER: u32 = 0x303030;
pub const B3D_BG_SUBPANEL: u32 = 0x343434;
pub const B3D_BG_FIELD: u32 = 0x212121;
pub const B3D_BG_ROW_ALT: u32 = 0x2c2c2c;
pub const B3D_BG_HOVER: u32 = 0x424242;
pub const B3D_BG_PRESSED: u32 = 0x525252;
pub const B3D_BORDER: u32 = 0x3d3d3d;
pub const B3D_BORDER_DARK: u32 = 0x1a1a1a;
pub const B3D_ACCENT: u32 = 0x4772b3;
pub const B3D_ACCENT_SOFT: u32 = 0x36527d;
pub const B3D_SELECTED_ROW: u32 = 0x374966;
pub const B3D_ORANGE: u32 = 0xe89038;
pub const B3D_AXIS_X: u32 = 0xe34c54;
pub const B3D_AXIS_Y: u32 = 0x70a832;
pub const B3D_AXIS_Z: u32 = 0x4b8ef5;
pub const B3D_TEXT_PRIMARY: u32 = 0xe6e6e6;
pub const B3D_TEXT_SECONDARY: u32 = 0xb8b8b8;
pub const B3D_TEXT_MUTED: u32 = 0x868686;
pub const B3D_STATUS_BG: u32 = 0x1e1e1e;
pub const B3D_GAP: f32 = 4.0;
pub const B3D_RADIUS: f32 = 5.0;
pub const B3D_CONTROL_RADIUS: f32 = 3.0;
pub const B3D_HEADER_HEIGHT: f32 = 26.0;
pub const B3D_STATUS_HEIGHT: f32 = 22.0;
