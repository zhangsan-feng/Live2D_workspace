//! Controller-scoped event bus; domain invalidations, not scene copies.
mod core;
mod events;
mod external;

pub(crate) use core::EventBus;
pub use events::PipelineTopic;
pub use external::EventSubscription;
