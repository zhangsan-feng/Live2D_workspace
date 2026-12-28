//! Runtime `data` directory resolution:
//! - Development (`debug_assertions`): `<workspace_root>/data`
//! - Release (`!debug_assertions`): `<exe_dir>/data`

mod core;
mod external;

pub use external::{
    DataDirMode, RuntimeDataPaths, data_dir, data_dir_mode, data_path, ensure_data_dir,
    ensure_data_subdir, runtime_data_paths,
};
