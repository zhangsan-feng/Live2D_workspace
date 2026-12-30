//! Alpha-bound analysis and conservative artwork repair.
pub(super) mod face_profile;
mod bounds;
mod neck;
mod sclera;
pub(super) use bounds::AlphaBounds;
pub(super) use sclera::heal_sclera_pinholes;
