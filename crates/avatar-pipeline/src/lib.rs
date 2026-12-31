//! Shared application data and simulation pipeline, independent of desktop and MCP.
pub mod core;
pub mod event_bus;
pub use event_bus::{EventSubscription, PipelineTopic};
pub mod live2d_data;
pub use core::BoneEdit;
pub use core::{AppController, BuiltinAction3D, IkInfo3D, MorphInfo3D, TimelineSnapshot3D};
pub use core::{LayerTreeEdit, LayerTreeSnapshot};
pub use core::{SkeletonEdit, SkeletonEditorSnapshot};
