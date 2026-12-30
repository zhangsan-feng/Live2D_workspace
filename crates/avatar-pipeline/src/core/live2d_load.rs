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
