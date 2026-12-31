//! Transport API for previewing a loaded 2D motion clip on its actual animation clock.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::Live2DTrackingMode;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MotionTimeline {
    pub time: f32,
    pub duration: f32,
    pub playing: bool,
    pub looping: bool,
    pub loaded: bool,
}

impl AppController {
    pub fn live2d_motion_timeline(&self) -> Option<MotionTimeline> {
        let scene = self.scene.try_lock().ok()?;
        let meta = self.live2d_meta.try_lock().ok()?;
        let l = &scene.live2d;
        let Some(clip) = meta
            .motions
            .get(l.active_motion_index)
            .filter(|_| meta.loaded)
        else {
            return Some(MotionTimeline::default());
        };
        let demo = l.tracking_mode == Live2DTrackingMode::Demo;
        Some(MotionTimeline {
            time: if demo {
                l.motion_clock[0].clamp(0.0, clip.duration.max(0.0))
            } else {
                0.0
            },
            duration: clip.duration,
            playing: demo && l.motion_playing,
            looping: l.motion_loop_override.unwrap_or(clip.looping),
            loaded: true,
        })
    }

    pub fn seek_live2d_motion(&self, time: f32) {
        if !time.is_finite() {
            return;
        }
        if let Ok(mut scene) = self.scene.lock() {
            let Ok(meta) = self.live2d_meta.lock() else {
                return;
            };
            let Some(clip) = meta
                .motions
                .get(scene.live2d.active_motion_index)
                .filter(|_| meta.loaded)
            else {
                return;
            };
            let time = time.clamp(0.0, clip.duration.max(0.0));
            if scene.live2d.tracking_mode != Live2DTrackingMode::Demo {
                self.invalidate_parameter_edit();
                scene.live2d.input.reset_tracking();
                scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
            }
            scene.live2d.motion_seek = Some(time);
            scene.live2d.motion_clock = [time, clip.duration];
            scene.live2d.motion_playing = false;
        }
        self.publish_events(&[
            PipelineTopic::Motion,
            PipelineTopic::Tracking,
            PipelineTopic::PoseActivity,
            PipelineTopic::Parameters,
        ]);
        self.wake_gpu();
    }

    pub fn toggle_live2d_motion_looping(&self) {
        if let Ok(mut scene) = self.scene.lock() {
            let Ok(meta) = self.live2d_meta.lock() else {
                return;
            };
            let Some(clip) = meta
                .motions
                .get(scene.live2d.active_motion_index)
                .filter(|_| meta.loaded)
            else {
                return;
            };
            scene.live2d.motion_loop_override =
                Some(!scene.live2d.motion_loop_override.unwrap_or(clip.looping));
        }
        self.publish_events(&[PipelineTopic::Motion]);
        self.wake_gpu();
    }
}
