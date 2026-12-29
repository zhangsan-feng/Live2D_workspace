//! Live2D `rig.json` parser, parallel PNG texture loader, and local character pack discovery.

mod artwork;
mod head_turn;
mod strand;
pub mod decontaminate;
mod library;
pub mod loader;
pub mod mirror;
mod pack;
pub mod parse_blends_glue;
pub mod parse_deformers;
pub mod parse_physics_motions;
pub mod parser;

use std::fmt;

pub use library::{
    application_models_dir, live2d_library_dir, portable_live2d_reference, resolve_live2d_reference,
};
pub use loader::{
    DiscoveredLive2DRig, LoadedLive2DRig, LoadedPartTexture, RigThumbnail, discover_live2d_rigs,
    load_live2d_rig_cancellable, load_live2d_rig_from_path, premultiply_alpha_in_place,
    resolve_part_texture_path,
};
pub use parser::parse_rig_manifest_str;

#[derive(Debug, Clone)]
pub enum Live2DAssetError {
    Io(String),
    Parse(String),
    Decode(String),
}

impl fmt::Display for Live2DAssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "Live2D I/O 错误: {msg}"),
            Self::Parse(msg) => write!(f, "Live2D rig.json 解析错误: {msg}"),
            Self::Decode(msg) => write!(f, "Live2D 纹理解码错误: {msg}"),
        }
    }
}

impl std::error::Error for Live2DAssetError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_schema1_normalized_rig_and_infers_roles() {
        let json = r#"{
            "schema": 1,
            "modelName": "test_v1",
            "canvasWidth": 1000,
            "canvasHeight": 2000,
            "headPivot": [0.5, 0.25],
            "neckPivot": [0.5, 0.35],
            "eyeLCenter": [0.58, 0.22],
            "eyeRCenter": [0.42, 0.22],
            "mouthCenter": [0.5, 0.29],
            "appearance": { "bangsShadow": 0.18 },
            "parts": [
                {
                    "id": "face_base",
                    "name": "Face",
                    "group": "face",
                    "zIndex": 10,
                    "pivot": [0.5, 0.25],
                    "meshCols": 6,
                    "meshRows": 6,
                    "src": "./parts/face_base.png",
                    "bounds": { "x": 300, "y": 200, "w": 400, "h": 400 }
                },
                {
                    "id": "cat_ear_R_glow",
                    "group": "headwear",
                    "zIndex": 20,
                    "pivot": [0.4, 0.1],
                    "glowOverlay": true,
                    "src": "./parts/glow.png",
                    "bounds": { "x": 320, "y": 100, "w": 80, "h": 80 }
                },
                {
                    "id": "hand_R_peace",
                    "group": "body",
                    "zIndex": 30,
                    "pivot": [0.3, 0.5],
                    "src": "./parts/hand_r_peace.png",
                    "bounds": { "x": 200, "y": 900, "w": 120, "h": 120 }
                }
            ]
        }"#;
        let rig = parse_rig_manifest_str(json, "fallback").expect("schema1 parse");
        assert!((rig.head_pivot[0] - 500.0).abs() < 1e-3);
        assert!((rig.head_pivot[1] - 500.0).abs() < 1e-3);
        assert!((rig.render.bangs_shadow.alpha - 0.18).abs() < 1e-3);
        assert_eq!(rig.parts.len(), 3);
        let glow = rig.parts.iter().find(|p| p.id == "cat_ear_R_glow").unwrap();
        assert_eq!(glow.led_glow, Some(true));
        assert_eq!(glow.opacity, 0.0);
        assert!(rig.blends.iter().any(|b| b.id == "cat_ear_glow_fade"));
        let hand = rig.parts.iter().find(|p| p.id == "hand_R_peace").unwrap();
        assert!(!hand.visible);
        assert!(rig.capabilities.hand_gestures_r);
        assert!(rig.capabilities.has_hand_peace);
    }

    #[test]
    fn rejects_duplicate_part_ids() {
        let json = r#"{"canvasWidth":100,"canvasHeight":100,"parts":[{"id":"eye"},{"id":"eye"}]}"#;
        assert!(
            parse_rig_manifest_str(json, "duplicate")
                .unwrap_err()
                .to_string()
                .contains("Duplicate part id")
        );
    }

    #[test]
    fn premultiply_alpha_scales_rgb_correctly() {
        let mut px = [200u8, 100, 50, 128, 255, 10, 20, 0, 12, 34, 56, 255];
        premultiply_alpha_in_place(&mut px);
        assert_eq!(px[0], 100);
        assert_eq!(px[1], 50);
        assert_eq!(px[2], 25);
        assert_eq!(px[3], 128);
        assert_eq!(&px[4..8], &[0, 0, 0, 0]);
        assert_eq!(&px[8..12], &[12, 34, 56, 255]);
    }
}
