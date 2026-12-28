//! Generation-checked load completion; cancellation and installation share one gate.
use super::AppController;
use crate::PipelineTopic;
use avatar_asset::live2d::LoadedLive2DRig;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(super) struct LoadGeneration(Mutex<u64>);

#[derive(Clone)]
pub struct Live2DLoadTicket {
    generation: Arc<LoadGeneration>,
    revision: u64,
}

impl Live2DLoadTicket {
    pub fn cancelled(&self) -> bool {
        self.generation
            .0
            .lock()
            .map_or(true, |v| *v != self.revision)
    }
}

impl AppController {
    pub fn begin_live2d_load(&self) -> Live2DLoadTicket {
        let generation = Arc::clone(&self.live2d_loads);
        let mut gate = generation.0.lock().expect("load generation");
        *gate = gate.wrapping_add(1);
        let revision = *gate;
        drop(gate);
        Live2DLoadTicket {
            generation,
            revision,
        }
    }

    pub fn cancel_live2d_load(&self) {
        drop(self.invalidate_live2d_loads());
    }

    pub(super) fn invalidate_live2d_loads(&self) -> std::sync::MutexGuard<'_, u64> {
        let mut gate = self.live2d_loads.0.lock().expect("load generation");
        *gate = gate.wrapping_add(1);
        gate
    }

    pub fn complete_live2d_load(
        &self,
        ticket: &Live2DLoadTicket,
        rig: LoadedLive2DRig,
    ) -> Result<String, String> {
        let gate = self.live2d_loads.0.lock().map_err(|e| e.to_string())?;
        if !Arc::ptr_eq(&ticket.generation, &self.live2d_loads) || *gate != ticket.revision {
            return Err("Obsolete Live2D load".into());
        }
        let result = self.install_live2d_rig(rig);
        drop(gate);
        if result.is_ok() {
            self.publish_events(PipelineTopic::RIG_CHANGED);
        }
        result
    }

    pub fn live2d_gpu_ready(&self) -> bool {
        self.live2d_slot
            .lock()
            .is_ok_and(|slot| slot.uploaded_revision == slot.revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obsolete_completion_cannot_replace_current_model() {
        let c = AppController::new();
        let fixture = || {
            let manifest = avatar_asset::live2d::parse_rig_manifest_str(
                r#"{"canvasWidth":100,"canvasHeight":100,"parts":[]}"#,
                "fixture",
            )
            .unwrap();
            LoadedLive2DRig {
                manifest,
                textures: vec![],
                source_path: "fixture.json".into(),
            }
        };
        let old = c.begin_live2d_load();
        let new = c.begin_live2d_load();
        c.complete_live2d_load(&new, fixture()).unwrap();
        let revision = c.model_revision();
        assert!(c.complete_live2d_load(&old, fixture()).is_err());
        assert_eq!(c.model_revision(), revision);
    }

    #[test]
    fn superseded_tickets_are_cancelled() {
        let c = AppController::new();
        let old = c.begin_live2d_load();
        let new = c.begin_live2d_load();
        assert!(old.cancelled());
        assert!(!new.cancelled());
        c.cancel_live2d_load();
        assert!(new.cancelled());
    }
}
