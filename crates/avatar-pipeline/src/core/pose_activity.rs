//! Publish a single pose-expiration event without polling or broadcasting frames.
use super::AppController;
use crate::PipelineTopic;
use std::{
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

impl AppController {
    /// Called only after claiming the watcher while holding the scene lock.
    /// A weak scene/bus reference lets the application exit naturally.
    pub(super) fn start_pose_expiry_watch(&self) {
        let scene = Arc::downgrade(&self.scene);
        let events = Arc::downgrade(&self.events);
        let running = Arc::clone(&self.pose_watch_running);
        std::thread::spawn(move || {
            loop {
                let Some(scene_arc) = scene.upgrade() else {
                    return;
                };
                let mut state = scene_arc.lock().unwrap_or_else(|e| e.into_inner());
                let deadline = state.live2d.input.pose_deadline();
                match deadline {
                    Some(deadline) if deadline > Instant::now() => {
                        // New samples may extend the deadline while sleeping.
                        drop(state);
                        drop(scene_arc);
                        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                    }
                    expired => {
                        // Reset/clear may have happened first, in which case the
                        // command has already sent the activity notification.
                        if expired.is_some() {
                            state.live2d.input.clear_pose();
                        }
                        // A concurrent sample cannot miss starting its own
                        // watcher: both the claim and release use the scene lock.
                        running.store(false, Ordering::Release);
                        drop(state);
                        drop(scene_arc);
                        if expired.is_some() {
                            if let Some(events) = events.upgrade() {
                                events.publish(&[PipelineTopic::PoseActivity]);
                            }
                        }
                        return;
                    }
                }
            }
        });
    }
}
