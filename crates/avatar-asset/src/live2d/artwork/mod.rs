//! Alpha-bound analysis and conservative artwork repair.
mod bounds;
mod sclera;
pub(super) use bounds::AlphaBounds;
pub(super) use sclera::heal_sclera_pinholes;
